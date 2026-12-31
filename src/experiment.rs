// Schema 2 keeps the legacy ablation archives and their scoring rules independent.
use super::*;
use std::{io::Write, sync::Mutex, time::Instant};

#[derive(Serialize, Deserialize, Debug)]
pub struct Trial {
    #[serde(flatten)]
    pub row: Row,
    pub exec_mode: String,
    pub hardware: serde_json::Value,
    pub diagnostic: bool,
    pub probe_sample: Sample,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workload_probes: Vec<Sample>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x64_exe_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    pub fixture_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Baseline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forensics: Option<pmu::Forensics>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Baseline {
    pub ticks: u64,
    pub iterations: u32,
    pub min_delta_s: f64,
}

impl Trial {
    pub fn write(&self, file: &Mutex<fs::File>) -> Result<()> {
        let mut f = file.lock().unwrap();
        serde_json::to_writer(&mut *f, self)?;
        writeln!(f)?;
        f.flush()?;
        Ok(())
    }
}

pub trait Backend {
    fn build(&self) -> &Build;
    fn hash(&self, key: &str) -> Option<String>;
    fn hardware(&self) -> serde_json::Value {
        serde_json::Value::Null
    }
    fn mode(&self, _: &str) -> String {
        self.build().mode.clone()
    }
    fn cooldown(&self, _: &Run) -> Result<()> {
        Ok(())
    }
    fn launch(
        &self,
        r: &Run,
        e: &str,
        cache: &str,
        w: &str,
        s: &mut Sample,
        probe: bool,
    ) -> Result<()>;
}

fn prepare_reference(n: u64, repo: &Path) -> Result<()> {
    if !matches!(n, 200 | 500 | 5000) {
        output(
            Command::new("scripts/openttd-reference.sh")
                .arg(n.to_string())
                .arg(repo),
        )?;
    }
    save::reference(n)?;
    Ok(())
}

pub fn run(lab: Option<Lab>, r: Run, repo: &Path, hex_dll: Option<&Path>) -> Result<()> {
    ensure!(
        !r.label.is_empty()
            && r.label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b)),
        "invalid label"
    );
    ensure!(
        r.cooldown_temp_c.is_finite() && !r.ticks_100_only,
        "invalid controls"
    );
    r.parsed_hex_env()?;
    ensure!(
        r.engines
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            == r.engines.len(),
        "duplicate engine"
    );
    ensure!(
        hash("fixtures/openttd/busy-network.sav")? == save::BUSY,
        "fixture changed"
    );
    if let Some(n) = r.ticks {
        prepare_reference(n, repo)?;
    }
    fs::create_dir_all("results")?;
    let file = Mutex::new(
        fs::File::create_new(format!("results/{}.jsonl", r.label)).context("use a fresh label")?,
    );
    if let Some(id) = &r.device {
        ensure!(!r.suite.iter().any(|s| s == "openttd"), "use gameplay");
        return android::run(id, &r, &file, repo, hex_dll);
    }
    ensure!(
        !r.suite.iter().any(|s| s == "bottleneck"),
        "requires Android"
    );
    let host = runner::Host::new(lab.context("host")?, &r)?;
    schedule(&host, &r, r.engine_names(), &file, repo).map(|_| ())
}

pub fn workloads(r: &Run) -> Vec<&'static str> {
    let has = |name: &str| {
        r.suite
            .iter()
            .any(|s| s.trim_start_matches("openttd-") == name)
    };
    let all = has("full") || has("bottleneck");
    let mut list = Vec::new();
    if all || has("micro") {
        list.push("micro");
    }
    if all || has("micro") || has("cpu") || has("cpu-suite") {
        list.push("cpu");
    }
    if all || has("startup") {
        list.push("openttd-startup");
    }
    if r.long_baseline() || all || has("gameplay") {
        list.push("openttd-gameplay");
    }
    if has("sustained") || has("full") {
        list.push("openttd-sustained");
    }
    list
}

fn scaled(ticks: u64, minimum: f64, deltas: impl Iterator<Item = f64>) -> Result<Option<u64>> {
    if let Some(fastest) = deltas.reduce(f64::min)
        && fastest < minimum
    {
        let factor = if fastest > 0. {
            (minimum / fastest).ceil().clamp(2., 4.) as u64
        } else {
            2
        };
        let next = (ticks * factor).min(i32::MAX as u64);
        ensure!(
            next > ticks,
            "duration guard exhausted the OpenTTD tick range"
        );
        eprintln!(
            "Duration guard: shortest paired delta {fastest:.4} s < {minimum} s. Discarding calibration and restarting all contenders at {ticks} → {next} ticks."
        );
        return Ok(Some(next));
    }
    Ok(None)
}

pub fn schedule(
    b: &impl Backend,
    r: &Run,
    engines: Vec<String>,
    file: &Mutex<fs::File>,
    repo: &Path,
) -> Result<Vec<Trial>> {
    let hex_env = r.parsed_hex_env()?;
    let mut probes = BTreeMap::new();
    for e in &engines {
        let mut p = Sample::default();
        if let Err(err) = b.launch(r, e, "warm", "micro", &mut p, true) {
            p.failure = Some(format!("probe: {err:#}"));
        }
        eprintln!("{e} probe {}", p.failure.as_deref().unwrap_or("PASS"));
        probes.insert(e.clone(), p);
    }
    let mut long = r.ticks.unwrap_or(if b.build().mode == "diagnostic-qemu" {
        500
    } else {
        5000
    });
    let mut seed = r.seed;
    let mut failures = 0;
    let mut last = Vec::new();
    for w in workloads(r) {
        'endpoint: loop {
            // Exercise the actual ARM64 executable and each requested endpoint
            // with load tracing outside the timer. Keep the chosen launch mode.
            let mut extra = Vec::new();
            if let Some(p) = probes.get("native")
                && p.failure.is_none()
                && w != "micro"
            {
                let endpoints = match w {
                    "cpu" => vec![None],
                    "openttd-startup" => vec![Some(10)],
                    "openttd-gameplay" => vec![Some(20), Some(long)],
                    _ => vec![Some(long)],
                };
                for ticks in endpoints {
                    let mut sample = Sample {
                        ticks,
                        ..Default::default()
                    };
                    if let Err(err) = b.launch(r, "native", "warm", w, &mut sample, true) {
                        sample.failure = Some(format!("native probe: {err:#}"));
                    }
                    eprintln!(
                        "native {w} {ticks:?} probe {}",
                        sample.failure.as_deref().unwrap_or("PASS")
                    );
                    extra.push(sample);
                }
            }
            let n = if w == "micro" {
                r.micro_iterations.unwrap_or(r.iterations)
            } else {
                r.iterations
            };
            for iteration in 1..=n {
                let mut round = Vec::new();
                let mut order = engines.clone();
                runner::shuffle(&mut order, &mut seed);
                for (position, e) in order.iter().enumerate() {
                    for &cache in if r.cold_and_warm && w != "openttd-sustained" {
                        &["cold", "warm"][..]
                    } else {
                        &["warm"][..]
                    } {
                        let p = &probes[e];
                        let native = e == "native";
                        let workload_probes = if native || r.long_baseline() {
                            extra.clone()
                        } else {
                            vec![]
                        };
                        let failure = p
                            .failure
                            .clone()
                            .or_else(|| workload_probes.iter().find_map(|s| s.failure.clone()));
                        let mut row = Row {
                            schema: 2,
                            ticks_100_only: false,
                            label: r.label.clone(),
                            unix_s: runner::now(),
                            build: b.build().clone(),
                            engine: e.clone(),
                            hex_env: if matches!(e.as_str(), "hex" | "hex-v2") {
                                hex_env.clone()
                            } else {
                                BTreeMap::new()
                            },
                            dll_sha256: b.hash(e),
                            workload: w.into(),
                            exe_sha256: b.hash(workload_file(e, w)).unwrap_or_default(),
                            iteration,
                            position,
                            seed: r.seed,
                            cache: cache.into(),
                            probe: failure.is_none().then(|| probe_name(e).into()),
                            samples: vec![],
                            startup_s: None,
                            ticks_per_s: None,
                            failure,
                        };
                        if row.failure.is_none()
                            && let Err(err) = b.cooldown(r)
                        {
                            row.failure = Some(format!("{err:#}"));
                        }
                        let start = Instant::now();
                        let sustained = w == "openttd-sustained";
                        while row.failure.is_none() {
                            let ticks = match w {
                                "openttd-startup" => Some(10),
                                "openttd-gameplay" if row.samples.is_empty() => Some(20),
                                "openttd-gameplay" | "openttd-sustained" => Some(long),
                                _ => None,
                            };
                            let mut s = Sample {
                                ticks,
                                ..Default::default()
                            };
                            if let Err(err) = b.launch(r, e, cache, w, &mut s, false) {
                                s.failure = Some(format!("{err:#}"));
                                row.failure = s.failure.clone();
                            }
                            eprintln!(
                                "{w} {iteration}/{n} {cache} {e} {ticks:?} {:.4}s {}",
                                s.wall_s,
                                s.failure.as_deref().unwrap_or("PASS")
                            );
                            if sustained {
                                s.elapsed_s = Some(start.elapsed().as_secs_f64());
                            }
                            row.samples.push(s);
                            if ticks != Some(20)
                                && (!sustained
                                    || start.elapsed().as_secs()
                                        >= u64::from(r.sustained_mins) * 60)
                            {
                                break;
                            }
                        }
                        if row.failure.is_some() {
                            failures += 1;
                        } else if w == "openttd-startup" {
                            row.startup_s = Some(row.samples[0].wall_s);
                        } else if w == "openttd-gameplay" {
                            row.ticks_per_s = paired(&row.samples);
                            eprintln!("paired ticks/s {:?}", row.ticks_per_s);
                        }
                        let trial = Trial {
                            row,
                            exec_mode: b.mode(e),
                            hardware: b.hardware(),
                            diagnostic: e.contains("diag")
                                || e.ends_with("-hot")
                                || e.ends_with("-profile"),
                            probe_sample: p.clone(),
                            workload_probes,
                            runtime: native.then(|| NATIVE.into()),
                            x64_exe_sha256: if native {
                                b.hash(workload_file("hex", w))
                            } else {
                                None
                            },
                            fixture_sha256: save::BUSY.into(),
                            baseline: r.long_baseline().then_some(Baseline {
                                ticks: long,
                                iterations: n,
                                min_delta_s: r.min_delta_s,
                            }),
                            forensics: None,
                        };
                        if r.long_baseline() {
                            round.push(trial);
                        } else {
                            trial.write(file)?;
                        }
                    }
                }
                if r.long_baseline()
                    && iteration == 1
                    && failures == 0
                    && let Some(next) = scaled(
                        long,
                        r.min_delta_s,
                        round
                            .iter()
                            .map(|t| t.row.samples[1].wall_s - t.row.samples[0].wall_s),
                    )?
                {
                    long = next;
                    prepare_reference(long, repo)?;
                    continue 'endpoint;
                }
                for trial in &round {
                    trial.write(file)?;
                }
                last = round;
            }
            break;
        }
    }
    ensure!(failures == 0, "{failures} failed trials retained");
    Ok(last)
}
pub fn paired(samples: &[Sample]) -> Option<f64> {
    let [a, b] = samples else { return None };
    let delta = b.wall_s - a.wall_s;
    let ticks = b.ticks?.checked_sub(a.ticks?)?;
    (delta > 0. && ticks > 0).then_some(ticks as f64 / delta)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calibration_is_replaced_for_the_entire_roster() {
        struct Mock(Build);
        impl Backend for Mock {
            fn build(&self) -> &Build {
                &self.0
            }
            fn hash(&self, _: &str) -> Option<String> {
                None
            }
            fn launch(
                &self,
                _: &Run,
                e: &str,
                _: &str,
                _: &str,
                s: &mut Sample,
                _: bool,
            ) -> Result<()> {
                s.wall_s = match s.ticks {
                    Some(100) if e == "fex" => 2.,
                    Some(n) if n > 20 => 4.,
                    _ => 1.,
                };
                Ok(())
            }
        }
        let row: Trial = serde_json::from_str(
            include_str!("../results/lab-network.jsonl")
                .lines()
                .next()
                .unwrap(),
        )
        .unwrap();
        let Action::Run(r) =
            Cli::parse_from(["tw", "run", "--suite", "long-baseline", "--ticks", "100"]).command
        else {
            panic!()
        };
        let path = format!(".cache/guard-{}.jsonl", std::process::id());
        fs::create_dir_all(".cache").unwrap();
        let file = Mutex::new(fs::File::create_new(&path).unwrap());
        let engines = [
            "native",
            "hex-stage3a",
            "hex-v2",
            "fex",
            "fex-tso0",
            "box64ec",
        ]
        .map(String::from);
        let last = schedule(
            &Mock(row.row.build),
            &r,
            engines.to_vec(),
            &file,
            Path::new("."),
        )
        .unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(last.len(), 6);
        let trials: Vec<Trial> = raw
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(trials.len(), 30);
        for (i, round) in trials.chunks(6).enumerate() {
            for e in &engines {
                let t = round.iter().find(|t| &t.row.engine == e).unwrap();
                assert_eq!(t.row.iteration, i as u32 + 1);
                assert_eq!(
                    t.row.samples.iter().map(|s| s.ticks).collect::<Vec<_>>(),
                    [Some(20), Some(200)]
                );
                assert!(!t.diagnostic && t.forensics.is_none());
            }
        }
    }
    #[test]
    fn guard_restarts_on_any_short_pair() {
        for (d, expected) in [
            (1.5, None),
            (1.499, Some(100000)),
            (0.6, Some(150000)),
            (-0.1, Some(100000)),
        ] {
            assert_eq!(
                scaled(50000, 1.5, [3., d, 8.].into_iter()).unwrap(),
                expected
            );
        }
        assert!(scaled(i32::MAX as u64, 1.5, [1.].into_iter()).is_err());
    }
    #[test]
    fn suite_defaults_keep_explicit_values() {
        for (suite, extra, n, ticks) in [
            ("forensics", vec![], 5, Some(50000)),
            ("long-baseline", vec![], 5, Some(50000)),
            ("gameplay", vec![], 3, None),
            (
                "forensics",
                vec!["--iterations", "3", "--ticks", "12345"],
                3,
                Some(12345),
            ),
        ] {
            let Action::Run(r) =
                Cli::parse_from(["tw", "run", "--suite", suite].into_iter().chain(extra)).command
            else {
                panic!()
            };
            assert_eq!((r.iterations, r.ticks), (n, ticks));
            assert_eq!(workloads(&r), ["openttd-gameplay"]);
        }
    }
}
