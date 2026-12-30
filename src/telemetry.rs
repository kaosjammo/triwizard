use super::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Reading {
    pub uptime_s: f64,
    pub thermal_c: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal_status: Option<u8>,
    pub policies: Vec<Policy>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub time_in_state_ms: BTreeMap<String, BTreeMap<String, u64>>,
    pub battery_c: Option<f64>,
    pub status: Option<String>,
    pub usb: Option<bool>,
    pub powered: Option<bool>,
    pub charge_uah: Option<i64>,
    pub voltage_uv: Option<i64>,
    pub current_ua: Option<i64>,
    pub memory: Option<Memory>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClusterEnergy {
    pub active_s: f64,
    pub ghz_s: f64,
    pub mean_mhz: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Policy {
    pub id: String,
    pub cpus: String,
    pub mhz: f64,
    pub max_mhz: f64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Memory {
    pub processes: usize,
    pub pss_kib: u64,
    pub rss_kib: u64,
    pub private_dirty_kib: u64,
}
impl Reading {
    pub fn soc(&self) -> Option<f64> {
        self.thermal_c
            .iter()
            .filter(|(k, _)| {
                let key = k.to_lowercase();
                ["cpu", "soc", "ap_therm", "cluster", "tsens", "virtual-skin"]
                    .iter()
                    .any(|s| key.contains(s))
            })
            .map(|(_, v)| *v)
            .reduce(f64::max)
    }
    pub fn cpu_big_c(&self) -> Option<f64> {
        self.thermal_c
            .iter()
            .find(|(k, _)| {
                let low = k.to_lowercase();
                low.ends_with("/big") || low == "big"
            })
            .map(|(_, v)| *v)
    }
    pub fn skin_c(&self) -> Option<f64> {
        let find = |pred: fn(&str) -> bool| {
            self.thermal_c
                .iter()
                .find(|(k, _)| pred(&k.to_lowercase()))
                .map(|(_, v)| *v)
        };
        find(|k| k.ends_with("/virtual-skin") || k == "virtual-skin")
            .or_else(|| find(|k| k.contains("virtual-skin")))
            .or_else(|| find(|k| k.ends_with("/skin")))
            .or_else(|| find(|k| k.contains("quiet_therm")))
    }
    pub fn big(&self) -> Option<f64> {
        self.policies
            .iter()
            .max_by(|a, b| a.max_mhz.total_cmp(&b.max_mhz))
            .map(|p| p.mhz)
    }
}

pub fn parse(raw: &str) -> Reading {
    let mut r = Reading::default();
    let mut mem = Memory::default();
    let mut fields = [0; 3];
    let mut expected = 0;
    let mut ac = None;
    let mut wireless = None;
    let mut dock = false;
    for line in raw.lines().map(str::trim) {
        let words: Vec<_> = line.split_whitespace().collect();
        match words.as_slice() {
            ["UP", n, ..] => r.uptime_s = n.parse().unwrap_or_default(),
            ["ZONE", id, kind, n] => {
                if let Ok(mut temp) = n.parse::<f64>() {
                    if temp.abs() > 200. {
                        temp /= 1000.;
                    }
                    if (-40.0..=160.).contains(&temp) {
                        r.thermal_c.insert(format!("{id}/{kind}"), temp);
                    }
                }
            }
            ["THERM_STATUS", n] => {
                r.thermal_status = n.parse::<u8>().ok();
            }
            ["THERM", name, n] => {
                if let Ok(temp) = n.parse::<f64>()
                    && (-40.0..=160.).contains(&temp)
                    && temp != 0.0
                {
                    r.thermal_c.insert(format!("thermalservice/{name}"), temp);
                }
            }
            ["TSTATE", pol, pairs @ ..] => {
                let entry = r.time_in_state_ms.entry((*pol).to_string()).or_default();
                for pair in pairs {
                    if let Some((khz, ticks)) = pair.split_once(':')
                        && khz.parse::<u32>().is_ok()
                        && let Ok(t) = ticks.parse::<u64>()
                    {
                        // Linux cpufreq time_in_state is reported in 10ms USER_HZ ticks.
                        entry.insert(khz.to_string(), t.saturating_mul(10));
                    }
                }
            }
            ["FREQ", id, cur, max, cpus @ ..] => {
                if let (Ok(c), Ok(m)) = (cur.parse::<u32>(), max.parse::<u32>()) {
                    r.policies.push(Policy {
                        id: id.to_string(),
                        cpus: cpus.join(" "),
                        mhz: c as f64 / 1000.,
                        max_mhz: m as f64 / 1000.,
                    });
                }
            }
            ["PID", _] => expected += 1,
            [key, n, "kB"] => {
                if let Some(i) = ["Pss:", "Rss:", "Private_Dirty:"]
                    .iter()
                    .position(|k| k == key)
                    && let Ok(v) = n.parse::<u64>()
                {
                    fields[i] += 1;
                    match i {
                        0 => mem.pss_kib += v,
                        1 => mem.rss_kib += v,
                        _ => mem.private_dirty_kib += v,
                    }
                }
            }
            _ => {
                if let Some((k, v)) = line.split_once(':') {
                    let v = v.trim();
                    let n = v.parse::<i64>().ok();
                    match k {
                        "temperature" | "temp" => r.battery_c = n.map(|v| v as f64 / 10.),
                        "USB powered" => r.usb = v.parse().ok(),
                        "AC powered" => ac = v.parse::<bool>().ok(),
                        "Wireless powered" => wireless = v.parse::<bool>().ok(),
                        "Dock powered" => dock = v == "true",
                        "status" => {
                            r.status = Some(
                                match v {
                                    "2" => "Charging",
                                    "3" => "Discharging",
                                    "4" => "Not charging",
                                    "5" => "Full",
                                    _ => v,
                                }
                                .into(),
                            )
                        }
                        "charge_counter" | "Charge counter" => r.charge_uah = n,
                        "voltage" => r.voltage_uv = n.and_then(|n| n.checked_mul(1000)),
                        "voltage_now" => r.voltage_uv = n,
                        "current_now" => r.current_ua = n,
                        _ => {}
                    }
                }
            }
        }
    }
    r.powered = match (r.usb, ac, wireless, dock) {
        (Some(true), _, _, _) | (_, Some(true), _, _) | (_, _, Some(true), _) | (_, _, _, true) => {
            Some(true)
        }
        (Some(false), Some(false), Some(false), false) => Some(false),
        _ => None,
    };
    if expected > 0 && fields == [expected; 3] {
        mem.processes = expected;
        r.memory = Some(mem);
    }
    r
}

// Integrate charge-counter steps at the mean measured voltage. A single
// plugged, unknown, reset or increasing interval invalidates the whole launch.
pub fn energy(samples: &[Reading]) -> Option<f64> {
    if samples.len() < 2
        || samples
            .iter()
            .any(|s| s.powered != Some(false) || s.status.as_deref() != Some("Discharging"))
    {
        return None;
    }
    let mut total = 0.;
    for p in samples.windows(2) {
        let a = p[0].charge_uah?;
        let b = p[1].charge_uah?;
        let v = p[0].voltage_uv? as f64 + p[1].voltage_uv? as f64;
        if b <= 0 || a < b || !(4e6..=12e6).contains(&v) {
            return None;
        }
        total += (a - b) as f64 * v / 2e9;
    }
    (total > 0.).then_some(total)
}

/// Compute per-policy wall residency, frequency-integrated GHz-seconds (hardware
/// policy-residency compute-energy proxy from Linux `cpufreq/stats/time_in_state` deltas;
/// includes idle ticks within each policy), and mean frequency in MHz.
pub fn cluster_ghz_s(start: &Reading, end: &Reading) -> BTreeMap<String, ClusterEnergy> {
    let mut out = BTreeMap::new();
    for (pol, end_map) in &end.time_in_state_ms {
        let Some(start_map) = start.time_in_state_ms.get(pol) else {
            continue;
        };
        let mut active_ms = 0u64;
        let mut khz_ms = 0f64;
        for (khz_str, &end_ms) in end_map {
            let Ok(khz) = khz_str.parse::<u32>() else {
                continue;
            };
            let start_ms = start_map.get(khz_str).copied().unwrap_or(0);
            if let Some(delta_ms) = end_ms.checked_sub(start_ms)
                && delta_ms > 0
            {
                active_ms = active_ms.saturating_add(delta_ms);
                khz_ms += (khz as f64) * (delta_ms as f64);
            }
        }
        if active_ms > 0 {
            let active_s = active_ms as f64 / 1000.0;
            let ghz_s = khz_ms / 1e9;
            let mean_mhz = (khz_ms / active_ms as f64) / 1000.0;
            out.insert(
                pol.clone(),
                ClusterEnergy {
                    active_s,
                    ghz_s,
                    mean_mhz,
                },
            );
        }
    }
    out
}

pub fn total_active_ghz_s(start: &Reading, end: &Reading) -> Option<f64> {
    let clusters = cluster_ghz_s(start, end);
    if clusters.is_empty() {
        return None;
    }
    let total: f64 = clusters.values().map(|c| c.ghz_s).sum();
    (total > 0.0).then_some(total)
}
#[derive(PartialEq, Debug)]
pub enum Gate {
    Ready,
    Wait,
    Timeout,
}
pub fn gate(r: &Reading, limit: f64, elapsed: u64, timeout: u64) -> Gate {
    if r.battery_c.is_some_and(|v| v <= limit) && r.soc().is_none_or(|v| v <= 46.) {
        Gate::Ready
    } else if elapsed >= timeout {
        Gate::Timeout
    } else {
        Gate::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BAT: &str = "AC powered: false\n USB powered: false\n Wireless powered: false\n status: 3\n temperature: 328\n voltage: 4000\n Charge counter: 3100000";
    #[test]
    fn charging_suppresses_energy() {
        let a = parse(BAT);
        let mut b = parse(&format!(
            "{BAT}\ncharge_counter: 3099000\ncurrent_now: -505000"
        ));
        assert_eq!(energy(&[a.clone(), b.clone()]), Some(4.));
        assert_eq!(b.current_ua, Some(-505000));
        for k in ["USB", "AC", "Wireless"] {
            let c = parse(&BAT.replace(
                &format!("{k} powered: false"),
                &format!("{k} powered: true"),
            ));
            assert_eq!(energy(&[c, b.clone()]), None);
        }
        b.status = Some("Charging".into());
        assert_eq!(energy(&[a, b]), None);
        assert!(energy(&[]).is_none());
    }
    #[test]
    fn clusters_and_gate() {
        let mut r = parse(&format!(
            "{BAT}\nZONE 3 cpu7 47400\nZONE 5 skin 35200\nFREQ policy7 2265600 3398400 7\nFREQ policy0 400000 1800000 0 1 2"
        ));
        assert_eq!(r.big(), Some(2265.6));
        assert_eq!(r.soc(), Some(47.4));
        assert_eq!(gate(&r, 34., 10, 180), Gate::Wait);
        assert_eq!(gate(&r, 34., 180, 180), Gate::Timeout);
        r.thermal_c.clear();
        assert_eq!(gate(&r, 34., 10, 180), Gate::Ready);
        assert_eq!(gate(&r, 30., 10, 180), Gate::Wait);
        assert_eq!(gate(&Reading::default(), 34., 180, 180), Gate::Timeout);
    }
    #[test]
    fn complete_trees_only() {
        let one = "PID 1\nRss: 100 kB\nPss: 70 kB\nPss_File: 1 kB\nPrivate_Dirty: 10 kB\n";
        assert_eq!(
            parse(&format!("{one}{one}")).memory,
            Some(Memory {
                processes: 2,
                pss_kib: 140,
                rss_kib: 200,
                private_dirty_kib: 20
            })
        );
        assert_eq!(parse(&format!("{one}PID 3")).memory, None);
    }
    #[test]
    fn thermalservice_and_time_in_state_deltas() {
        let a = parse(
            "UP 100.0\nTHERM_STATUS 0\nTHERM BIG 52.5\nTHERM VIRTUAL-SKIN 33.4\nTSTATE policy0 300000:100 1800000:50\nTSTATE policy6 500000:200 2850000:10\n",
        );
        let b = parse(
            "UP 102.0\nTHERM_STATUS 1\nTHERM BIG 68.0\nTHERM VIRTUAL-SKIN 38.2\nTSTATE policy0 300000:150 1800000:100\nTSTATE policy6 500000:200 2850000:110\n",
        );
        assert_eq!(a.thermal_status, Some(0));
        assert_eq!(b.thermal_status, Some(1));
        assert_eq!(b.cpu_big_c(), Some(68.0));
        assert_eq!(b.skin_c(), Some(38.2));
        assert_eq!(b.soc(), Some(38.2));
        let clusters = cluster_ghz_s(&a, &b);
        let big = clusters.get("policy6").expect("policy6 delta");
        assert!((big.active_s - 1.0).abs() < 1e-6);
        assert!((big.ghz_s - 2.85).abs() < 1e-6);
        assert!((big.mean_mhz - 2850.0).abs() < 1e-6);
        let total = total_active_ghz_s(&a, &b).expect("total ghz_s");
        // policy0: 0.5s * 0.3GHz + 0.5s * 1.8GHz = 1.05 GHz*s; policy6: 2.85 GHz*s -> 3.90
        assert!((total - 3.90).abs() < 1e-6);

        // Scientific-notation ThermalHAL sentinels and NaN must be rejected, and exact
        // virtual-skin must take priority over quiet_therm / thermal_zone ASCII order.
        let c = parse(
            "THERM BAD_MIN -3.4028235E38\nTHERM BAD_NAN NaN\nZONE 0 quiet_therm 29000\nTHERM VIRTUAL-SKIN 36.5\n",
        );
        assert!(!c.thermal_c.contains_key("thermalservice/BAD_MIN"));
        assert!(!c.thermal_c.contains_key("thermalservice/BAD_NAN"));
        assert_eq!(c.skin_c(), Some(36.5));
    }
}
