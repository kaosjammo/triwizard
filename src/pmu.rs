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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuestSite {
    pub location: String,
    pub guest_rip: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rva: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    pub period: f64,
    pub share_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jit_share_pct: Option<f64>,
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
    let s = tok
        .trim()
        .trim_matches(|c: char| c == '(' || c == ')' || c == ',')
        .trim();
    let num = s.strip_suffix('%')?.trim();
    let v = num.parse::<f64>().ok()?;
    (v.is_finite() && (0.0..=100.0).contains(&v)).then_some(v)
}

fn parse_running_pct(line: &str) -> Option<f64> {
    if let Some(open) = line.rfind('(')
        && let Some(close) = line[open..].find(')')
    {
        let inner = &line[open..open + close + 1];
        if inner.contains('%')
            && let Some(p) = parse_pct_token(inner)
        {
            return Some(p);
        }
    }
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
    // Do not split on ',' so comma-grouped integers like `1,000,000,000` stay intact.
    let words: Vec<_> = line
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|s| !s.is_empty())
        .collect();
    let parse_num = |raw: &str| {
        raw.trim_end_matches(',')
            .trim_end_matches("ns")
            .replace(',', "")
            .parse::<u64>()
            .ok()
    };
    for (idx, w) in words.iter().enumerate() {
        for key in keys {
            if let Some(rest) = w.strip_prefix(key) {
                if let Some(val) = rest.strip_prefix('=').or_else(|| rest.strip_prefix(':')) {
                    if let Some(n) = parse_num(val) {
                        return Some(n);
                    }
                } else if rest.is_empty()
                    && let Some(next) = words.get(idx + 1)
                    && let Some(n) = parse_num(next)
                {
                    return Some(n);
                }
            }
        }
    }
    None
}

pub fn has_starved_counter(text: &str) -> bool {
    let (body, _) = text.split_once("TW-PMU-META\n").unwrap_or((text, ""));
    for line in body.lines() {
        if line.trim_start().starts_with('#') || line.contains("<not") {
            continue;
        }
        let has_event = line.split_whitespace().any(|w| event(w).is_some())
            || (line.contains(',') && line.split(',').any(|f| event(f).is_some()));
        if !has_event {
            continue;
        }
        if parse_running_pct(line) == Some(0.0) {
            return true;
        }
        if line.contains(',')
            && line
                .split(',')
                .any(|f| f.contains('%') && parse_pct_token(f) == Some(0.0))
        {
            return true;
        }
        if let (Some(en), Some(run)) = (
            parse_kv_u64(line, &["time_enabled", "enabled"]),
            parse_kv_u64(line, &["time_running", "running"]),
        ) && en > 0
            && run == 0
        {
            return true;
        }
    }
    false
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
    let mut ns_fields: Vec<u64> = vec![];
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
            ns_fields.push(ns);
        }
    }
    // Kernel perf_event guarantees time_running <= time_enabled; order pair accordingly
    // so both (running, enabled) and (enabled, running) CSV layouts parse cleanly.
    let (time_running_ns, time_enabled_ns) = match ns_fields.as_slice() {
        [a, b, ..] => (Some((*a).min(*b)), Some((*a).max(*b))),
        [a] => (Some(*a), None),
        [] => (None, None),
    };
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
    // Start with a dedicated unmultiplexed 2-counter hardware baseline (cpu-cycles, instructions),
    // then pair at most one miss/stall hardware event per batch (<= 3 hardware counters, plus
    // optional software task-clock on the first miss batch) so ratios stay paired without
    // triggering 3-counter hardware PMU multiplexing.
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
        let parsed = stat_detailed(&self.raw[1])
            .keys()
            .filter(|k| k.as_str() != "task-clock")
            .count();
        let requested = self.batch.as_deref().map_or(0, |b| {
            b.split(',')
                .filter_map(event)
                .filter(|k| *k != "task-clock")
                .count()
        });
        parsed.max(requested)
    }

    pub fn is_baseline_pair(&self) -> bool {
        if has_starved_counter(&self.raw[0]) || has_starved_counter(&self.raw[1]) {
            return false;
        }
        if let Some(b) = &self.batch {
            let req_hw: Vec<&str> = b
                .split(',')
                .filter_map(event)
                .filter(|k| *k != "task-clock")
                .collect();
            if req_hw.is_empty()
                || req_hw.len() > 2
                || !req_hw
                    .iter()
                    .all(|k| matches!(*k, "cpu-cycles" | "instructions"))
            {
                return false;
            }
        }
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
        // Pick (time_enabled_ns, time_running_ns) from the single counter with minimum r/e.
        let mut worst_time: Option<(u64, u64)> = None;
        for cs in short_d.values().chain(long_d.values()) {
            any_scaled |= cs.scaled;
            if let Some(p) = cs.running_pct {
                min_pct = Some(min_pct.map_or(p, |m| m.min(p)));
                max_pct = Some(max_pct.map_or(p, |m| m.max(p)));
            }
        }
        for cs in long_d.values() {
            if let (Some(e), Some(r)) = (cs.time_enabled_ns, cs.time_running_ns) {
                let is_worse = match worst_time {
                    None => true,
                    Some((ce, cr)) if e > 0 && ce > 0 => {
                        (r as u128) * (ce as u128) < (cr as u128) * (e as u128)
                    }
                    Some((_, cr)) => r < cr,
                };
                if is_worse {
                    worst_time = Some((e, r));
                }
            }
        }
        let starved = has_starved_counter(&self.raw[0]) || has_starved_counter(&self.raw[1]);
        if starved {
            any_scaled = true;
            min_pct = Some(0.0);
        }
        let te = worst_time.map(|(e, _)| e);
        let tr = worst_time.map(|(_, r)| r);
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub top_guest_sites: Vec<GuestSite>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jit_attributed_pct: Option<f64>,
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
fn resolve_unknown(
    data: &str,
    periods: &mut Values,
    total: f64,
    unknown: f64,
) -> Option<(f64, Values)> {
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
    for (key, value) in &matched {
        *periods.entry(key.clone()).or_default() += *value;
    }
    Some((resolved, matched))
}

#[derive(Debug, Clone)]
struct JitMapEntry {
    host_start: u64,
    host_end: u64,
    guest_rip: u64,
    hint_module: Option<String>,
    hint_rva: Option<u64>,
    region: Option<String>,
    seq: usize,
}

fn parse_jit_map(text: &str) -> Vec<JitMapEntry> {
    let mut entries = vec![];
    for (seq, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        let (Some(addr_s), Some(len_s)) = (words.next(), words.next()) else {
            continue;
        };
        let Ok(host_start) = u64::from_str_radix(addr_s.trim_start_matches("0x"), 16) else {
            continue;
        };
        let Ok(host_len) = u64::from_str_radix(len_s.trim_start_matches("0x"), 16) else {
            continue;
        };
        if host_start == 0 || host_len == 0 {
            continue;
        }
        let mut guest_rip = None;
        let mut hint_module = None;
        let mut hint_rva = None;
        let mut region = None;
        for tok in words {
            if let Some(hex_rip) = tok.strip_prefix("guest:") {
                guest_rip = u64::from_str_radix(hex_rip.trim_start_matches("0x"), 16).ok();
            } else if guest_rip.is_none() && tok.starts_with("0x") {
                guest_rip = u64::from_str_radix(tok.trim_start_matches("0x"), 16).ok();
            } else if let Some((m, rva_s)) = tok.split_once("+0x") {
                if !m.is_empty()
                    && let Ok(rva) = u64::from_str_radix(rva_s, 16)
                {
                    hint_module = Some(m.to_owned());
                    hint_rva = Some(rva);
                }
            } else if tok == "hot" || tok == "cold" {
                region = Some(tok.to_owned());
            }
        }
        if let Some(rip) = guest_rip {
            entries.push(JitMapEntry {
                host_start,
                host_end: host_start.saturating_add(host_len),
                guest_rip: rip,
                hint_module,
                hint_rva,
                region,
                seq,
            });
        }
    }
    // Sort by host_start ascending; keep seq descending on identical starts so latest publish wins.
    entries.sort_by(|a, b| a.host_start.cmp(&b.host_start).then_with(|| b.seq.cmp(&a.seq)));
    entries
}

fn lookup_jit_entry(entries: &[JitMapEntry], max_len: u64, ip: u64) -> Option<&JitMapEntry> {
    if entries.is_empty() || max_len == 0 {
        return None;
    }
    let idx = entries.partition_point(|e| e.host_start <= ip);
    // Walk backwards from `idx` over potentially overlapping intervals; pick latest `seq`.
    let mut best: Option<&JitMapEntry> = None;
    for e in entries[..idx].iter().rev() {
        if ip < e.host_end {
            if best.is_none_or(|b| e.seq > b.seq) {
                best = Some(e);
            }
        } else if ip.saturating_sub(e.host_start) >= max_len {
            break;
        }
    }
    best
}

fn parse_pe_module_name(raw_name: &str) -> Option<String> {
    let trimmed = raw_name.trim().trim_matches(|c| c == '[' || c == ']');
    let name = if let Some((_, pe)) = trimmed.split_once("tw-pe:") {
        pe
    } else {
        trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed)
    };
    let low = name.to_ascii_lowercase();
    if (low.ends_with(".exe") || low.ends_with(".dll")) && !name.is_empty() {
        Some(name.to_owned())
    } else {
        None
    }
}

fn resolve_guest_sites(
    maps: &str,
    pcs: &str,
    jit_map_text: &str,
    total: f64,
    jit_total: f64,
) -> (Vec<GuestSite>, Option<f64>) {
    let jit_entries = parse_jit_map(jit_map_text);
    if jit_entries.is_empty() || total <= 0.0 {
        return (vec![], None);
    }
    let max_len = jit_entries
        .iter()
        .map(|e| e.host_end.saturating_sub(e.host_start))
        .max()
        .unwrap_or(0);
    let hex = |s: &str| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok();
    // Map each PID's PE modules to their [min_lo, max_hi) image spans for guest RIP -> module+RVA.
    let mut mod_spans: BTreeMap<(&str, String), (u64, u64)> = BTreeMap::new();
    let mut rwx_by_pid: BTreeMap<&str, Vec<core::ops::Range<u64>>> = BTreeMap::new();
    for line in maps.lines() {
        let mut fields = line.split_whitespace();
        let (Some(pid), Some(range), Some(perms)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Some((lo_s, hi_s)) = range.split_once('-') else {
            continue;
        };
        let (Some(lo), Some(hi)) = (hex(lo_s), hex(hi_s)) else {
            continue;
        };
        let name = fields.next().unwrap_or_default();
        if perms.starts_with("rwx") && (name.is_empty() || name.starts_with("[anon:")) {
            rwx_by_pid.entry(pid).or_default().push(lo..hi);
        }
        if let Some(mod_name) = parse_pe_module_name(name) {
            mod_spans
                .entry((pid, mod_name))
                .and_modify(|(mlo, mhi)| {
                    *mlo = (*mlo).min(lo);
                    *mhi = (*mhi).max(hi);
                })
                .or_insert((lo, hi));
        }
    }
    let mut by_pid_mods: BTreeMap<&str, Vec<(String, u64, u64)>> = BTreeMap::new();
    for ((pid, name), (lo, hi)) in mod_spans {
        by_pid_mods.entry(pid).or_default().push((name, lo, hi));
    }

    let mut agg: BTreeMap<(String, u64, Option<String>, Option<u64>, Option<String>), f64> =
        BTreeMap::new();
    let mut attributed = 0.0f64;
    let mut observed_rwx = 0.0f64;
    let mut pcs_total = 0.0f64;
    for line in pcs.lines() {
        let mut fields = line.split_whitespace();
        let (Some(pid), Some(ip_s), Some(per_s)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (Some(ip), Ok(period_u64)) = (hex(ip_s), per_s.parse::<u64>()) else {
            continue;
        };
        let period = period_u64 as f64;
        pcs_total += period;
        let in_rwx = rwx_by_pid
            .get(pid)
            .is_some_and(|rwx| rwx.iter().any(|r| r.contains(&ip)));
        if in_rwx {
            observed_rwx += period;
        }
        // When RWX maps are present, require this PID's PC to lie in an RWX JIT mapping so
        // overlapping VAs from other Wine/helper processes are never falsely attributed.
        if !rwx_by_pid.is_empty() && !in_rwx {
            continue;
        }
        if let Some(entry) = lookup_jit_entry(&jit_entries, max_len, ip) {
            attributed += period;
            let matched_mod = by_pid_mods.get(pid).and_then(|ms| {
                ms.iter()
                    .find(|(_, lo, hi)| entry.guest_rip >= *lo && entry.guest_rip < *hi)
            });
            // Keep hex-rune's authoritative PEB `main+0x<rva>` even when android-direct only
            // tags `.text` (`ImageBase + 0x1000`), using `TW-MAPS` only for the `.exe` name.
            let (module, rva, location) =
                if entry.hint_module.as_deref() == Some("main")
                    && let Some(hint_rva) = entry.hint_rva
                {
                    let mod_name = matched_mod
                        .map(|(m, _, _)| m.clone())
                        .unwrap_or_else(|| "main".to_owned());
                    let loc = format!("{mod_name}+0x{hint_rva:x}");
                    (Some(mod_name), Some(hint_rva), loc)
                } else if let Some((m, lo, _)) = matched_mod {
                    let off = entry.guest_rip - *lo;
                    (Some(m.clone()), Some(off), format!("{m}+0x{off:x}"))
                } else if let (Some(m), Some(off)) = (&entry.hint_module, entry.hint_rva) {
                    (Some(m.clone()), Some(off), format!("{m}+0x{off:x}"))
                } else {
                    (None, None, format!("guest:0x{:x}", entry.guest_rip))
                };
            *agg.entry((location, entry.guest_rip, module, rva, entry.region.clone()))
                .or_default() += period;
        }
    }
    if attributed <= 0.0 {
        return (vec![], None);
    }
    // If `simpleperf report --raw-period` fell back to `%` mode (`total ≈ 100.0`), normalize
    // raw `TW-PCS` periods against `pcs_total` / `observed_rwx` instead of `%` totals.
    let unit_mismatch = pcs_total > 0.0 && (pcs_total - total).abs() > total * 0.05;
    let total_denom = if unit_mismatch { pcs_total } else { total };
    let jit_denom = if !unit_mismatch && jit_total > 0.0 {
        jit_total
    } else if observed_rwx > 0.0 {
        observed_rwx
    } else {
        attributed
    };
    let mut sites: Vec<GuestSite> = agg
        .into_iter()
        .filter(|(_, p)| *p > 0.0)
        .map(|((location, guest_rip, module, rva, region), period)| GuestSite {
            location,
            guest_rip,
            module,
            rva,
            region,
            period,
            share_pct: 100.0 * period / total_denom,
            jit_share_pct: (jit_denom > 0.0).then_some(100.0 * period / jit_denom),
        })
        .collect();
    sites.sort_by(|a, b| {
        b.period
            .total_cmp(&a.period)
            .then_with(|| a.location.cmp(&b.location))
    });
    sites.truncate(25);
    let attributed_pct = (jit_denom > 0.0).then_some((100.0 * attributed / jit_denom).min(100.0));
    (sites, attributed_pct)
}

// --raw-period avoids rounding away thousands of small, anonymous symbols.
pub fn report(text: &str, sample: Sample, event: &str) -> Result<Sampling> {
    let mut periods = Values::new();
    let mut total = 0.;
    let (summary, raw_all) = text.split_once("TW-MAPS\n").unwrap_or((text, ""));
    let (raw_maps_pcs, jit_map_text) = raw_all
        .split_once("TW-JIT-MAP\n")
        .unwrap_or((raw_all, ""));
    let mut unknown = 0.;
    let mut anonymous_named = false;
    let mut site_periods: BTreeMap<(String, String, String), f64> = BTreeMap::new();
    for line in summary.lines() {
        let mut words = line.split_whitespace();
        let (Some(count), Some(dso), Some(first_sym)) = (words.next(), words.next(), words.next())
        else {
            continue;
        };
        let Ok(n) = count.trim_end_matches('%').replace(',', "").parse::<f64>() else {
            continue;
        };
        if n.is_finite() && n >= 0. {
            let mut symbol = first_sym.to_owned();
            for w in words {
                symbol.push(' ');
                symbol.push_str(w);
            }
            let key = bucket(dso, &symbol);
            if dso == "[unknown]" && key == "other" {
                unknown += n;
            }
            anonymous_named |= key == "jit_anon" || dso.contains("tw-pe:");
            *periods.entry(key.into()).or_default() += n;
            *site_periods
                .entry((dso.to_owned(), symbol, key.to_owned()))
                .or_default() += n;
            total += n;
        }
    }
    ensure!(
        total > 0.,
        "no sample periods: {}",
        text.chars().take(500).collect::<String>()
    );
    if unknown > 0.
        && !anonymous_named
        && let Some((resolved, matched)) =
            resolve_unknown(raw_maps_pcs, &mut periods, total, unknown)
    {
        let keep_ratio = ((unknown - resolved) / unknown).clamp(0.0, 1.0);
        for ((dso, _, b), period) in site_periods.iter_mut() {
            if dso == "[unknown]" && b == "other" {
                *period *= keep_ratio;
            }
        }
        site_periods.retain(|_, p| *p > 0.0);
        for (bucket_name, value) in matched {
            if value > 0.0 {
                *site_periods
                    .entry((
                        "[resolved]".to_owned(),
                        format!("[{bucket_name}]"),
                        bucket_name,
                    ))
                    .or_default() += value;
            }
        }
        unknown -= resolved;
    }
    let (top_guest_sites, jit_attributed_pct) = if !jit_map_text.is_empty()
        && let Some((maps, pcs)) = raw_maps_pcs.split_once("TW-PCS\n")
    {
        let jit_total = periods.get("jit_anon").copied().unwrap_or(0.0);
        resolve_guest_sites(maps, pcs, jit_map_text, total, jit_total)
    } else {
        (vec![], None)
    };
    let mut top_sites: Vec<HotSite> = site_periods
        .into_iter()
        .filter(|(_, p)| *p > 0.0)
        .map(|((dso, symbol, bucket), period)| HotSite {
            dso,
            symbol,
            bucket,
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
        top_guest_sites,
        jit_attributed_pct,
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

    #[test]
    fn edge_cases_comma_kv_starved_consistent_time_cpp_symbols_and_resolved_top_sites() {
        // 1. Comma-grouped time_enabled / time_running must not split on thousands commas.
        let comma_raw = "\
  10,000 instructions:u # 4.0 G/sec
TW-PMU-META
instructions:u time_enabled=1,000,000,000, time_running=750,000,000;
";
        let d = stat_detailed(comma_raw);
        let ins = &d["instructions"];
        assert_eq!(ins.time_enabled_ns, Some(1_000_000_000));
        assert_eq!(ins.time_running_ns, Some(750_000_000));
        assert_eq!(ins.running_pct, Some(75.0));
        assert!(ins.scaled);

        // 2. Demangled multi-word C++ symbols must not be truncated at the first space.
        let cpp = "60 /x/HEX.dll void Foo::bar(int)\n40 /wine/ntdll.so std::vector<int, std::allocator<int>>\n";
        let s = report(cpp, Sample::default(), "cpu-cycles").unwrap();
        assert_eq!(s.top_sites[0].symbol, "void Foo::bar(int)");
        assert_eq!(
            s.top_sites[1].symbol,
            "std::vector<int, std::allocator<int>>"
        );

        // 3. GroupAudit (time_enabled_ns, time_running_ns) must come from one consistent counter.
        let mixed_time = CounterPair {
            short: Sample::default(),
            long: Sample::default(),
            raw: [
                "100 instructions:u\n50 cpu-cycles:u\n1.0(ms) task-clock".into(),
                "1,100 instructions:u\n550 cpu-cycles:u\n2.0(ms) task-clock\nTW-PMU-META\ncpu-cycles:u time_enabled=1000 time_running=750\ntask-clock time_enabled=2000 time_running=2000\n".into(),
            ],
            batch: Some("cpu-cycles:u,instructions:u,task-clock".into()),
            audit: None,
        };
        let ma = mixed_time.compute_audit(None);
        assert_eq!((ma.time_enabled_ns, ma.time_running_ns), (Some(1000), Some(750)));
        assert_eq!(ma.min_running_pct, Some(75.0));
        assert!(ma.multiplexed);

        // 5. Starved 3rd event (0.00%) must prevent is_baseline_pair() and flag MULTIPLEXED/SCALED.
        let starved_pair = CounterPair {
            short: Sample::default(),
            long: Sample::default(),
            raw: [
                "100 instructions:u\n50 cpu-cycles:u\n0 branch-misses:u (0.00%)".into(),
                "2,100 instructions:u\n1,050 cpu-cycles:u\n0 branch-misses:u ( 0.0% )".into(),
            ],
            batch: Some("cpu-cycles:u,instructions:u,branch-misses:u".into()),
            audit: None,
        };
        assert!(!starved_pair.is_baseline_pair());
        assert_eq!(starved_pair.hw_event_count(), 3);
        let sa = starved_pair.compute_audit(None);
        assert!(sa.any_scaled);
        assert!(sa.multiplexed);
        assert_eq!(sa.min_running_pct, Some(0.0));

        // 6a. CSV swapped (enabled, running) order and spaced 0.0% rejection.
        let csv = "\
500000,instructions,1000000000,750000000,# 4.0 G/sec
0,branch-misses,( 0.0% ),# 0 /sec
";
        let cd = stat_detailed(csv);
        assert!(!cd.contains_key("branch-misses"));
        assert!(has_starved_counter(csv));
        assert_eq!(cd["instructions"].time_running_ns, Some(750_000_000));
        assert_eq!(cd["instructions"].time_enabled_ns, Some(1_000_000_000));
        assert_eq!(cd["instructions"].running_pct, Some(75.0));
        assert!(cd["instructions"].scaled);

        // 6b. resolve_unknown() must keep top_sites buckets aligned with Sampling.periods.
        let raw_res = "100 [unknown] x\nTW-MAPS\n5 100-200 rwxp\n5 300-400 r-xp [anon:tw-pe:hex.dll]\nTW-PCS\n5 0x123 30\n5 0x345 45\n6 0x123 25\n";
        let sr = report(raw_res, Sample::default(), "cpu-cycles").unwrap();
        let top_sum: f64 = sr.top_sites.iter().map(|h| h.period).sum();
        assert!((top_sum - 100.0).abs() < 1e-6);
        assert_eq!(sr.top_sites[0].bucket, "hex_dll");
        assert_eq!(sr.top_sites[0].period, 45.0);
        assert_eq!(sr.top_sites[1].bucket, "jit_anon");
        assert_eq!(sr.top_sites[1].period, 30.0);
        assert_eq!(sr.top_sites[2].bucket, "other");
        assert_eq!(sr.top_sites[2].period, 25.0);
    }

    #[test]
    fn jit_map_attributes_rwx_pcs_to_guest_rvas_and_hot_cold_regions() {
        let raw = "\
100 [unknown] x
TW-MAPS
5 70000000-70080000 rwxp
5 140000000-140200000 r-xp [anon:tw-pe:openttd.exe]
5 140200000-140400000 r--p [anon:tw-pe:openttd.exe]
TW-PCS
5 0x70001010 40
5 0x70001040 15
5 0x7003f008 20
5 0x70005010 10
5 0x140001000 15
TW-JIT-MAP
70001000 80 guest:0x140001250 main+0x1250 hot insns=18 blocks=3
7003f000 40 guest:0x140001250 main+0x1250 cold insns=18 blocks=3
70005000 40 guest:0x7fff10002222 hot insns=4 blocks=1
70005000 40 guest:0x7fff10003333 hot insns=6 blocks=2
";
        let s = report(raw, Sample::default(), "cpu-cycles:u").unwrap();
        assert_eq!(s.periods["jit_anon"], 85.0);
        assert_eq!(s.periods["other"], 15.0);
        assert_eq!(s.unresolved, 0.0);
        assert!((s.jit_attributed_pct.unwrap() - 100.0).abs() < 1e-6);
        assert_eq!(s.top_guest_sites.len(), 3);
        // 40 + 15 = 55 in openttd.exe+0x1250 (hot), resolved from TW-MAPS PE span!
        assert_eq!(s.top_guest_sites[0].location, "openttd.exe+0x1250");
        assert_eq!(s.top_guest_sites[0].module.as_deref(), Some("openttd.exe"));
        assert_eq!(s.top_guest_sites[0].rva, Some(0x1250));
        assert_eq!(s.top_guest_sites[0].region.as_deref(), Some("hot"));
        assert_eq!(s.top_guest_sites[0].period, 55.0);
        assert!((s.top_guest_sites[0].share_pct - 55.0).abs() < 1e-6);
        // 20 in openttd.exe+0x1250 (cold)
        assert_eq!(s.top_guest_sites[1].location, "openttd.exe+0x1250");
        assert_eq!(s.top_guest_sites[1].region.as_deref(), Some("cold"));
        assert_eq!(s.top_guest_sites[1].period, 20.0);
        // 10 in external guest RIP — latest publish (0x7fff10003333) wins over stale 0x7fff10002222!
        assert_eq!(s.top_guest_sites[2].location, "guest:0x7fff10003333");
        assert_eq!(s.top_guest_sites[2].guest_rip, 0x7fff_1000_3333);
        assert_eq!(s.top_guest_sites[2].period, 10.0);
    }

    #[test]
    fn jit_map_guards_cross_pid_rwx_preserves_peb_rva_and_handles_pct_fallback() {
        // 1. Cross-PID non-RWX VA overlap (pid 9 hits 0x70001010 with NO rwx map) must NOT be attributed.
        // 2. android-direct tags only `.text` starting at ImageBase+0x1000 (0x140001000),
        //    yet PEB `main+0x1250` must stay `openttd.exe+0x1250` (not shifted to `0x250`!).
        // 3. Summary fell back to `%` mode (`total == 100.0`) while TW-PCS has raw periods (sum = 100,000):
        //    share_pct and jit_attributed_pct must normalize by `pcs_total` / `observed_rwx` (not `100.0`!).
        let raw = "\
80.00% //anon jit
20.00% libc.so.6 helper
TW-MAPS
5 70000000-70080000 rwxp
5 140001000-140200000 r-xp [anon:tw-pe:openttd.exe]
9 70000000-70080000 r-xp /system/lib64/libc.so
TW-PCS
5 0x70001010 60000
5 0x70009000 20000
9 0x70001010 20000
TW-JIT-MAP
70001000 80 guest:0x140001250 main+0x1250 hot insns=18 blocks=3
";
        let s = report(raw, Sample::default(), "cpu-cycles:u").unwrap();
        assert_eq!(s.top_guest_sites.len(), 1);
        let site = &s.top_guest_sites[0];
        // PID 9's 20,000 periods were excluded (not RWX), leaving only PID 5's 60,000.
        assert_eq!(site.period, 60_000.0);
        // Preserves exact PEB RVA 0x1250 while still resolving module name `openttd.exe`!
        assert_eq!(site.location, "openttd.exe+0x1250");
        assert_eq!(site.module.as_deref(), Some("openttd.exe"));
        assert_eq!(site.rva, Some(0x1250));
        // Normalized against pcs_total=100,000 (60%) and observed_rwx=80,000 (75%)!
        assert!((site.share_pct - 60.0).abs() < 1e-6);
        assert!((site.jit_share_pct.unwrap() - 75.0).abs() < 1e-6);
        assert!((s.jit_attributed_pct.unwrap() - 75.0).abs() < 1e-6);
    }
}
