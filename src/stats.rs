use super::*;

#[derive(Debug, Clone)]
pub struct Stats {
    pub median: f64,
    pub min: f64,
    pub max: f64,
    pub iqr: f64,
    pub mad: f64,
    pub ci: (f64, f64),
}
fn quantile(v: &[f64], p: f64) -> f64 {
    let i = (v.len() - 1) as f64 * p;
    v[i as usize] + i.fract() * (v[i.ceil() as usize] - v[i as usize])
}
pub fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(quantile(&v, 0.5))
}
pub fn stats(mut v: Vec<f64>) -> Option<Stats> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let m = quantile(&v, 0.5);
    let mut seed = 0x7f4a7c15u64;
    let mut boot = Vec::with_capacity(2000);
    let mut sample = vec![0.; v.len()];
    for _ in 0..2000 {
        for value in &mut sample {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *value = v[seed as usize % v.len()];
        }
        sample.sort_by(f64::total_cmp);
        boot.push(quantile(&sample, 0.5));
    }
    boot.sort_by(f64::total_cmp);
    Some(Stats {
        median: m,
        min: v[0],
        max: v[v.len() - 1],
        iqr: quantile(&v, 0.75) - quantile(&v, 0.25),
        mad: median(v.iter().map(|x| (x - m).abs()).collect()).unwrap(),
        ci: (quantile(&boot, 0.025), quantile(&boot, 0.975)),
    })
}
#[derive(Debug, Clone, Ord, PartialOrd, Eq, PartialEq)]
pub struct Key {
    pub workload: String,
    pub cache: String,
    pub engine: String,
}
impl From<&Row> for Key {
    fn from(r: &Row) -> Self {
        Self {
            workload: r.workload.clone(),
            cache: r.cache.clone(),
            engine: r.engine.clone(),
        }
    }
}
#[derive(Debug)]
pub struct Group {
    pub total: usize,
    pub good: usize,
    pub wall: Option<Stats>,
    pub rss: Option<f64>,
    pub cpu: Option<f64>,
    pub short: Option<f64>,
    pub startup: Option<f64>,
    pub rate: Option<f64>,
    pub resolved: usize,
}
pub fn valid(r: &Row) -> bool {
    if r.failure.is_some()
        || !ENGINES.contains(&r.engine.as_str())
        || !valid_engine(r)
        || r.samples.iter().any(|s| {
            s.failure.is_some()
                || s.exit_code != Some(0)
                || (s.ticks == Some(100)
                    && s.hex_counters.get("engine") == Some(&2)
                    && s.hex_counters.get("save_matches_stage2") != Some(&1))
                || s.wall_s <= 0.
                || s.user_s + s.sys_s <= 0.
                || s.peak_rss_kib <= 0
        })
    {
        return false;
    }
    match (r.workload.as_str(), r.samples.as_slice()) {
        ("micro", [s]) if !r.ticks_100_only => {
            s.checksum.as_deref() == Some(CHECKSUM) && s.ticks.is_none()
        }
        ("openttd", [s]) if r.ticks_100_only => {
            r.exe_sha256 == openttd_hash(&r.engine)
                && s.ticks == Some(100)
                && s.save_sha256.as_ref().is_some_and(|h| h.len() == 64)
                && s.save
                    .as_ref()
                    .is_some_and(|v| save::validate(v, 100).is_ok())
        }
        ("openttd", [a, b]) if !r.ticks_100_only => {
            r.exe_sha256 == openttd_hash(&r.engine)
                && [(a, 10), (b, 100)].into_iter().all(|(s, t)| {
                    s.ticks == Some(t)
                        && s.save_sha256.as_ref().is_some_and(|h| h.len() == 64)
                        && s.save
                            .as_ref()
                            .is_some_and(|v| save::validate(v, t).is_ok())
                })
        }
        _ => false,
    }
}
impl Group {
    pub fn passed(&self) -> bool {
        self.good == self.total
    }
    pub fn score_time(&self) -> Option<f64> {
        self.wall
            .as_ref()
            .filter(|_| self.passed())
            .map(|s| s.median)
    }
    fn from_rows(rows: &[&Row]) -> Self {
        let total = rows.len();
        let rows: Vec<_> = rows.iter().copied().filter(|r| valid(r)).collect();
        let last: Vec<_> = rows.iter().filter_map(|r| r.samples.last()).collect();
        let pairs: Vec<_> = rows.iter().filter(|r| r.samples.len() == 2).collect();
        // Include negative deltas in the paired median to avoid selection bias.
        let deltas: Vec<_> = pairs
            .iter()
            .map(|r| r.samples[1].wall_s - r.samples[0].wall_s)
            .collect();
        let resolved = deltas.iter().filter(|&&d| d > 0.).count();
        let slope = median(deltas).map(|d| d / 90.).filter(|&v| v > 0.);
        let startup = slope
            .and_then(|_| {
                median(
                    pairs
                        .iter()
                        .map(|r| (100. * r.samples[0].wall_s - 10. * r.samples[1].wall_s) / 90.)
                        .collect(),
                )
            })
            .filter(|&v| v >= 0.);
        Self {
            total,
            good: rows.len(),
            resolved,
            wall: stats(last.iter().map(|s| s.wall_s).collect()),
            rss: median(last.iter().map(|s| s.peak_rss_kib as f64 / 1024.).collect()),
            cpu: median(last.iter().map(|s| s.user_s + s.sys_s).collect()),
            short: median(pairs.iter().map(|r| r.samples[0].wall_s).collect()),
            startup,
            rate: slope.filter(|_| startup.is_some()).map(|v| 1. / v),
        }
    }
}
pub struct Dataset {
    pub rows: Vec<Row>,
    pub groups: BTreeMap<Key, Group>,
}
impl Dataset {
    pub fn read(input: &str) -> Result<Self> {
        let path = if Path::new(input).is_file() {
            PathBuf::from(input)
        } else {
            PathBuf::from(format!("results/{input}.jsonl"))
        };
        Self::parse(&fs::read_to_string(&path).with_context(|| path.display().to_string())?)
    }
    pub fn parse(data: &str) -> Result<Self> {
        let rows: Vec<Row> = data
            .lines()
            .enumerate()
            .map(|(i, l)| serde_json::from_str(l).with_context(|| format!("JSONL line {}", i + 1)))
            .collect::<Result<_>>()?;
        let first = rows.first().context("empty dataset")?;
        let mut raw = BTreeMap::<Key, Vec<&Row>>::new();
        let mut workloads = BTreeMap::new();
        let mut engines = BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        for r in &rows {
            ensure!(
                r.schema == 1
                    && r.label == first.label
                    && r.build == first.build
                    && r.seed == first.seed,
                "inconsistent run or unsupported schema"
            );
            ensure!(
                matches!(r.build.mode.as_str(), "diagnostic-qemu" | "native-arm64")
                    && (r.build.mode == "diagnostic-qemu") == r.build.qemu_sha256.is_some()
                    && ENGINES.contains(&r.engine.as_str())
                    && matches!(r.workload.as_str(), "micro" | "openttd")
                    && matches!(r.cache.as_str(), "cold" | "warm"),
                "unknown group"
            );
            ensure!(
                workloads
                    .entry((&r.workload, r.engine == "native"))
                    .or_insert(&r.exe_sha256)
                    == &&r.exe_sha256
                    && engines.entry(&r.engine).or_insert(&r.dll_sha256) == &&r.dll_sha256,
                "binary changed within run"
            );
            ensure!(
                seen.insert((Key::from(r), r.iteration)),
                "duplicate iteration"
            );
            raw.entry(Key::from(r)).or_default().push(r);
        }
        let groups = raw
            .into_iter()
            .map(|(k, v)| (k, Group::from_rows(&v)))
            .collect();
        Ok(Self { rows, groups })
    }
    pub fn first(&self) -> &Row {
        &self.rows[0]
    }
    pub fn score(&self, k: &Key) -> Option<f64> {
        self.relative(k, "fex")
    }
    pub fn relative(&self, k: &Key, reference: &str) -> Option<f64> {
        let reference = Key {
            engine: reference.into(),
            ..k.clone()
        };
        Some(100. * self.groups.get(&reference)?.score_time()? / self.groups.get(k)?.score_time()?)
    }
    pub fn compatible(&self, other: &Self) -> Result<()> {
        let mut a = self.first().build.clone();
        let mut b = other.first().build.clone();
        a.hex_git.clear();
        b.hex_git.clear();
        ensure!(
            a == b,
            "host, Wine, QEMU, compiler or configuration differs"
        );
        for x in &self.rows {
            if let Some(y) = other.rows.iter().find(|y| {
                x.workload == y.workload && (x.engine == "native") == (y.engine == "native")
            }) {
                ensure!(x.exe_sha256 == y.exe_sha256, "different workload binaries");
            }
            if x.engine != "hex"
                && let Some(y) = other.rows.iter().find(|y| x.engine == y.engine)
                && x.dll_sha256.is_some()
                && y.dll_sha256.is_some()
            {
                ensure!(x.dll_sha256 == y.dll_sha256, "reference engine changed");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn median_percentiles_and_bootstrap() {
        assert_eq!(median(vec![]), None);
        assert_eq!(median(vec![5., 2., 9.]), Some(5.));
        let x = stats(vec![4., 1., 3., 2.]).unwrap();
        assert_eq!(
            (x.min, x.median, x.max, x.iqr, x.mad),
            (1., 2.5, 4., 1.5, 1.)
        );
        assert_eq!(x.ci, (1., 4.));
        assert_eq!(stats(vec![9.]).unwrap().ci, (9., 9.));
    }
}
