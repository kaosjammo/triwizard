use super::*;
mod forensics;
use crate::{
    experiment::{Trial, paired},
    telemetry::{Reading, cluster_ghz_s, energy, total_active_ghz_s},
};

const HEAD: &str = r#"<!doctype html><html lang="en-AU"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>TRIWIZARD · Device lab</title>
<style>
body{background:#0c1520;color:#e4edf6;font:16px/1.5 system-ui;margin:auto;max-width:1250px;padding:3vw}
h1,h2,h3{line-height:1.2}h1{font-size:clamp(2rem,5vw,4rem);letter-spacing:-.055em;margin:12px 0}
h2{font-size:1.6rem;margin:8px 0}h3{margin-top:2rem}small,p{color:#b3c4d6}
section{margin-top:42px;border-top:2px solid #547891;padding-top:16px}article{background:#152332;padding:14px;border-radius:10px;min-width:0}
.grid{display:grid;gap:12px;grid-template-columns:repeat(auto-fit,minmax(min(100%,400px),1fr))}
b{color:#7ae5cb}strong{color:#ffbc77}svg{display:block;width:100%}text{font:13px system-ui;fill:#e4edf6}
table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}td,th{text-align:left;padding:8px;border-bottom:1px solid #30455a}
.scroll{overflow:auto}pre{white-space:pre-wrap;overflow-wrap:anywhere}summary{cursor:pointer}
</style></head><body><main><b>TRIWIZARD / ANDROID LAB</b><h1>Translation on ARM64</h1>
<p>Each panel uses one device, execution mode and run. Native ARM64 and FEX each provide a 100% reference. Higher is faster and scores can exceed 100%. Rates use verified launches only. A non-positive paired time difference leaves gameplay unresolved.</p>
<details open><summary>Methodology and build differences</summary>
<p>Hangover Wine 12.0-rc3 runs both Windows ABIs. Native ARM64 (native-arm64-wine) runs Windows ARM64 code directly in Wine. Untimed +loaddll probes must show the selected executable and zero x86-64 translator DLLs. Under QEMU the host still emulates ARM64. HEX (v2 by default), FEX and Box64EC run Windows x86-64 code.</p>
<p>Both CPU builds use the same C source and LLVM-MinGW -O2, targeting aarch64-w64-mingw32-clang (NEON) and x86_64-w64-mingw32-clang (SSE2). OpenTTD 16.0 uses the official MSVC Windows ARM64 and x64 releases (RelWithDebInfo) with shared game data, OpenGFX and busy-network.sav. The entire exit save must match at each endpoint. Long baselines normalise only the 32-byte DATE.id. Compiler output and ABI can affect the comparison.</p>
<p>For times, divide reference seconds by contestant seconds. For rates, divide contestant ticks/s by reference ticks/s. Gameplay uses (N − 20) divided by the median paired time difference. Missing or failed references remain unscored. Native probes also exercise each selected workload and endpoint. Their times are excluded, though they can warm caches.</p></details>"#;

fn valid_native(t: &Trial) -> bool {
    let r = &t.row;
    let hash_ok = |h: &str| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit());
    let traced = |s: &Sample| {
        s.failure.is_none()
            && s.exit_code == Some(0)
            && s.load_trace_sha256.as_deref().is_some_and(hash_ok)
    };
    if t.runtime.as_deref() != Some(NATIVE)
        || !traced(&t.probe_sample)
        || !hash_ok(&r.exe_sha256)
        || !hash_ok(comparison_exe(t))
        || comparison_exe(t) == r.exe_sha256
    {
        return false;
    }
    let extra = &t.workload_probes;
    match r.workload.as_str() {
        "micro" => extra.is_empty(),
        "cpu" => {
            matches!(extra.as_slice(), [s] if traced(s) && s.checksum.as_deref() == Some(CPU_SUM) && s.ticks.is_none())
        }
        _ => {
            comparison_exe(t) == OTTD
                && extra.len()
                    == if r.workload == "openttd-gameplay" {
                        2
                    } else {
                        1
                    }
                && extra.iter().zip(&r.samples).all(|(s, timed)| {
                    traced(s)
                        && s.ticks == timed.ticks
                        && s.ticks.is_some_and(|n| verified_save(t, s, n))
                })
        }
    }
}

// Native rows carry the digest of their paired x64 build. An unrelated
// executable, device, execution mode or tick endpoint cannot supply a reference.
fn comparison_exe(t: &Trial) -> &str {
    if t.row.engine == "native" {
        t.x64_exe_sha256.as_deref().unwrap_or_default()
    } else {
        &t.row.exe_sha256
    }
}
fn verified_save(t: &Trial, s: &Sample, n: u64) -> bool {
    let Some(b) = &t.baseline else {
        return save::check_busy(s, n).is_ok();
    };
    let Some(native) = t.workload_probes.get(usize::from(n != 20)) else {
        return false;
    };
    (n == 20 || n == b.ticks)
        && s.ticks == Some(n)
        && native.ticks == Some(n)
        && native
            .load_trace_sha256
            .as_ref()
            .is_some_and(|v| v.len() == 64 && v.bytes().all(|c| c.is_ascii_hexdigit()))
        && native.exit_code == Some(0)
        && native.failure.is_none()
        && s.exit_code == Some(0)
        && s.failure.is_none()
        && s.wall_s > 0.
        && s.save == native.save
        && s.canonical_sha256 == native.canonical_sha256
        && save::check_long(s, n).is_ok()
}
fn valid_trial(t: &Trial) -> bool {
    let r = &t.row;
    if !valid_engine(r)
        || r.failure.is_some()
        || t.probe_sample.failure.is_some()
        || t.probe_sample.checksum.as_deref() != Some(CHECKSUM)
        || t.probe_sample.exit_code != Some(0)
        || t.fixture_sha256 != save::BUSY
        || (r.engine == "native" && !valid_native(t))
        || r.samples.is_empty()
        || r.samples
            .iter()
            .any(|s| s.failure.is_some() || s.exit_code != Some(0) || s.wall_s <= 0.)
    {
        return false;
    }
    match r.workload.as_str() {
        "cpu" | "micro" => {
            r.samples.len() == 1
                && r.samples[0].ticks.is_none()
                && r.samples[0].checksum.as_deref()
                    == Some(if r.workload == "cpu" {
                        CPU_SUM
                    } else {
                        CHECKSUM
                    })
        }
        name => {
            let ticks: Vec<_> = r.samples.iter().filter_map(|s| s.ticks).collect();
            r.exe_sha256 == openttd_hash(&r.engine)
                && ticks.len() == r.samples.len()
                && match name {
                    "openttd-startup" => ticks == [10],
                    "openttd-gameplay" => ticks.len() == 2 && ticks[0] == 20 && ticks[1] > 20,
                    "openttd-sustained" => ticks.iter().all(|n| *n == ticks[0] && *n > 20),
                    _ => false,
                }
                && r.samples
                    .iter()
                    .zip(ticks)
                    .all(|(s, n)| verified_save(t, s, n))
        }
    }
}
fn value(t: &Trial) -> Option<f64> {
    let s = &t.row.samples;
    match t.row.workload.as_str() {
        "openttd-gameplay" => paired(s),
        "openttd-sustained" => Some(
            s.iter().filter_map(|s| s.ticks).sum::<u64>() as f64
                / s.iter().map(|s| s.wall_s).sum::<f64>(),
        ),
        _ => Some(s.first()?.wall_s),
    }
}
fn bars(title: &str, rows: &[(String, Option<f64>)], missing: &str) -> String {
    let max = rows
        .iter()
        .filter_map(|r| r.1)
        .fold(0., f64::max)
        .max(0.001);
    let mut out = format!(
        r#"<article><b>{title}</b><svg role="img" aria-label="{title}" viewBox="0 0 480 {}">"#,
        rows.len() * 32 + 12
    );
    for (i, (name, v)) in rows.iter().enumerate() {
        let colour = if name == "native" {
            "#ff92ad"
        } else if name == "fex" {
            "#82b6ff"
        } else if name == "box64ec" {
            "#ffc072"
        } else {
            "#6edcc1"
        };
        let y = 25 + 32 * i;
        let label = v
            .map(|v| {
                if title.starts_with('%') {
                    pct(Some(v))
                } else {
                    format!("{v:.2}")
                }
            })
            .unwrap_or_else(|| missing.into());
        write!(out,r#"<text x="0" y="{y}">{}</text><rect x="167" y="{}" height="12" width="{:.1}" rx="3" fill="{colour}"/><text text-anchor="end" x="478" y="{y}">{label}</text>"#,esc(engine_label(name)),y-11,v.unwrap_or_default()/max*218.).unwrap();
    }
    out.push_str("</svg></article>");
    out
}
fn trend_line(label: &str, points: &[(f64, f64)], duration: f64) -> String {
    let Some(max) = points.iter().map(|p| p.1).reduce(f64::max) else {
        return format!("<article>{label} · N/A</article>");
    };
    let min = points.iter().map(|p| p.1).reduce(f64::min).unwrap();
    let mut out = format!(
        r##"<article><b>{label}</b> · {min:.1} – {max:.1}<svg role="img" aria-label="{label}" viewBox="0 0 480 128"><polyline fill="none" stroke="#6edcc1" stroke-width="2" points=""##
    );
    for &(x, y) in points {
        write!(
            out,
            "{:.2},{:.2} ",
            8. + 460. * x / duration,
            94. - 80. * (y - min) / (max - min).max(0.001)
        )
        .unwrap();
    }
    write!(out,r#""/><text x="8" y="120">0 min</text><text x="470" y="120" text-anchor="end">{:.1} min</text></svg></article>"#,duration/60.).unwrap();
    out
}
// Windows count completed launches. Elapsed time includes gaps between launches.
fn windows(points: &[(f64, u64)]) -> Option<(f64, f64, f64)> {
    let end = points.last()?.0;
    if end < 600. {
        return None;
    }
    let rate = |start: f64| {
        points
            .iter()
            .filter(|(t, _)| *t > start && *t <= start + 300.)
            .map(|p| p.1)
            .sum::<u64>() as f64
            / 300.
    };
    let first = rate(0.);
    let last = rate(end - 300.);
    (first > 0.).then_some((first, last, (last / first - 1.) * 100.))
}
fn sustained(out: &mut String, t: &Trial) {
    let mut finishes = vec![];
    let mut elapsed = 0.;
    let mut soc = vec![];
    let mut cpu_big = vec![];
    let mut skin = vec![];
    let mut battery = vec![];
    let mut clocks = vec![];
    let mut max_status: Option<u8> = None;
    for s in &t.row.samples {
        elapsed = s.elapsed_s.unwrap_or(elapsed + s.wall_s);
        finishes.push((elapsed, s.ticks.unwrap()));
        if let Some(last) = s.telemetry.last() {
            for r in &s.telemetry {
                let x = (elapsed - last.uptime_s + r.uptime_s).max(0.);
                if let Some(n) = r.soc() {
                    soc.push((x, n));
                }
                if let Some(n) = r.cpu_big_c() {
                    cpu_big.push((x, n));
                }
                if let Some(n) = r.skin_c() {
                    skin.push((x, n));
                }
                if let Some(n) = r.battery_c {
                    battery.push((x, n));
                }
                if let Some(n) = r.big() {
                    clocks.push((x, n));
                }
                if let Some(st) = r.thermal_status {
                    max_status = Some(max_status.map_or(st, |prev| prev.max(st)));
                }
            }
        }
    }
    let mut running = 0u64;
    let mut left = 0;
    let mut rates = vec![];
    for &(end, n) in &finishes {
        running += n;
        while finishes[left].0 <= end - 60. {
            running -= finishes[left].1;
            left += 1;
        }
        rates.push((end, running as f64 / end.min(60.)));
    }
    write!(
        out,
        "<h3>{} · iteration {} · sustained performance</h3>",
        esc(&t.row.engine),
        t.row.iteration
    )
    .unwrap();
    if let Some((first, last, delta)) = windows(&finishes) {
        write!(
            out,
            "<p>First 5 min {first:.2} → last 5 min {last:.2} ticks/s · {delta:+.1}%</p>"
        )
        .unwrap();
    } else {
        out.push_str(
            "<p>First and last 5 min comparison needs ten minutes of completed windows.</p>",
        );
    }
    if let Some(st) = max_status {
        write!(out, "<p>Peak ThermalHAL status · {st}</p>").unwrap();
    }
    out.push_str("<div class='grid'>");
    let mut series = vec![
        ("Rolling 60 s · ticks/s", rates),
        ("SoC / CPU · °C", soc),
        ("Battery · °C", battery),
        ("Big core · MHz", clocks),
    ];
    if !cpu_big.is_empty() {
        series.push(("CPU big · °C", cpu_big));
    }
    if !skin.is_empty() {
        series.push(("Skin · °C", skin));
    }
    for (label, points) in series {
        out.push_str(&trend_line(label, &points, elapsed));
    }
    out.push_str("</div>");
}

fn metric(ts: &[&Trial]) -> Option<f64> {
    let w = ts.first()?.row.workload.as_str();
    if !ts.iter().all(|t| {
        valid_trial(t)
            && t.row.exe_sha256 == ts[0].row.exe_sha256
            && t.row.dll_sha256 == ts[0].row.dll_sha256
            && t.row.hex_env == ts[0].row.hex_env
    }) {
        return None;
    }
    if let Some(b) = &ts[0].baseline {
        let indices: BTreeSet<_> = ts.iter().map(|t| t.row.iteration).collect();
        if ts.len() != b.iterations as usize
            || indices.len() != ts.len()
            || indices.first() != Some(&1)
            || indices.last() != Some(&b.iterations)
            || ts.iter().any(|t| {
                diagnostic(t)
                    || t.baseline.as_ref().is_none_or(|other| {
                        other.ticks != b.ticks
                            || other.iterations != b.iterations
                            || other.min_delta_s != b.min_delta_s
                    })
            })
        {
            return None;
        }
    }
    if w == "openttd-gameplay" {
        let delta = stats::median(
            ts.iter()
                .map(|t| t.row.samples[1].wall_s - t.row.samples[0].wall_s)
                .collect(),
        )?;
        let n = ts[0].row.samples[1].ticks?;
        return (delta > 0.).then_some((n - 20) as f64 / delta);
    }
    stats::median(ts.iter().filter_map(|t| value(t)).collect())
}

fn engine_label(e: &str) -> &str {
    match e {
        "native" => "Native ARM64",
        "hex" | "hex-v2" => "POTTER v2 (HEX)",
        "hex-stage2" => "POTTER Stage 2 (HEX)",
        "hex-stage3a" => "POTTER Stage 3A (HEX)",
        "hex-v2-diag-nobarrier" => "POTTER v2 [diag no-barrier]",
        "hex-v2-profile" => "POTTER v2 [profile]",
        "hex-v2-hot" => "POTTER v2 [hot]",
        "fex" => "FEX",
        "fex-tso0" => "FEX (TSO=0)",
        "box64ec" => "Box64EC",
        _ => e,
    }
}
fn ratio(value: Option<f64>, reference: Option<f64>, rate: bool) -> Option<f64> {
    let (v, r) = value.zip(reference)?;
    if v <= 0. || r <= 0. {
        return None;
    }
    Some(if rate { 100. * v / r } else { 100. * r / v })
}
fn diagnostic(t: &Trial) -> bool {
    let e = &t.row.engine;
    t.diagnostic || e.contains("diag") || e.ends_with("-profile") || e.ends_with("-hot")
}
fn group(out: &mut String, w: &str, cache: &str, rows: &[&Trial]) {
    let mut engines: BTreeMap<&str, Vec<&Trial>> = BTreeMap::new();
    for t in rows {
        engines.entry(&t.row.engine).or_default().push(t);
    }
    let (label, unit, rate) = match w {
        "openttd-startup" => ("Startup · load and 10 ticks", "s", false),
        "openttd-gameplay" => ("Steady-state gameplay", "ticks/s", true),
        "openttd-sustained" => ("Repeated simulation including startup", "ticks/s", true),
        "cpu" => ("Integer, memory and compression", "s", false),
        _ => ("Microbenchmark", "s", false),
    };
    write!(out, "<h3>{label} · {} prefix</h3>", esc(cache)).unwrap();
    let reference = |e: &str| {
        let ts = engines.get(e)?;
        if ts.iter().any(|t| diagnostic(t)) {
            return None;
        }
        metric(ts)
    };
    let native = reference("native");
    let fex = reference("fex");
    let mut native_speed = vec![];
    let (mut speed, mut pss, mut rss, mut power, mut ghz_bars) =
        (vec![], vec![], vec![], vec![], vec![]);
    let mut table = format!(
        "<div class='scroll'><table><thead><tr><th>Engine</th><th>Verified</th><th>Median {unit}</th><th>% of Native ARM64</th><th>% of FEX</th><th>Peak private dirty MiB</th><th>Peak BIG / Skin °C</th><th>Active GHz·s</th><th>mWh / launch</th></tr></thead><tbody>"
    );
    for (e, ts) in engines {
        let ok = ts.iter().filter(|t| valid_trial(t)).count();
        let v = metric(&ts);
        let diagnostic = ts.iter().any(|t| diagnostic(t));
        let ranked = v.filter(|_| !diagnostic);
        let n = ratio(ranked, native, rate);
        let f = ratio(ranked, fex, rate);
        if !diagnostic {
            native_speed.push((e.into(), n));
            speed.push((e.into(), f));
        }
        let samples: Vec<_> = ts
            .iter()
            .filter(|t| valid_trial(t))
            .flat_map(|t| &t.row.samples)
            .collect();
        let readings: Vec<&Reading> = samples.iter().flat_map(|s| &s.telemetry).collect();
        let peak = |f: fn(&telemetry::Memory) -> u64| {
            readings
                .iter()
                .filter_map(|r| r.memory.as_ref().map(f))
                .max()
                .map(|v| v as f64 / 1024.)
        };
        pss.push((e.into(), peak(|m| m.pss_kib)));
        rss.push((e.into(), peak(|m| m.rss_kib)));
        let peak_big = readings
            .iter()
            .filter_map(|r| r.cpu_big_c().or_else(|| r.soc()))
            .reduce(f64::max);
        let peak_skin = readings
            .iter()
            .filter_map(|r| r.skin_c())
            .reduce(f64::max);
        let therm_cell = match (peak_big, peak_skin) {
            (Some(b), Some(s)) => format!("{b:.1} / {s:.1}"),
            (Some(b), None) => format!("{b:.1} / —"),
            (None, Some(s)) => format!("— / {s:.1}"),
            (None, None) => "—".into(),
        };
        let ghz_s = stats::median(
            samples
                .iter()
                .filter_map(|s| {
                    let first = s.telemetry.first()?;
                    let last = s.telemetry.last()?;
                    total_active_ghz_s(first, last)
                })
                .collect(),
        );
        ghz_bars.push((e.into(), ghz_s));
        let energy = samples
            .iter()
            .map(|s| energy(&s.telemetry))
            .collect::<Option<Vec<_>>>()
            .and_then(stats::median);
        let battery = if readings.iter().any(|s| s.usb == Some(true)) {
            "N/A (USB charging)".into()
        } else if readings.iter().any(|s| s.powered == Some(true)) {
            "N/A (plugged in)".into()
        } else {
            display(energy)
        };
        power.push((e.into(), energy));
        let suffix = if diagnostic {
            " <strong>diagnostic only</strong>"
        } else if e == "fex-tso0" {
            " · relaxed TSO"
        } else {
            ""
        };
        write!(
            table,
            "<tr><td>{}{suffix}</td><td>{ok}/{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{therm_cell}</td><td>{}</td><td>{battery}</td></tr>",
            esc(engine_label(e)),
            ts.len(),
            display(v),
            pct(n),
            pct(f),
            display(peak(|m| m.private_dirty_kib)),
            display(ghz_s)
        )
        .unwrap();
    }
    out.push_str("<div class='grid'>");
    out.push_str(&bars("% of Native ARM64", &native_speed, "unscored"));
    out.push_str(&bars("% of FEX", &speed, "unscored"));
    if rows[0].hardware.is_object() {
        out.push_str(&bars("Process tree · peak PSS MiB", &pss, "N/A"));
        out.push_str(&bars("Process tree · peak RSS MiB", &rss, "N/A"));
        if ghz_bars.iter().any(|(_, v)| v.is_some()) {
            out.push_str(&bars("Compute energy proxy · active GHz·s", &ghz_bars, "N/A"));
        }
        out.push_str(&bars("Battery estimate · mWh / launch", &power, "N/A"));
    }
    write!(out, "</div>{table}</tbody></table></div>").unwrap();
    for t in rows {
        if let Some(f) = &t.row.failure {
            write!(
                out,
                "<details><summary><strong>FAIL · {}</strong></summary><pre>{}</pre></details>",
                esc(&t.row.engine),
                esc(f)
            )
            .unwrap();
        }
        if w == "openttd-sustained" && valid_trial(t) {
            sustained(out, t);
        }
    }
}
// An interrupted device run can have a complete set of scheduled rows with
// no timed sample at all. Show unique probe receipts without ranking them.
fn probe_evidence(out: &mut String, rows: &[&Trial]) {
    let mut probes = BTreeMap::new();
    for t in rows {
        probes.entry(&t.row.engine).or_insert(&t.probe_sample);
    }
    let verified = |s: &Sample| {
        s.failure.is_none()
            && s.exit_code == Some(0)
            && s.checksum.as_deref() == Some(CHECKSUM)
            && s.load_trace_sha256
                .as_ref()
                .is_some_and(|h| h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit()))
    };
    let passed = probes.values().filter(|s| verified(s)).count();
    write!(
        out,
        "<h3>Untimed microbenchmark probes · {passed}/{} verified</h3>",
        probes.len()
    )
    .unwrap();
    out.push_str("<p>Fresh Wine prefixes with DLL tracing enabled. Peaks include prefix setup and helper processes. These readings cannot establish a performance ranking.</p><div class='scroll'><table><thead><tr><th>Engine</th><th>Probe</th><th>Peak PSS MiB</th><th>Peak RSS MiB</th><th>Peak CPU/SoC °C</th><th>Peak battery °C</th></tr></thead><tbody>");
    for (engine, s) in probes {
        let status = if verified(s) { "PASS" } else { "Unverified" };
        let memory = || s.telemetry.iter().filter_map(|r| r.memory.as_ref());
        let pss = memory().map(|m| m.pss_kib).max().map(|v| v as f64 / 1024.);
        let rss = memory().map(|m| m.rss_kib).max().map(|v| v as f64 / 1024.);
        let soc = s.telemetry.iter().filter_map(Reading::soc).reduce(f64::max);
        let battery = s
            .telemetry
            .iter()
            .filter_map(|r| r.battery_c)
            .reduce(f64::max);
        write!(
            out,
            "<tr><td>{}</td><td>{status}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(engine_label(engine)),
            display(pss),
            display(rss),
            display(soc),
            display(battery)
        )
        .unwrap();
    }
    out.push_str("</tbody></table></div>");
    let errors: std::collections::BTreeSet<_> = rows
        .iter()
        .filter_map(|t| t.row.failure.as_deref())
        .collect();
    for error in errors {
        write!(out, "<pre>{}</pre>", esc(error)).unwrap();
    }
}

pub fn render(trials: &[Trial]) -> Result<String> {
    let mut panels = BTreeMap::new();
    for t in trials {
        let r = &t.row;
        ensure!(
            r.schema == 2
                && matches!(r.build.mode.as_str(), "native-arm64" | "diagnostic-qemu")
                && (r.build.mode == "diagnostic-qemu") == r.build.qemu_sha256.is_some(),
            "invalid environment"
        );
        let key = (
            &r.build.mode,
            &r.build.host,
            &r.label,
            &t.exec_mode,
            t.hardware["manifest"].as_str(),
            &r.build,
        );
        panels.entry(key).or_insert_with(Vec::new).push(t);
    }
    let mut out = HEAD.to_string();
    for ((mode, host, run, exec, _, build), ts) in panels {
        let h = &ts[0].hardware;
        write!(
            out,
            "<section><b>{}</b><h2>{} · {}</h2>",
            if mode == exec {
                esc(mode)
            } else {
                format!("{} · {}", esc(mode), esc(exec))
            },
            esc(host),
            esc(run)
        )
        .unwrap();
        write!(
            out,
            "<p>{} · {}</p>",
            esc(&build.wine),
            esc(&build.compiler)
        )
        .unwrap();
        let hex_envs: BTreeSet<String> = ts
            .iter()
            .filter(|t| !t.row.hex_env.is_empty())
            .map(|t| {
                t.row
                    .hex_env
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        if !hex_envs.is_empty() {
            write!(
                out,
                "<p><b>HEX A/B env</b> · {}</p>",
                esc(&hex_envs.into_iter().collect::<Vec<_>>().join(" | "))
            )
            .unwrap();
        }
        if mode == "diagnostic-qemu" {
            out.push_str("<strong>QEMU diagnostic only · FEX TSO off · no physical device measurements</strong>");
        }
        if h.is_object() {
            let prop = |k: &str| esc(h[k].as_str().unwrap_or_default());
            let isa = h["features"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .map(|s| if s == "atomics" { "atomics (LSE)" } else { s })
                .collect::<Vec<_>>()
                .join(" ");
            write!(out,"<p>{} {} · {} {} {} · Android {} · kernel {} · {} · {}</p><details><summary>ARM64 instruction features</summary><p>{}</p></details>",prop("manufacturer"),prop("model"),prop("soc"),prop("platform"),prop("hardware"),prop("android"),prop("kernel"),prop("transport"),esc(h["telemetry"]["status"].as_str().unwrap_or("power unknown")),esc(&isa)).unwrap();
        }
        if ts.iter().all(|t| t.row.samples.is_empty()) {
            out.push_str(
                "<strong>No timed launches recorded. All workloads remain unscored.</strong>",
            );
            probe_evidence(&mut out, &ts);
            out.push_str("</section>");
            continue;
        }
        let mut long = BTreeMap::new();
        let mut groups = BTreeMap::new();
        for t in ts {
            if let Some(baseline) = &t.baseline {
                long.entry(baseline.ticks).or_insert_with(Vec::new).push(t);
                continue;
            }
            groups
                .entry((
                    &t.row.workload,
                    &t.row.cache,
                    comparison_exe(t),
                    t.row.samples.last().and_then(|s| s.ticks),
                ))
                .or_insert_with(Vec::new)
                .push(t);
        }
        for (_, rows) in long {
            forensics::render(&mut out, &rows);
        }
        for ((w, c, _, n), rows) in groups {
            if let Some(n) = n {
                write!(out, "<p>Simulation endpoint · {n} ticks</p>").unwrap();
            }
            group(&mut out, w, c, &rows);
        }
        out.push_str("</section>");
    }
    out.push_str("</main></body></html>");
    Ok(out)
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
struct ComparisonKey<'a> {
    host: &'a str,
    mode: &'a str,
    workload: &'a str,
    cache: &'a str,
    ticks: Option<u64>,
    engine: &'a str,
}

type Groups<'a> = BTreeMap<ComparisonKey<'a>, Vec<&'a Trial>>;

fn comparison_groups(rows: &[Trial]) -> Result<Groups<'_>> {
    let mut groups = Groups::new();
    let mut hosts = BTreeMap::new();
    let mut binaries = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let first = rows.first().context("empty run")?;
    for t in rows {
        if t.forensics.is_some() {
            continue;
        }
        let r = &t.row;
        ensure!(
            r.schema == 2
                && r.label == first.row.label
                && r.seed == first.row.seed
                && matches!(r.build.mode.as_str(), "diagnostic-qemu" | "native-arm64")
                && (r.build.mode == "diagnostic-qemu") == r.build.qemu_sha256.is_some(),
            "inconsistent run or environment"
        );
        let env = (&r.build, t.hardware["manifest"].as_str());
        ensure!(
            *hosts.entry(&r.build.host).or_insert(env) == env,
            "deployment changed within run"
        );
        let key = ComparisonKey {
            host: &r.build.host,
            mode: &t.exec_mode,
            workload: &r.workload,
            cache: &r.cache,
            ticks: t.row.samples.last().and_then(|s| s.ticks),
            engine: &r.engine,
        };
        let exe = comparison_exe(t);
        ensure!(
            *binaries.entry((key.host, key.workload)).or_insert(exe) == exe,
            "workload changed within run"
        );
        ensure!(
            seen.insert((key.clone(), r.iteration)),
            "duplicate iteration"
        );
        let group = groups.entry(key).or_default();
        if let Some(other) = group.first() {
            ensure!(
                other.row.exe_sha256 == r.exe_sha256
                    && other.row.dll_sha256 == r.dll_sha256
                    && other.row.hex_env == r.hex_env,
                "binary or HEX env changed within run"
            );
        }
        group.push(t);
    }
    Ok(groups)
}

pub fn compare(before: &[Trial], after: &[Trial]) -> Result<()> {
    let a = comparison_groups(before)?;
    let b = comparison_groups(after)?;
    ensure!(
        a.keys().all(|k| b.contains_key(k)),
        "candidate missing a group or changed host, mode or endpoint"
    );
    for (k, old) in &a {
        let x = &old[0].row;
        let y = &b[k][0].row;
        let mut build = x.build.clone();
        build.hex_git.clone_from(&y.build.hex_git);
        ensure!(
            build == y.build
                && x.exe_sha256 == y.exe_sha256
                && comparison_exe(old[0]) == comparison_exe(b[k][0])
                && (k.engine.starts_with("hex") || x.dll_sha256 == y.dll_sha256),
            "different environment, workload or reference"
        );
    }
    println!(
        "{} → {} · lower seconds or higher ticks/s is faster · percentages use candidate references",
        before[0].row.label, after[0].row.label
    );
    println!(
        "Host / mode / workload / cache / endpoint / engine | Before | After | Change | % of Native ARM64 | % of FEX | Integrity"
    );
    let mut ok = true;
    for (k, rows) in &b {
        let rate = matches!(k.workload, "openttd-gameplay" | "openttd-sustained");
        let x = a.get(k).and_then(|ts| metric(ts));
        let y = metric(rows);
        let reference = |engine: &'static str| {
            let ts = b.get(&ComparisonKey {
                engine,
                ..k.clone()
            })?;
            if rows.iter().chain(ts).any(|t| diagnostic(t)) {
                return None;
            }
            ratio(y, metric(ts), rate)
        };
        let delta = x
            .zip(y)
            .map(|(x, y)| format!("{:+.2}%", (y / x - 1.) * 100.))
            .unwrap_or_else(|| "—".into());
        let passed = rows.iter().all(|t| valid_trial(t));
        ok &= passed;
        println!(
            "{} / {} / {} / {} / {} / {} | {} | {} {} | {} | {} | {} | {}",
            k.host,
            k.mode,
            k.workload,
            k.cache,
            k.ticks.map_or_else(|| "—".into(), |n| n.to_string()),
            engine_label(k.engine),
            display(x),
            display(y),
            if rate { "ticks/s" } else { "s" },
            delta,
            pct(reference("native")),
            pct(reference("fex")),
            if !passed {
                "FAIL"
            } else if y.is_none() {
                "unresolved"
            } else {
                "PASS"
            }
        );
    }
    ensure!(ok, "failed candidate groups");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_forensics_sections_exclude_instrumented_times() {
        let mut rows = parse_trials(include_str!("../../results/fold6-live1.jsonl")).unwrap();
        rows.retain(|t| {
            t.row.workload == "openttd-gameplay"
                && ["native", "hex-v2", "fex"].contains(&t.row.engine.as_str())
        });
        let mut native = rows
            .iter()
            .find(|t| t.row.engine == "native")
            .unwrap()
            .workload_probes
            .clone();
        for p in &mut native {
            p.canonical_sha256 = p.save_sha256.clone();
        }
        for t in &mut rows {
            t.baseline = Some(experiment::Baseline {
                ticks: 5000,
                iterations: 1,
                min_delta_s: 1.5,
            });
            t.workload_probes = native.clone();
            for s in &mut t.row.samples {
                s.canonical_sha256 = s.save_sha256.clone();
            }
            assert!(valid_trial(t));
        }
        let t = rows.iter().find(|t| t.row.engine == "hex-v2").unwrap();
        let mut attachment: Trial =
            serde_json::from_value(serde_json::to_value(t).unwrap()).unwrap();
        let mut profile = t.row.samples[1].clone();
        profile.wall_s *= 1.25;
        for (k, n) in [
            ("t_exec", 50),
            ("t_dispatch", 25),
            ("t_ec", 10),
            ("t_compile", 15),
        ] {
            profile.hex_counters.insert(k.into(), n);
        }
        let m=smaps::parse("TW-SNAPSHOT live\nTW-PID 5 wine\n10-20 rw-p 0 00:00 0\nPss: 1024 kB\nRss: 2048 kB\nTW-ROLLUP\nPss: 1024 kB\nRss: 2048 kB\nTW-END\n").unwrap();
        attachment.forensics = Some(pmu::Forensics {
            stats: vec![pmu::CounterPair {
                short: t.row.samples[0].clone(),
                long: t.row.samples[1].clone(),
                raw: [
                    "200 instructions\n100 cpu-cycles".into(),
                    "2600 instructions\n1100 cpu-cycles".into(),
                ],
                batch: Some("cpu-cycles,instructions".into()),
                audit: None,
            }],
            pc: Some(
                pmu::report(
                    "55 //anon f\n45 hex.dll x",
                    t.row.samples[1].clone(),
                    "cpu-cycles",
                )
                .unwrap(),
            ),
            profile: Some(profile),
            memory: vec![(t.row.samples[1].clone(), m)],
            errors: vec!["<permission denied>".into()],
            ..Default::default()
        });
        attachment.row.samples.clear();
        attachment.row.workload = "openttd-forensics".into();
        attachment.diagnostic = true;
        rows.push(attachment);
        let html = render(&rows).unwrap();
        for part in [
            "Steady-state throughput",
            "95% bootstrap CI",
            "MAD ticks/s",
            "Hardware PMU",
            "2400",
            "2.400",
            "PC samples and profiler audit",
            "25.0%",
            "-5.000",
            "VMA memory autopsy",
            "Stacked PSS MiB",
            "1.00 / 2.00",
            "&lt;permission denied&gt;",
        ] {
            assert!(html.contains(part), "{part}");
        }
        assert_eq!(comparison_groups(&rows).unwrap().len(), 3);
        for tag in [
            "svg", "table", "section", "tbody", "tr", "article", "details",
        ] {
            assert_eq!(
                html.matches(&format!("<{tag}")).count(),
                html.matches(&format!("</{tag}>")).count()
            );
        }
        assert!(html.starts_with("<!doctype html>") && html.ends_with("</html>"));
        rows[0].row.samples[1]
            .save
            .as_mut()
            .unwrap()
            .city_sha256
            .clear();
        assert!(!valid_trial(&rows[0]));
    }

    #[test]
    fn forensics_flags_multiplexed_pmu_and_separates_profile_returns() {
        let mut rows = parse_trials(include_str!("../../results/fold6-live1.jsonl")).unwrap();
        rows.retain(|t| {
            t.row.workload == "openttd-gameplay"
                && ["native", "hex-v2"].contains(&t.row.engine.as_str())
        });
        let mut native = rows
            .iter()
            .find(|t| t.row.engine == "native")
            .unwrap()
            .workload_probes
            .clone();
        for p in &mut native {
            p.canonical_sha256 = p.save_sha256.clone();
        }
        for t in &mut rows {
            t.baseline = Some(experiment::Baseline {
                ticks: 5000,
                iterations: 1,
                min_delta_s: 1.5,
            });
            t.workload_probes = native.clone();
            for s in &mut t.row.samples {
                s.canonical_sha256 = s.save_sha256.clone();
            }
            if t.row.engine == "hex-v2" {
                t.row.samples[1]
                    .hex_counters
                    .insert("dispatcher_returns".into(), 46_915);
            }
        }
        let t = rows.iter().find(|t| t.row.engine == "hex-v2").unwrap();
        let mut attachment: Trial =
            serde_json::from_value(serde_json::to_value(t).unwrap()).unwrap();
        let mut profile = t.row.samples[1].clone();
        profile.wall_s *= 1.25;
        profile
            .hex_counters
            .insert("dispatcher_returns".into(), 17_749_327);
        for (k, n) in [
            ("t_exec", 50),
            ("t_dispatch", 25),
            ("t_ec", 10),
            ("t_compile", 15),
        ] {
            profile.hex_counters.insert(k.into(), n);
        }
        attachment.forensics = Some(pmu::Forensics {
            stats: vec![
                // Zero-delta 2-counter group must NOT be chosen as baseline over positive-delta baseline.
                pmu::CounterPair {
                    short: t.row.samples[0].clone(),
                    long: t.row.samples[1].clone(),
                    raw: [
                        "500 instructions # 4.0 G/sec (100.00%)\n250 cpu-cycles # 2.0 GHz (100.00%)".into(),
                        "500 instructions # 4.0 G/sec (100.00%)\n250 cpu-cycles # 2.0 GHz (100.00%)".into(),
                    ],
                    batch: Some("cpu-cycles,instructions".into()),
                    audit: None,
                },
                // Multiplexed 4-event group listed before valid baseline to prove baseline preference overrides order.
                pmu::CounterPair {
                    short: t.row.samples[0].clone(),
                    long: t.row.samples[1].clone(),
                    raw: [
                        "150 instructions # 4.0 G/sec (75.00%)\n75 cpu-cycles # 2.0 GHz (75.00%)\n10 branch-misses (75.00%)\n5 L1-icache-load-misses (75.00%)".into(),
                        "1950 instructions # 4.0 G/sec (75.00%)\n825 cpu-cycles # 2.0 GHz (75.00%)\n46 branch-misses (75.00%)\n23 L1-icache-load-misses (75.00%)".into(),
                    ],
                    batch: Some("cpu-cycles,instructions,branch-misses,L1-icache-load-misses".into()),
                    audit: None,
                },
                // Clean 2-counter unmultiplexed baseline group.
                pmu::CounterPair {
                    short: t.row.samples[0].clone(),
                    long: t.row.samples[1].clone(),
                    raw: [
                        "200 instructions # 4.0 G/sec (100.00%)\n100 cpu-cycles # 2.0 GHz (100.00%)".into(),
                        "2600 instructions # 4.0 G/sec (100.00%)\n1100 cpu-cycles # 2.0 GHz (100.00%)".into(),
                    ],
                    batch: Some("cpu-cycles,instructions".into()),
                    audit: None,
                },
            ],
            pc: Some(
                pmu::report(
                    "100 [unknown] jit_loop\nTW-MAPS\n5 70000000-70080000 rwxp\n5 140000000-140200000 r-xp [anon:tw-pe:game<x>&.exe]\nTW-PCS\n5 0x70001010 60\n5 0x7003f008 40\nTW-JIT-MAP\n70001000 80 guest:0x140001250 main+0x1250 hot insns=18 blocks=3\n7003f000 40 guest:0x140001250 main+0x1250 cold insns=18 blocks=3\n",
                    t.row.samples[1].clone(),
                    "cpu-cycles",
                )
                .unwrap(),
            ),
            profile: Some(profile),
            ..Default::default()
        });
        attachment.row.samples.clear();
        attachment.row.workload = "openttd-forensics".into();
        attachment.diagnostic = true;
        rows.push(attachment);

        let html = render(&rows).unwrap();
        for expected in [
            "PMU multiplexing detected",
            "SCALED (75.0%)",
            "Per-group PMU multiplexing &amp; coverage audit",
            "<td>2400</td>", // Headline prefers unmultiplexed 2-counter baseline (2400), not multiplexed 1800!
            "Profiler attribution warning",
            "17749327",
            "46915",
            "378.3×",
            "Top sampled hot sites (simpleperf record)",
            "Top sampled guest RVAs (zero-overhead HEX_JIT_MAP attribution)",
            "game&lt;x&gt;&amp;.exe+0x1250",
            "0x140001250",
            "100.0% of JIT",
        ] {
            assert!(html.contains(expected), "missing expected fragment: {expected}");
        }
        assert!(!html.contains("game<x>&.exe"), "unescaped guest module name leaked into HTML");
        for tag in ["table", "tbody", "tr", "details"] {
            assert_eq!(
                html.matches(&format!("<{tag}")).count(),
                html.matches(&format!("</{tag}>")).count(),
                "unbalanced <{tag}>"
            );
        }
    }
    #[test]
    fn four_engine_replay_and_native_load_evidence() {
        let raw = fs::read_to_string("results/lab-native-qemu.jsonl").unwrap();
        let mut trials = parse_trials(&raw).unwrap();
        assert_eq!(trials.len(), 16);
        assert!(trials.iter().all(valid_trial));
        let groups = comparison_groups(&trials).unwrap();
        assert_eq!(groups.len(), 16);
        for w in ["micro", "cpu", "openttd-startup", "openttd-gameplay"] {
            let rows: Vec<_> = trials.iter().filter(|t| t.row.workload == w).collect();
            for e in ENGINES {
                assert!(rows.iter().any(|t| t.row.engine == e));
            }
            let native = rows.iter().find(|t| t.row.engine == "native").unwrap();
            assert!(
                rows.iter()
                    .all(|t| comparison_exe(t) == comparison_exe(native))
            );
            let probes = if w == "micro" {
                std::slice::from_ref(&native.probe_sample)
            } else {
                &native.workload_probes
            };
            for s in probes {
                let log = fs::read_to_string(format!(
                    "results/lab-native-probes/probe-{w}-{}.log",
                    s.ticks.unwrap_or(0)
                ))
                .unwrap();
                assert_eq!(s.load_trace_sha256, Some(digest(log.as_bytes())));
                assert_eq!(runner::verify(&log, "native", w).unwrap(), NATIVE);
            }
        }
        compare(&trials, &trials).unwrap();
        let html = render(&trials).unwrap();
        for col in ["% of Native ARM64", "% of FEX"] {
            assert_eq!(html.matches(&format!("<th>{col}</th>")).count(), 4);
            assert_eq!(html.matches(&format!("aria-label=\"{col}\"")).count(), 4);
        }
        let native = trials
            .iter_mut()
            .find(|t| t.row.engine == "native" && t.row.workload == "cpu")
            .unwrap();
        native.workload_probes.clear();
        assert!(!valid_trial(native));
        assert!(compare(&trials, &trials).is_err());
    }
    #[test]
    fn native_ratios_are_uncapped_in_both_directions() {
        assert_eq!(ratio(Some(2.), Some(3.), false), Some(150.));
        assert_eq!(ratio(Some(3.), Some(2.), true), Some(150.));
        assert_eq!(ratio(Some(2.), None, false), None);
        let chart = bars(
            "% of Native ARM64",
            &[("native".into(), Some(100.)), ("hex".into(), Some(150.))],
            "unscored",
        );
        assert!(chart.contains("150.0%</text>") && chart.contains("width=\"218.0\""));
    }
    #[test]
    fn sustained_windows_use_elapsed_time() {
        let mut points = vec![
            (100., 100),
            (170., 100),
            (300., 100),
            (401., 100),
            (500., 50),
        ];
        assert_eq!(windows(&points), None);
        points.push((600., 75));
        assert_eq!(windows(&points), Some((1., 0.75, -25.)));
    }
    #[test]
    fn multi_device_html_keeps_reference_local() {
        let mut samples: Vec<Trial> = include_str!("../../results/lab-network.jsonl")
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let mut phone = serde_json::from_str::<Trial>(
            include_str!("../../results/lab-network.jsonl")
                .lines()
                .next()
                .unwrap(),
        )
        .unwrap();
        phone.row.build.mode = "native-arm64".into();
        phone.row.build.qemu_sha256 = None;
        phone.row.build.host = "Fold <6>".into();
        phone.exec_mode = "android-direct".into();
        phone.hardware = serde_json::json!({"model":"SM-F956B","soc":"SM8650","features":["atomics","flagm","lrcpc","afp"],"transport":"usb"});
        phone.row.samples[0].telemetry.push(telemetry::parse(
            "USB powered: true\nPID 1\nPss: 100 kB\nRss: 110 kB\nPrivate_Dirty: 30 kB",
        ));
        samples.push(phone);
        let mut other =
            serde_json::from_value::<Trial>(serde_json::to_value(samples.last().unwrap()).unwrap())
                .unwrap();
        other.row.build.host = "Older phone".into();
        other.exec_mode = "android-proot".into();
        samples.push(other);
        let html = render(&samples).unwrap();
        assert!(html.starts_with("<!doctype html>") && html.ends_with("</html>"));
        assert_eq!(html.matches("<section>").count(), 3);
        assert_eq!(
            html.matches("<svg ").count(),
            html.matches("</svg>").count()
        );
        for token in [
            "Fold &lt;6&gt;",
            "SM8650",
            "atomics (LSE)",
            "N/A (USB charging)",
            "android-direct",
            "android-proot",
            "diagnostic-qemu",
            "Steady-state gameplay",
            "peak PSS",
            "peak RSS",
            "Peak BIG / Skin °C",
            "Active GHz·s",
        ] {
            assert!(html.contains(token), "{token}");
        }
        for panel in html
            .split("<section>")
            .filter(|s| s.contains("native-arm64"))
        {
            assert!(panel.contains("unscored") && !panel.contains("100.00</text>"));
        }
    }
    #[test]
    fn interrupted_panel_never_ranks_probes() {
        let mut t: Trial = serde_json::from_str(
            include_str!("../../results/lab-network.jsonl")
                .lines()
                .next()
                .unwrap(),
        )
        .unwrap();
        t.row.samples.clear();
        t.row.failure = Some("connection <lost>".into());
        let html = render(&[t]).unwrap();
        assert!(html.contains("No timed launches recorded"));
        assert!(html.contains("connection &lt;lost&gt;"));
        assert!(!html.contains("<svg "));
    }
    #[test]
    fn reject_modified_saves_and_unresolved_pairs() {
        let mut t: Trial = serde_json::from_str(
            include_str!("../../results/lab-network.jsonl")
                .lines()
                .nth(3)
                .unwrap(),
        )
        .unwrap();
        assert!(valid_trial(&t));
        let [a, b] = t.row.samples.as_mut_slice() else {
            panic!()
        };
        a.wall_s = 5.;
        b.wall_s = 7.;
        assert_eq!(value(&t), Some(90.));
        t.row.samples[1].wall_s = 4.;
        assert_eq!(value(&t), None);
        t.row.samples[1].save_sha256 = Some("0".repeat(64));
        assert!(!valid_trial(&t));
    }
    #[test]
    fn forensics_renders_rich_smaps_pe_sections_and_hex_env() {
        let mut base: Trial = serde_json::from_str(
            include_str!("../../results/lab-network.jsonl")
                .lines()
                .nth(3)
                .unwrap(),
        )
        .unwrap();
        base.row.build.mode = "native-arm64".into();
        base.row.build.qemu_sha256 = None;
        base.row.engine = "hex-v2".into();
        base.row
            .hex_env
            .insert("HEX_INDIRECT_PIC".into(), "0".into());
        base.row
            .hex_env
            .insert("HEX_LOOP_ALIGN".into(), "16".into());
        let long_ticks = base.row.samples[1].ticks.unwrap();
        base.baseline = Some(crate::experiment::Baseline {
            ticks: long_ticks,
            iterations: 1,
            min_delta_s: 0.1,
        });
        for s in &mut base.row.samples {
            s.canonical_sha256 = s.save_sha256.clone();
        }
        let mut probe_short = base.row.samples[0].clone();
        probe_short.load_trace_sha256 = Some("a".repeat(64));
        let mut probe_long = base.row.samples[1].clone();
        probe_long.load_trace_sha256 = Some("b".repeat(64));
        base.workload_probes = vec![probe_short, probe_long.clone()];

        let raw_smaps = "\
TW-SNAPSHOT exit-save
TW-PID 10 wine<x>
140000000-140001000 r--p 00000000 00:00 1 /data/local/tmp/triwizard/runs/hex-v2-warm/prefix/drive_c/ttd/openttd.exe
Size: 4 kB
Rss: 4 kB
Pss: 4 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 4 kB
Private_Dirty: 0 kB
Anonymous: 0 kB
140001000-140003000 r-xp 00000000 00:00 0 [anon:tw-pe:openttd.exe]
Size: 8 kB
Rss: 8 kB
Pss: 8 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 8 kB
Anonymous: 8 kB
TW-ROLLUP
Pss: 12 kB
Rss: 12 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 4 kB
Private_Dirty: 8 kB
Anonymous: 8 kB
TW-END
";
        let mut snap = smaps::parse(raw_smaps).unwrap();
        let mut cat = smaps::PeCatalog::default();
        // Minimal PE32+ with .text at VA 0x1000..0x3000
        let mut pe = vec![0u8; 0x400];
        pe[0..2].copy_from_slice(b"MZ");
        pe[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        pe[0x80..0x84].copy_from_slice(b"PE\0\0");
        pe[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        pe[0x94..0x96].copy_from_slice(&0xf0u16.to_le_bytes());
        pe[0x98..0x9a].copy_from_slice(&0x20bu16.to_le_bytes());
        pe[0x98 + 56..0x98 + 60].copy_from_slice(&0x4000u32.to_le_bytes());
        pe[0x98 + 60..0x98 + 64].copy_from_slice(&0x400u32.to_le_bytes());
        let sec = 0x98 + 0xf0;
        pe[sec..sec + 5].copy_from_slice(b".text");
        pe[sec + 8..sec + 12].copy_from_slice(&0x2000u32.to_le_bytes());
        pe[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        pe[sec + 16..sec + 20].copy_from_slice(&0x2000u32.to_le_bytes());
        pe[sec + 20..sec + 24].copy_from_slice(&0x1000u32.to_le_bytes());
        assert!(cat.insert_bytes("openttd.exe", &pe));
        snap.annotate_pe_sections(&cat);

        let mut fx = serde_json::from_value::<Trial>(serde_json::to_value(&base).unwrap()).unwrap();
        fx.row.workload = "openttd-forensics".into();
        fx.row.samples.clear();
        fx.diagnostic = true;
        fx.forensics = Some(pmu::Forensics {
            memory: vec![(probe_long, snap)],
            ..Default::default()
        });

        let html = render(&[base, fx]).unwrap();
        for token in [
            "HEX A/B env",
            "HEX_INDIRECT_PIC=0 HEX_LOOP_ALIGN=16",
            "PSS Clean/Dirty &amp; Shared/Private breakdown",
            "Per-process reconciled breakdown",
            "PE-Section PSS breakdown",
            "Top PE images by PSS",
            "Top 25 resident mappings by PSS",
            "wine&lt;x&gt;",
            "&lt;drive_c&gt;/ttd/openttd.exe",
            "openttd.exe",
            ".text",
            "header",
        ] {
            assert!(html.contains(token), "missing token {token}");
        }
        assert!(!html.contains("wine<x>"), "unescaped HTML in process name");
    }
}
