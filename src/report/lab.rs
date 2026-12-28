use super::*;
use crate::{
    experiment::{Trial, paired},
    telemetry::{Reading, energy},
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
<p>Each panel uses one device, execution mode and run. FEX sets the 100% reference. Rates use verified launches only. A non-positive paired time difference leaves gameplay unresolved.</p>"#;

fn valid_trial(t: &Trial) -> bool {
    let r = &t.row;
    let base = r.engine.split('-').next().unwrap();
    if !ENGINES.contains(&base)
        || r.failure.is_some()
        || t.probe_sample.failure.is_some()
        || r.probe.as_deref() != Some(dll(base))
        || t.probe_sample.checksum.as_deref() != Some(CHECKSUM)
        || t.probe_sample.exit_code != Some(0)
        || t.fixture_sha256 != save::BUSY
        || !r
            .dll_sha256
            .as_ref()
            .is_some_and(|h| recognised_engine(base, h))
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
            r.exe_sha256 == OTTD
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
                    .all(|(s, n)| save::check_busy(s, n).is_ok())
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
        let colour = if name == "fex" {
            "#82b6ff"
        } else if name == "box64ec" {
            "#ffc072"
        } else {
            "#6edcc1"
        };
        let y = 25 + 32 * i;
        let label = v
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| missing.into());
        write!(out,r#"<text x="0" y="{y}">{}</text><rect x="167" y="{}" height="12" width="{:.1}" rx="3" fill="{colour}"/><text text-anchor="end" x="478" y="{y}">{label}</text>"#,esc(name),y-11,v.unwrap_or_default()/max*218.).unwrap();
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
    let mut battery = vec![];
    let mut clocks = vec![];
    for s in &t.row.samples {
        elapsed = s.elapsed_s.unwrap_or(elapsed + s.wall_s);
        finishes.push((elapsed, s.ticks.unwrap()));
        if let Some(last) = s.telemetry.last() {
            for r in &s.telemetry {
                let x = (elapsed - last.uptime_s + r.uptime_s).max(0.);
                if let Some(n) = r.soc() {
                    soc.push((x, n));
                }
                if let Some(n) = r.battery_c {
                    battery.push((x, n));
                }
                if let Some(n) = r.big() {
                    clocks.push((x, n));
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
    out.push_str("<div class='grid'>");
    for (label, points) in [
        ("Rolling 60 s · ticks/s", rates),
        ("SoC / CPU · °C", soc),
        ("Battery · °C", battery),
        ("Big core · MHz", clocks),
    ] {
        out.push_str(&trend_line(label, &points, elapsed));
    }
    out.push_str("</div>");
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
    let metric = |ts: &[&Trial]| {
        if !ts.iter().all(|t| valid_trial(t)) {
            return None;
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
    };
    let reference = engines.get("fex").and_then(|ts| metric(ts));
    let (mut speed, mut pss, mut rss, mut power) = (vec![], vec![], vec![], vec![]);
    let mut table = format!(
        "<div class='scroll'><table><thead><tr><th>Engine</th><th>Verified</th><th>Median {unit}</th><th>Peak private dirty MiB</th><th>mWh / launch</th></tr></thead><tbody>"
    );
    for (e, ts) in engines {
        let ok = ts.iter().filter(|t| valid_trial(t)).count();
        let v = metric(&ts);
        let diagnostic = ts[0].diagnostic
            || e.contains("diag")
            || e.ends_with("-profile")
            || e.ends_with("-hot");
        if !diagnostic {
            speed.push((
                e.into(),
                v.zip(reference)
                    .map(|(x, f)| if rate { 100. * x / f } else { 100. * f / x }),
            ));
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
            "<tr><td>{}{suffix}</td><td>{ok}/{}</td><td>{}</td><td>{}</td><td>{battery}</td></tr>",
            esc(e),
            ts.len(),
            display(v),
            display(peak(|m| m.private_dirty_kib))
        )
        .unwrap();
    }
    out.push_str("<div class='grid'>");
    out.push_str(&bars(
        "Relative throughput · FEX = 100%",
        &speed,
        "unscored",
    ));
    if rows[0].hardware.is_object() {
        out.push_str(&bars("Process tree · peak PSS MiB", &pss, "N/A"));
        out.push_str(&bars("Process tree · peak RSS MiB", &rss, "N/A"));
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
            &r.build.wine_sha256,
            &r.build.config_sha256,
        );
        panels.entry(key).or_insert_with(Vec::new).push(t);
    }
    let mut out = HEAD.to_string();
    for ((mode, host, run, exec, _, _, _), ts) in panels {
        let h = &ts[0].hardware;
        write!(
            out,
            "<section><b>{} · {}</b><h2>{} · {}</h2>",
            esc(mode),
            esc(exec),
            esc(host),
            esc(run)
        )
        .unwrap();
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
        let mut groups = BTreeMap::new();
        for t in ts {
            groups
                .entry((
                    &t.row.workload,
                    &t.row.cache,
                    &t.row.exe_sha256,
                    t.row.samples.last().and_then(|s| s.ticks),
                ))
                .or_insert_with(Vec::new)
                .push(t);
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
