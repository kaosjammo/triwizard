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

/// Per-counter parsed measurement including multiplexing/scaling receipts when available.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CounterStat {
    pub count: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_enabled_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_running_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implied_runtime_s: Option<f64>,
    #[serde(default)]
    pub scaled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GroupAudit {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_running_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_running_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_enabled_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_running_ns: Option<u64>,
    #[serde(default)]
    pub any_scaled: bool,
    #[serde(default)]
    pub warning_present: bool,
    #[serde(default)]
    pub multiplexed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insns_vs_baseline: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_implied_runtime_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_instructions: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_cycles: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HotSite {
    pub dso: String,
    pub symbol: String,
    pub bucket: String,
    pub period: f64,
    pub share_pct: f64,
}

pub const MULTIPLEX_COVERAGE_MIN_PCT: f64 = 99.0;
pub const BASELINE_DRIFT_MAX_FRAC: f64 = 0.05;

fn event(name: &str) -> Option<&'static str> {
    let name = name.trim().trim_end_matches(":u");
    match name {
        "stalled-cycles-frontend" => Some("stall-frontend"),
        "stalled-cycles-backend" => Some("stall-backend"),
        _ => EVENTS.into_iter().find(|e| e.eq_ignore_ascii_case(name)),
    }
}

fn parse_pct_token(tok: &str) -> Option<f64> {
    let s = tok.trim().trim_matches(|c| c == '(' || c == ')' || c == ',');
    let num = s.strip_suffix('%')?;
    let v = num.parse::<f64>().ok()?;
    (v.is_finite() && (0.0..=100.0).contains(&v)).then_some(v)
}

fn parse_running_pct(line: &str) -> Option<f64> {
    line.split_whitespace().rev().find_map(|tok| {
        if tok.starts_with('(') && tok.ends_with("%)") {
            parse_pct_token(tok)
        } else {
            None
        }
    })
}

fn parse_rate_hz(line: &str) -> Option<f64> {
    let comment = line.split_once('#')?.1;
    let tokens: Vec<_> = comment.split_whitespace().collect();
    for pair in tokens.windows(2) {
        let Ok(num) = pair[0].replace(',', "").parse::<f64>() else {
            continue;
        };
        if !num.is_finite() || num <= 0.0 {
            continue;
        }
        let mult = match pair[1] {
            "GHz" | "G/sec" => Some(1e9),
            "MHz" | "M/sec" => Some(1e6),
            "KHz" | "K/sec" | "k/sec" => Some(1e3),
            "Hz" | "/sec" => Some(1.0),
            _ => None,
        };
        if let Some(m) = mult {
            return Some(num * m);
        }
    }
    None
}

fn parse_kv_u64(line: &str, keys: &[&str]) -> Option<u64> {
    let words: Vec<_> = line
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
        .collect();
    for (idx, w) in words.iter().enumerate() {
        for key in keys {
            if let Some(rest) = w.strip_prefix(key) {
                if let Some(val) = rest.strip_prefix('=').or_else(|| rest.strip_prefix(':')) {
                    if let Ok(n) = val.trim_end_matches("ns").replace(',', "").parse::<u64>() {
                        return Some(n);
                    }
                } else if rest.is_empty()
                    && let Some(next) = words.get(idx + 1)
                    && let Ok(n) = next.trim_end_matches("ns").replace(',', "").parse::<u64>()
                {
                    return Some(n);
                }
            }
        }
    }
    None
}

pub fn has_multiplex_warning(text: &str) -> bool {
    text.lines().any(|l| {
        let low = l.to_ascii_lowercase();
        low.contains("multiplex")
            && (low.contains("warning")
                || low.contains("simpleperf w")
                || low.contains("trigger")
                || low.contains("more than"))
    })
}

fn parse_csv_line(line: &str) -> Option<(&'static str, CounterStat)> {
    if line.trim_start().starts_with('#') || !line.contains(',') {
        return None;
    }
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();
    if fields.len() < 2 {
        return None;
    }
    // Locate an exact event-name column (distinguishes CSV from `1,200 instructions`).
    let (ev_idx, key) = fields
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, f)| event(f).map(|k| (i, k)))?;
    let count_str = fields[ev_idx - 1];
    if count_str.contains("<not") {
        return None;
    }
    let count = count_str
        .trim_end_matches("(ms)")
        .parse::<f64>()
        .ok()?;
    if !count.is_finite() || count < 0.0 {
        return None;
    }
    let mut running_pct = None;
    let mut time_running_ns = None;
    let mut time_enabled_ns = None;
    let mut rate_hz = None;
    for &f in &fields[ev_idx + 1..] {
        if let Some(p) = parse_pct_token(f) {
            if p == 0.0 {
                return None;
            }
            running_pct = Some(p);
        } else if f.starts_with('#') {
            rate_hz = parse_rate_hz(f);
            if running_pct.is_none() {
                running_pct = parse_running_pct(f);
                if running_pct == Some(0.0) {
                    return None;
                }
            }
        } else if let Ok(ns) = f.parse::<u64>() {
            if time_running_ns.is_none() {
                time_running_ns = Some(ns);
            } else if time_enabled_ns.is_none() {
                time_enabled_ns = Some(ns);
            }
        }
    }
    if let (Some(run), Some(en)) = (time_running_ns, time_enabled_ns)
        && en > 0
        && running_pct.is_none()
    {
        let pct = (100.0 * run as f64 / en as f64).clamp(0.0, 100.0);
        if pct == 0.0 {
            return None;
        }
        running_pct = Some(pct);
    }
    let implied_runtime_s = rate_hz.map(|hz| count / hz);
    let scaled = running_pct.is_some_and(|p| p < MULTIPLEX_COVERAGE_MIN_PCT);
    Some((
        key,
        CounterStat {
            count,
            running_pct,
            time_enabled_ns,
            time_running_ns,
            implied_runtime_s,
            scaled,
        },
    ))
}

pub fn stat_detailed(text: &str) -> BTreeMap<String, CounterStat> {
    let mut out: BTreeMap<String, CounterStat> = BTreeMap::new();
    let (body, meta) = text.split_once("TW-PMU-META\n").unwrap_or((text, ""));
    let mut group_time: Option<(u64, u64)> = None;
    for line in body.lines() {
        if line.contains("<not") || line.contains("(0.00%)") || line.contains("(0%)") {
            continue;
        }
        if let Some((key, cs)) = parse_csv_line(line) {
            out.insert(key.to_owned(), cs);
            continue;
        }
        let mut words = line.split_whitespace();
        let Some(count_tok) = words.next() else {
            continue;
        };
        let Some(name) = words.find_map(event) else {
            // Capture standalone time_enabled/time_running lines if present.
            if let (Some(en), Some(run)) = (
                parse_kv_u64(line, &["time_enabled", "enabled"]),
                parse_kv_u64(line, &["time_running", "running"]),
            ) {
                group_time = Some((en, run));
            }
            continue;
        };
        let Ok(value) = count_tok
            .trim_end_matches("(ms)")
            .replace(',', "")
            .parse::<f64>()
        else {
            continue;
        };
        if !value.is_finite() || value < 0.0 {
            continue;
        }
        let time_enabled_ns = parse_kv_u64(line, &["time_enabled", "enabled"]);
        let time_running_ns = parse_kv_u64(line, &["time_running", "running"]);
        let mut running_pct = parse_running_pct(line);
        if running_pct.is_none()
            && let (Some(en), Some(run)) = (time_enabled_ns, time_running_ns)
            && en > 0
        {
            running_pct = Some((100.0 * run as f64 / en as f64).clamp(0.0, 100.0));
        }
        if running_pct == Some(0.0) {
            continue;
        }
        let implied_runtime_s = parse_rate_hz(line).map(|hz| value / hz);
        let scaled = running_pct.is_some_and(|p| p < MULTIPLEX_COVERAGE_MIN_PCT);
        out.insert(
            name.to_owned(),
            CounterStat {
                count: value,
                running_pct,
                time_enabled_ns,
                time_running_ns,
                implied_runtime_s,
                scaled,
            },
        );
    }
    for line in meta.lines() {
        let te = parse_kv_u64(line, &["time_enabled", "enabled"]);
        let tr = parse_kv_u64(line, &["time_running", "running"]);
        if let (Some(en), Some(run)) = (te, tr) {
            let pct = (en > 0).then(|| (100.0 * run as f64 / en as f64).clamp(0.0, 100.0));
            if let Some(ev) = line.split_whitespace().find_map(event) {
                if let Some(cs) = out.get_mut(ev) {
                    cs.time_enabled_ns = Some(en);
                    cs.time_running_ns = Some(run);
                    if let Some(p) = pct {
                        cs.running_pct = Some(p);
                        cs.scaled |= p < MULTIPLEX_COVERAGE_MIN_PCT;
                    }
                }
            } else {
                group_time = Some((en, run));
            }
        }
    }
    if let Some((en, run)) = group_time {
        let pct = (en > 0).then(|| (100.0 * run as f64 / en as f64).clamp(0.0, 100.0));
        for cs in out.values_mut() {
            cs.time_enabled_ns.get_or_insert(en);
            cs.time_running_ns.get_or_insert(run);
            if cs.running_pct.is_none()
                && let Some(p) = pct
            {
                cs.running_pct = Some(p);
                cs.scaled |= p < MULTIPLEX_COVERAGE_MIN_PCT;
            }
        }
    }
    out
}

pub fn stat(text: &str) -> Values {
    stat_detailed(text)
        .into_iter()
        .map(|(k, v)| (k, v.count))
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
    // Start with a dedicated unmultiplexed 2-counter baseline (cpu-cycles, instructions),
    // then pair at most one miss/stall hardware event per batch (<= 3 hardware counters)
    // so ratios stay paired without triggering 3-counter PMU multiplexing.
    pub fn batches(&self) -> Vec<String> {
        let mut hw_base = vec![];
        let mut sw_clock = vec![];
        let mut rest = vec![];
        for e in self.events.iter().map(String::as_str) {
            match event(e) {
                Some("cpu-cycles" | "instructions") => hw_base.push(e),
                Some("task-clock") => sw_clock.push(e),
                Some(_) => rest.push(e),
                None => {}
            }
        }
        let mut batches = vec![];
        if !hw_base.is_empty() {
            batches.push(hw_base.join(","));
        }
        if rest.is_empty() {
            if !sw_clock.is_empty() {
                batches.push(sw_clock.join(","));
            }
            return batches;
        }
        for (idx, ev) in rest.into_iter().enumerate() {
            let mut group = hw_base.clone();
            if idx == 0 {
                group.extend_from_slice(&sw_clock);
            }
            group.push(ev);
            batches.push(group.join(","));
        }
        batches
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit: Option<GroupAudit>,
}
impl CounterPair {
    pub fn hw_event_count(&self) -> usize {
        stat_detailed(&self.raw[1])
            .keys()
            .filter(|k| k.as_str() != "task-clock")
            .count()
    }

    pub fn is_baseline_pair(&self) -> bool {
        let d = stat_detailed(&self.raw[1]);
        let hw: Vec<&str> = d
            .keys()
            .map(String::as_str)
            .filter(|k| *k != "task-clock")
            .collect();
        !hw.is_empty()
            && hw.len() <= 2
            && hw
                .iter()
                .all(|k| matches!(*k, "cpu-cycles" | "instructions"))
    }

    pub fn compute_audit(&self, baseline_insns: Option<f64>) -> GroupAudit {
        let short_d = stat_detailed(&self.raw[0]);
        let long_d = stat_detailed(&self.raw[1]);
        let events: Vec<String> = long_d.keys().cloned().collect();
        let mut min_pct: Option<f64> = None;
        let mut max_pct: Option<f64> = None;
        let mut any_scaled = false;
        let mut te: Option<u64> = None;
        let mut tr: Option<u64> = None;
        for cs in short_d.values().chain(long_d.values()) {
            any_scaled |= cs.scaled;
            if let Some(p) = cs.running_pct {
                min_pct = Some(min_pct.map_or(p, |m| m.min(p)));
                max_pct = Some(max_pct.map_or(p, |m| m.max(p)));
            }
        }
        for cs in long_d.values() {
            if let (Some(e), Some(r)) = (cs.time_enabled_ns, cs.time_running_ns) {
                te = Some(te.map_or(e, |cur| cur.max(e)));
                tr = Some(tr.map_or(r, |cur| cur.min(r)));
            }
        }
        let delta = self.delta();
        let delta_instructions = delta.get("instructions").copied();
        let delta_cycles = delta.get("cpu-cycles").copied();
        let insns_vs_baseline = match (delta_instructions, baseline_insns) {
            (Some(insns), Some(base)) if base > 0.0 => Some(insns / base),
            _ => None,
        };
        let long_implied_runtime_s = long_d
            .get("cpu-cycles")
            .and_then(|c| c.implied_runtime_s)
            .or_else(|| long_d.get("instructions").and_then(|c| c.implied_runtime_s));
        let warning_present =
            has_multiplex_warning(&self.raw[0]) || has_multiplex_warning(&self.raw[1]);
        let drifted = insns_vs_baseline
            .is_some_and(|r| (r - 1.0).abs() > BASELINE_DRIFT_MAX_FRAC);
        let multiplexed = any_scaled
            || warning_present
            || drifted
            || min_pct.is_some_and(|p| p < MULTIPLEX_COVERAGE_MIN_PCT);
        GroupAudit {
            events,
            min_running_pct: min_pct,
            max_running_pct: max_pct,
            time_enabled_ns: te,
            time_running_ns: tr,
            any_scaled,
            warning_present,
            multiplexed,
            insns_vs_baseline,
            long_implied_runtime_s,
            delta_instructions,
            delta_cycles,
        }
    }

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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top_sites: Vec<HotSite>,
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
    let mut site_periods: BTreeMap<(String, String, &'static str), f64> = BTreeMap::new();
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
            *site_periods
                .entry((dso.to_owned(), symbol.to_owned(), key))
                .or_default() += n;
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
    let mut top_sites: Vec<HotSite> = site_periods
        .into_iter()
        .filter(|(_, p)| *p > 0.0)
        .map(|((dso, symbol, b), period)| HotSite {
            dso,
            symbol,
            bucket: b.to_owned(),
            period,
            share_pct: 100.0 * period / total,
        })
        .collect();
    top_sites.sort_by(|a, b| {
        b.period
            .total_cmp(&a.period)
            .then_with(|| a.dso.cmp(&b.dso))
            .then_with(|| a.symbol.cmp(&b.symbol))
    });
    top_sites.truncate(15);
    Ok(Sampling {
        unresolved: unknown,
        sample,
        event: event.into(),
        periods,
        total,
        top_sites,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_events_and_deltas() {
        let pair=CounterPair{short:Sample{sys_s:0.01,..Default::default()},long:Sample{sys_s:0.02,..Default::default()},raw:[
            "1,000 instructions\n200 cpu-cycles\n1 branch-misses\n0 L1-icache-load-misses\n5 L1-dcache-load-misses\n10 stalled-cycles-frontend\n2(ms) task-clock".into(),
            "3,000 instructions # comment\n1,200 cpu-cycles\n7 branch-misses\n4 L1-icache-load-misses\n7 L1-dcache-load-misses\n510 stall-frontend\n<not supported> stall-backend\n5.20(ms) task-clock\n7 iTLB-load-misses".into()],batch:None,audit:None};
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
        assert_eq!(s.top_sites[0].dso, "/wine/ntdll.so");
        assert_eq!(s.top_sites[0].share_pct, 30.0);
        assert_eq!(s.top_sites[1].dso, "/x/HEX.dll");
    }

    #[test]
    fn batches_starts_with_unmultiplexed_two_counter_baseline() {
        let probe = Probe {
            log: String::new(),
            events: vec![
                "cpu-cycles:u".into(),
                "instructions:u".into(),
                "branch-misses:u".into(),
                "L1-icache-load-misses:u".into(),
                "stall-backend:u".into(),
                "task-clock".into(),
            ],
        };
        let batches = probe.batches();
        assert_eq!(
            batches,
            vec![
                "cpu-cycles:u,instructions:u",
                "cpu-cycles:u,instructions:u,task-clock,branch-misses:u",
                "cpu-cycles:u,instructions:u,L1-icache-load-misses:u",
                "cpu-cycles:u,instructions:u,stall-backend:u",
            ]
        );
    }

    #[test]
    fn multiplexing_percentage_time_enabled_csv_and_drift_detection() {
        let raw_multiplexed = "\
Performance counter statistics:
  11,058,032,123  cpu-cycles:u              # 1.868241 GHz (75.00%)
  26,462,820,201  instructions:u            # 4.464 G/sec (75.00%)
      55,049,935  branch-misses:u           # 9.381 M/sec (74.80%)
  0 L1-icache-load-misses:u (0.00%)
TW-PMU-META
simpleperf W cmd_stat.cpp:123 It seems the number of hardware events are more than available PMU counters, triggering multiplexing
cpu-cycles:u time_enabled=8000000000 time_running=6000000000
";
        let d = stat_detailed(raw_multiplexed);
        assert!(!d.contains_key("L1-icache-load-misses"));
        let cyc = &d["cpu-cycles"];
        assert_eq!(cyc.running_pct, Some(75.0));
        assert_eq!(cyc.time_enabled_ns, Some(8_000_000_000));
        assert_eq!(cyc.time_running_ns, Some(6_000_000_000));
        assert!(cyc.scaled);
        assert!((cyc.implied_runtime_s.unwrap() - 5.91895).abs() < 1e-3);
        assert!(has_multiplex_warning(raw_multiplexed));

        // CSV format with runtime_in_ns + time_enabled_ns and with explicit % column.
        let csv_raw = "\
510426028,instructions,750000000,1000000000,# 4.464 G/sec
250000000,cpu-cycles,99.50%,# 2.500 GHz
";
        let csv_d = stat_detailed(csv_raw);
        assert_eq!(csv_d["instructions"].running_pct, Some(75.0));
        assert!(csv_d["instructions"].scaled);
        assert_eq!(csv_d["cpu-cycles"].running_pct, Some(99.5));
        assert!(!csv_d["cpu-cycles"].scaled);

        // Silent 0.75x drift (Pixel 7 Pro 4-event group without printed %) vs unmultiplexed 2-counter baseline.
        let baseline = CounterPair {
            short: Sample::default(),
            long: Sample::default(),
            raw: [
                "4,250,000,000 instructions:u # 4.400 G/sec\n1,700,000,000 cpu-cycles:u # 1.850 GHz".into(),
                "35,118,440,968 instructions:u # 4.444 G/sec\n14,680,364,926 cpu-cycles:u # 1.857701 GHz".into(),
            ],
            batch: Some("cpu-cycles:u,instructions:u".into()),
            audit: None,
        };
        assert!(baseline.is_baseline_pair());
        let base_audit = baseline.compute_audit(None);
        assert!(!base_audit.multiplexed);
        let base_insns = base_audit.delta_instructions;

        let drifted = CounterPair {
            short: Sample::default(),
            long: Sample::default(),
            raw: [
                "3,273,000,000 instructions:u # 4.400 G/sec\n1,300,000,000 cpu-cycles:u # 1.850 GHz\n100 branch-misses:u".into(),
                "26,462,820,201 instructions:u # 4.464 G/sec\n11,058,032,123 cpu-cycles:u # 1.868241 GHz\n55,049,935 branch-misses:u".into(),
            ],
            batch: Some("cpu-cycles:u,instructions:u,branch-misses:u".into()),
            audit: None,
        };
        assert!(!drifted.is_baseline_pair());
        let drift_audit = drifted.compute_audit(base_insns);
        assert!(drift_audit.multiplexed);
        let ratio = drift_audit.insns_vs_baseline.unwrap();
        assert!((ratio - 0.751).abs() < 0.01, "got ratio={ratio}");
    }
}
