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

pub fn run(lab: Option<Lab>, r: Run, repo: &Path) -> Result<()> {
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
        if !matches!(n, 200 | 500 | 5000) {
            output(
                Command::new("scripts/openttd-reference.sh")
                    .arg(n.to_string())
                    .arg(repo),
            )?;
        }
        save::reference(n)?;
    }
    fs::create_dir_all("results")?;
    let file = Mutex::new(
        fs::File::create_new(format!("results/{}.jsonl", r.label)).context("use a fresh label")?,
    );
    if let Some(id) = &r.device {
        ensure!(!r.suite.iter().any(|s| s == "openttd"), "use gameplay");
        return android::run(id, &r, &file);
    }
    ensure!(
        !r.suite.iter().any(|s| s == "bottleneck"),
        "requires Android"
    );
    let host = runner::Host::new(lab.context("host")?, &r)?;
    schedule(&host, &r, r.engine_names(), &file)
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
    if all || has("gameplay") {
        list.push("openttd-gameplay");
    }
    if has("sustained") || has("full") {
        list.push("openttd-sustained");
    }
    list
}

pub fn schedule(
    b: &impl Backend,
    r: &Run,
    engines: Vec<String>,
    file: &Mutex<fs::File>,
) -> Result<()> {
    let mut probes = BTreeMap::new();
    for e in &engines {
        let mut p = Sample::default();
        if let Err(err) = b.launch(r, e, "warm", "micro", &mut p, true) {
            p.failure = Some(format!("probe: {err:#}"));
        }
        eprintln!("{e} probe {}", p.failure.as_deref().unwrap_or("PASS"));
        probes.insert(e.clone(), p);
    }
    let long = r.ticks.unwrap_or(if b.build().mode == "diagnostic-qemu" {
        500
    } else {
        5000
    });
    let mut seed = r.seed;
    let mut failures = 0;
    for w in workloads(r) {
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
                    let workload_probes = if native { extra.clone() } else { vec![] };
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
                                || start.elapsed().as_secs() >= u64::from(r.sustained_mins) * 60)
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
                    };
                    let mut f = file.lock().unwrap();
                    serde_json::to_writer(&mut *f, &trial)?;
                    writeln!(f)?;
                    f.flush()?;
                }
            }
        }
    }
    ensure!(failures == 0, "{failures} failed trials retained");
    Ok(())
}
pub fn paired(samples: &[Sample]) -> Option<f64> {
    let [a, b] = samples else { return None };
    let delta = b.wall_s - a.wall_s;
    let ticks = b.ticks?.checked_sub(a.ticks?)?;
    (delta > 0. && ticks > 0).then_some(ticks as f64 / delta)
}
