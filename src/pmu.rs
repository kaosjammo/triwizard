// Simpleperf is optional. Keep the raw counter receipts so that an absent
// event, a failed launch and a genuine zero are distinguishable.
use super::*;

pub const EVENTS: [&str; 10] = [
    "cpu-cycles",
    "instructions",
    "branch-misses",
    "L1-icache-load-misses",
    "L1-dcache-load-misses",
    "iTLB-load-misses",
    "dTLB-load-misses",
    "stall-frontend",
    "stall-backend",
    "task-clock",
];
pub const BUCKETS: [&str; 6] = [
    "jit_anon",
    "hex_dll",
    "wine_ntdll_win32",
    "kernel",
    "glibc_and_shim",
    "other",
];
type Values = BTreeMap<String, f64>;

fn event(name: &str) -> Option<&'static str> {
    let name = name.trim_end_matches(":u");
    match name {
        "stalled-cycles-frontend" => Some("stall-frontend"),
        "stalled-cycles-backend" => Some("stall-backend"),
        _ => EVENTS.into_iter().find(|e| e.eq_ignore_ascii_case(name)),
    }
}

pub fn stat(text: &str) -> Values {
    text.lines()
        .filter_map(|line| {
            if line.contains("<not") || line.contains("(0.00%)") || line.contains("(0%)") {
                return None;
            }
            let mut words = line.split_whitespace();
            let count = words.next()?;
            let name = words.find_map(event)?;
            let value = count
                .trim_end_matches("(ms)")
                .replace(',', "")
                .parse::<f64>()
                .ok()?;
            (value.is_finite() && value >= 0.).then(|| (name.to_owned(), value))
        })
        .collect()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Probe {
    pub log: String,
    pub events: Vec<String>,
}
impl Probe {
    pub fn parse(log: String) -> Self {
        let mut events = vec![];
        for section in log.split("TW-EVENT ").skip(1) {
            if let Some((name, data)) = section.split_once('\n')
                && let Some(key) = event(name)
                && data.lines().any(|l| l == "TW-OK")
                && stat(data).contains_key(key)
                && !events.iter().any(|e: &String| event(e) == Some(key))
            {
                events.push(name.to_string());
            }
        }
        Self { log, events }
    }
    // Avoid multiplexing ten events over a limited set of hardware counters.
    // Repeat cycles and instructions so ratios use the same pair as the misses.
    pub fn batches(&self) -> Vec<String> {
        let (base, rest): (Vec<_>, Vec<_>) = self
            .events
            .iter()
            .map(String::as_str)
            .partition(|e| matches!(event(e), Some("instructions" | "cpu-cycles" | "task-clock")));
        if rest.is_empty() {
            return if base.is_empty() {
                vec![]
            } else {
                vec![base.join(",")]
            };
        }
        rest.chunks(2)
            .map(|chunk| [&base[..], chunk].concat().join(","))
            .collect()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Forensics {
    pub probe: Probe,
    pub stats: Vec<CounterPair>,
    pub pc: Option<Sampling>,
    pub profile: Option<Sample>,
    pub memory: Vec<(Sample, smaps::Snapshot)>,
    pub errors: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CounterPair {
    pub short: Sample,
    pub long: Sample,
    pub raw: [String; 2],
}
impl CounterPair {
    pub fn delta(&self) -> Values {
        let [a, b] = self.raw.each_ref().map(|text| stat(text));
        let mut d: Values = b
            .into_iter()
            .filter_map(|(k, v)| Some((k.clone(), v - a.get(&k)?)))
            .collect();
        for (out, num, den, factor) in [
            ("IPC", "instructions", "cpu-cycles", 1.),
            ("L1i MPKI", EVENTS[3], "instructions", 1000.),
            ("L1d MPKI", EVENTS[4], "instructions", 1000.),
            ("Branch MPKI", "branch-misses", "instructions", 1000.),
            ("Frontend %", "stall-frontend", "cpu-cycles", 100.),
            ("Backend %", "stall-backend", "cpu-cycles", 100.),
        ] {
            if let (Some(&x), Some(&y)) = (d.get(num), d.get(den))
                && x >= 0.
                && y > 0.
            {
                d.insert(out.into(), factor * x / y);
            }
        }
        d.insert(
            "User ms".into(),
            1000. * (self.long.user_s - self.short.user_s),
        );
        d.insert(
            "Kernel ms".into(),
            1000. * (self.long.sys_s - self.short.sys_s),
        );
        d
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Sampling {
    pub sample: Sample,
    pub event: String,
    pub periods: Values,
    pub total: f64,
    pub unresolved: f64,
}
impl Sampling {
    pub fn share(&self, key: &str) -> Option<f64> {
        (self.total > 0.)
            .then(|| 100. * self.periods.get(key).copied().unwrap_or_default() / self.total)
    }
}

fn bucket(dso: &str, symbol: &str) -> &'static str {
    let dso = dso.to_ascii_lowercase();
    let base = dso.rsplit(['/', '\\']).next().unwrap_or("");
    if dso.starts_with("[kernel") || dso.contains("kallsyms") || base.ends_with(".ko") {
        "kernel"
    } else if base == "hex.dll" || dso.contains("tw-pe:hex.dll") {
        "hex_dll"
    } else if base.starts_with("libc.so")
        || base.starts_with("ld-linux")
        || base == "libtriwizard_android.so"
        || base.starts_with("libpthread.so")
    {
        "glibc_and_shim"
    } else if [
        "libarm64ecfex.dll",
        "box64ec.dll",
        "libarm64ecbox64.dll",
        "openttd.exe",
    ]
    .iter()
    .any(|name| dso.contains(name))
    {
        "other"
    } else if base.ends_with(".dll")
        || base == "ntdll.so"
        || dso.contains("/wine/") && base.ends_with(".so")
        || dso.contains("tw-pe:")
    {
        "wine_ntdll_win32"
    } else if dso == "//anon"
        || dso == "[anon]"
        || dso.starts_with("[anon:jit")
        || dso.starts_with("[jit")
        || symbol.starts_with("[JIT]")
    {
        "jit_anon"
    } else {
        "other"
    }
}

// Some Android builds replace anonymous executable names with [unknown].
// Only reassign periods backed by a PID and address from this recording.
// Refuse ambiguous reuse, incomplete dumps or a mismatch in period totals.
fn resolve_unknown(data: &str, periods: &mut Values, total: f64, unknown: f64) -> Option<f64> {
    let (maps, pcs) = data.split_once("TW-PCS\n")?;
    let mut by_pid = BTreeMap::<&str, Vec<_>>::new();
    let hex = |s: &str| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok();
    for line in maps.lines() {
        let mut fields = line.split_whitespace();
        let pid = fields.next()?;
        let (lo, hi) = fields.next()?.split_once('-')?;
        let perms = fields.next()?;
        let name = fields.next().unwrap_or_default();
        let key = if name.contains("tw-pe:") {
            bucket(name, "")
        } else if perms.starts_with("rwx") && (name.is_empty() || name.starts_with("[anon:")) {
            "jit_anon"
        } else {
            continue;
        };
        by_pid
            .entry(pid)
            .or_default()
            .push((hex(lo)?..hex(hi)?, key));
    }
    let mut matched = Values::new();
    let mut sum = 0.;
    for line in pcs.lines() {
        let mut fields = line.split_whitespace();
        let pid = fields.next()?;
        let ip = hex(fields.next()?)?;
        let period = fields.next()?.parse::<u64>().ok()? as f64;
        sum += period;
        if let Some(maps) = by_pid.get(pid) {
            let mut hits = maps
                .iter()
                .filter(|(range, _)| range.contains(&ip))
                .map(|(_, k)| *k);
            if let Some(key) = hits.next()
                && hits.all(|k| k == key)
            {
                *matched.entry(key.into()).or_default() += period;
            }
        }
    }
    let resolved = matched.values().sum::<f64>();
    if sum != total || resolved > unknown || resolved == 0. {
        return None;
    }
    *periods.get_mut("other")? -= resolved;
    for (key, value) in matched {
        *periods.entry(key).or_default() += value;
    }
    Some(resolved)
}

// --raw-period avoids rounding away thousands of small, anonymous symbols.
pub fn report(text: &str, sample: Sample, event: &str) -> Result<Sampling> {
    let mut periods = Values::new();
    let mut total = 0.;
    let (summary, raw) = text.split_once("TW-MAPS\n").unwrap_or((text, ""));
    let mut unknown = 0.;
    let mut anonymous_named = false;
    for line in summary.lines() {
        let mut words = line.split_whitespace();
        let (Some(count), Some(dso), Some(symbol)) = (words.next(), words.next(), words.next())
        else {
            continue;
        };
        let Ok(n) = count.trim_end_matches('%').replace(',', "").parse::<f64>() else {
            continue;
        };
        if n.is_finite() && n >= 0. {
            let key = bucket(dso, symbol);
            if dso == "[unknown]" && key == "other" {
                unknown += n;
            }
            anonymous_named |= key == "jit_anon" || dso.contains("tw-pe:");
            *periods.entry(key.into()).or_default() += n;
            total += n;
        }
    }
    ensure!(
        total > 0.,
        "no sample periods: {}",
        text.chars().take(500).collect::<String>()
    );
    if unknown > 0. && !anonymous_named {
        unknown -= resolve_unknown(raw, &mut periods, total, unknown).unwrap_or_default();
    }
    Ok(Sampling {
        unresolved: unknown,
        sample,
        event: event.into(),
        periods,
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_events_and_deltas() {
        let pair=CounterPair{short:Sample{sys_s:0.01,..Default::default()},long:Sample{sys_s:0.02,..Default::default()},raw:[
            "1,000 instructions\n200 cpu-cycles\n1 branch-misses\n0 L1-icache-load-misses\n5 L1-dcache-load-misses\n10 stalled-cycles-frontend\n2(ms) task-clock".into(),
            "3,000 instructions # comment\n1,200 cpu-cycles\n7 branch-misses\n4 L1-icache-load-misses\n7 L1-dcache-load-misses\n510 stall-frontend\n<not supported> stall-backend\n5.20(ms) task-clock\n7 iTLB-load-misses".into()]};
        let d = pair.delta();
        for (k, v) in [
            ("IPC", 2.),
            ("Branch MPKI", 3.),
            ("L1i MPKI", 2.),
            ("L1d MPKI", 1.),
            ("Frontend %", 50.),
            ("Kernel ms", 10.),
            ("task-clock", 3.2),
        ] {
            assert_eq!(d[k], v);
        }
        assert!(stat("0 cpu-cycles (0.00%)\n<not supported> instructions").is_empty());
        assert!(!d.contains_key("Backend %") && !d.contains_key("iTLB-load-misses"));
        let p=Probe::parse("TW-EVENT cpu-cycles\npermission denied\nTW-EVENT instructions\n1,200 instructions\nTW-OK\nTW-EVENT branch-misses\n<not counted> branch-misses\nTW-OK".into());
        assert_eq!(p.batches(), ["instructions"]);
    }
    #[test]
    fn only_observed_rwx_and_pe_periods_leave_unknown() {
        let raw = "100 [unknown] x\nTW-MAPS\n5 100-200 rwxp\n5 300-400 r-xp [anon:tw-pe:hex.dll]\nTW-PCS\n5 0x123 30\n5 0x345 45\n6 0x123 25\n";
        let s = report(raw, Sample::default(), "cpu-cycles").unwrap();
        assert_eq!(
            (s.periods["jit_anon"], s.periods["hex_dll"], s.unresolved),
            (30., 45., 25.)
        );
        assert_eq!(
            report(
                &raw.replace("123 25", "123 20"),
                Sample::default(),
                "cpu-cycles"
            )
            .unwrap()
            .unresolved,
            100.
        );
    }
    #[test]
    fn periods_partition_without_guessing_unknowns() {
        let s=report("Overhead Shared Object Symbol\n10 //anon 0xff\n20 /x/HEX.dll transfer\n30 /wine/ntdll.so x\n15 [kernel.kallsyms] futex\n5 libc.so.6 malloc\n5 libtriwizard_android.so open\n10 [unknown] 0xff\n5 kernel32.dll x", Sample::default(),"cpu-cycles").unwrap();
        assert_eq!(s.total, 100.);
        assert_eq!(
            BUCKETS.map(|k| s.share(k).unwrap()),
            [10., 20., 35., 15., 10., 10.]
        );
        assert!(report("Permission denied", Sample::default(), "task-clock").is_err());
    }
}
