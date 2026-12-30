use super::*;

type Roster<'a> = BTreeMap<&'a str, Vec<&'a Trial>>;
fn name(e: &str) -> String {
    esc(match e {
        "hex-stage3a" => "POTTER Stage 3A",
        "hex-v2" => "POTTER v2",
        "fex" => "FEX TSO=1",
        "fex-tso0" => "FEX TSO=0",
        _ => engine_label(e),
    })
}
fn table(out: &mut String, columns: &[&str]) {
    out.push_str("<div class='scroll'><table><thead><tr><th>Engine</th>");
    for col in columns {
        write!(out, "<th>{}</th>", esc(col)).unwrap();
    }
    out.push_str("</tr></thead><tbody>");
}
const END: &str = "</tbody></table></div>";

pub(super) fn render(out: &mut String, rows: &[&Trial]) {
    let b = rows[0].baseline.as_ref().unwrap();
    let mut engines = Roster::new();
    let mut extra = vec![];
    for &t in rows {
        if let Some(f) = &t.forensics {
            extra.push((t, f));
        } else {
            engines.entry(&t.row.engine).or_default().push(t);
        }
    }
    extra.sort_by_key(|(t, _)| &t.row.engine);
    write!(out,"<h3>Steady-state throughput · {} ticks × {}</h3><p>20 → {} ticks on busy-network.sav. The guard checks every first-round pair. Badges below cover all retained pairs.</p>",b.ticks,b.iterations,b.ticks).unwrap();
    let reference = |e: &str| metric(engines.get(e)?);
    let mut chart = vec![];
    table(
        out,
        &[
            "Verified",
            "Median ticks/s",
            "95% bootstrap CI",
            "MAD ticks/s",
            "% of Native ARM64",
            "% of FEX",
            "Minimum Δ",
        ],
    );
    for (&e, ts) in &engines {
        let rate = metric(ts);
        chart.push((e.into(), rate));
        let mut ci = "—".to_owned();
        let mut mad = None;
        let mut badge = "Unverified".to_owned();
        if let Some(rate) = rate {
            let deltas: Vec<_> = ts
                .iter()
                .map(|t| t.row.samples[1].wall_s - t.row.samples[0].wall_s)
                .collect();
            let stats = stats::stats(deltas).unwrap();
            let n = (b.ticks - 20) as f64;
            if stats.ci.0 > 0. {
                ci = format!("{:.2} – {:.2}", n / stats.ci.1, n / stats.ci.0);
            }
            if stats.min > 0. {
                mad = stats::median(
                    ts.iter()
                        .filter_map(|t| value(t).map(|v| (v - rate).abs()))
                        .collect(),
                );
            }
            let status = if stats.min >= b.min_delta_s {
                "<b>PASS</b>"
            } else {
                "<strong>LOW</strong>"
            };
            badge = format!("{status} {:.3} s / {} s", stats.min, b.min_delta_s);
        }
        write!(out,"<tr><td>{}</td><td>{}/{}</td><td>{}</td><td>{ci}</td><td>{}</td><td>{}</td><td>{}</td><td>{badge}</td></tr>",name(e),ts.iter().filter(|t|valid_trial(t)).count(),b.iterations,display(rate),display(mad),pct(ratio(rate,reference("native"),true)),pct(ratio(rate,reference("fex"),true))).unwrap();
    }
    out.push_str(END);
    out.push_str(&bars("Median ticks/s", &chart, "unscored"));
    let has_thermal_or_ghz = engines.values().flatten().any(|t| {
        t.row.samples.iter().any(|s| {
            s.telemetry.iter().any(|r| {
                r.cpu_big_c().is_some()
                    || r.skin_c().is_some()
                    || r.thermal_status.is_some()
                    || !r.time_in_state_ms.is_empty()
            })
        })
    });
    if has_thermal_or_ghz {
        out.push_str("<h3>Thermal &amp; compute-energy telemetry</h3><p>Peak AIDL ThermalHAL temperatures, worst Thermal Status, and frequency-integrated active GHz·s (from Linux cpufreq time_in_state deltas) across verified long-leg launches.</p>");
        table(
            out,
            &[
                "Peak BIG °C",
                "Peak Skin °C",
                "Peak Battery °C",
                "Max Thermal Status",
                "Median Active GHz·s",
                "Peak Cluster Mean MHz",
            ],
        );
        for (&e, ts) in &engines {
            let long_samples: Vec<_> = ts
                .iter()
                .filter(|t| valid_trial(t))
                .filter_map(|t| t.row.samples.get(1))
                .collect();
            let readings: Vec<&Reading> = long_samples.iter().flat_map(|s| &s.telemetry).collect();
            let peak_big = readings
                .iter()
                .filter_map(|r| r.cpu_big_c().or_else(|| r.soc()))
                .reduce(f64::max);
            let peak_skin = readings.iter().filter_map(|r| r.skin_c()).reduce(f64::max);
            let peak_bat = readings.iter().filter_map(|r| r.battery_c).reduce(f64::max);
            let max_status = readings.iter().filter_map(|r| r.thermal_status).max();
            let ghz_s = stats::median(
                long_samples
                    .iter()
                    .filter_map(|s| {
                        let first = s.telemetry.first()?;
                        let last = s.telemetry.last()?;
                        total_active_ghz_s(first, last)
                    })
                    .collect(),
            );
            let peak_cluster_mhz = stats::median(
                long_samples
                    .iter()
                    .filter_map(|s| {
                        let first = s.telemetry.first()?;
                        let last = s.telemetry.last()?;
                        cluster_ghz_s(first, last)
                            .values()
                            .map(|c| c.mean_mhz)
                            .reduce(f64::max)
                    })
                    .collect(),
            );
            write!(
                out,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                name(e),
                display(peak_big),
                display(peak_skin),
                display(peak_bat),
                max_status.map_or_else(|| "—".into(), |v| v.to_string()),
                display(ghz_s),
                display(peak_cluster_mhz),
            )
            .unwrap();
        }
        out.push_str(END);
    }
    for t in rows {
        if let Some(err) = &t.row.failure {
            write!(out, "<pre>{} · {}</pre>", name(&t.row.engine), esc(err)).unwrap();
        }
    }
    let Some((_, first)) = extra.first() else {
        return;
    };
    out.push_str("<h3>Hardware PMU · gameplay deltas</h3>");
    if first.probe.events.is_empty() {
        out.push_str("<strong>Simpleperf counters unavailable. See the capability probe for details.</strong>");
    }
    let errors: usize = extra.iter().map(|(_, f)| f.errors.len()).sum();
    if errors > 0 {
        write!(
            out,
            "<strong>{errors} diagnostic errors. Affected measurements are excluded.</strong>"
        )
        .unwrap();
    }
    write!(out,"<details><summary>Simpleperf capability probe and diagnostic errors</summary><pre>{}</pre>",esc(&first.probe.log)).unwrap();
    for (t, f) in &extra {
        for err in &f.errors {
            write!(out, "<pre>{} · {}</pre>", name(&t.row.engine), esc(err)).unwrap();
        }
    }
    out.push_str("</details><p>Long minus short. Each miss or stall ratio uses its own counter pair. Repeated counters use the first available pair. User and kernel times come from the supervisor. If PMU access fails, CPU times fall back to the median timed pair. A dash means unavailable or unresolved.</p>");
    let mut counters = BTreeMap::new();
    for (t, f) in &extra {
        let mut metrics = BTreeMap::new();
        for pair in &f.stats {
            if verified_save(t, &pair.short, 20) && verified_save(t, &pair.long, b.ticks) {
                for (k, v) in pair.delta() {
                    metrics.entry(k).or_insert(v);
                }
            }
        }
        if metrics.is_empty()
            && let Some(ts) = engines.get(t.row.engine.as_str())
            && metric(ts).is_some()
        {
            for key in ["User ms", "Kernel ms"] {
                let cpu = |s: &Sample| if key == "User ms" { s.user_s } else { s.sys_s };
                if let Some(v) = stats::median(
                    ts.iter()
                        .map(|t| 1000. * (cpu(&t.row.samples[1]) - cpu(&t.row.samples[0])))
                        .collect(),
                ) {
                    metrics.insert(key.into(), v);
                }
            }
        }
        counters.insert(t.row.engine.as_str(), metrics);
    }
    table(
        out,
        &[
            "ARM64 instructions",
            "× Native",
            "× FEX",
            "CPU cycles",
            "IPC",
            "L1i MPKI",
            "L1d MPKI",
            "Branch MPKI",
            "Frontend %",
            "Backend %",
            "iTLB misses",
            "dTLB misses",
            "User ms",
            "Kernel ms",
            "Task ms",
        ],
    );
    for (&e, m) in &counters {
        let instructions = m.get("instructions").copied();
        let relative = |key: &str| {
            ratio(
                instructions,
                counters.get(key)?.get("instructions").copied(),
                true,
            )
            .map(|v| v / 100.)
        };
        let count = |key: &str| m.get(key).map_or_else(|| "—".into(), |v| format!("{v:.0}"));
        write!(
            out,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>",
            name(e),
            count("instructions"),
            display(relative("native")),
            display(relative("fex")),
            count("cpu-cycles")
        )
        .unwrap();
        for k in [
            "IPC",
            "L1i MPKI",
            "L1d MPKI",
            "Branch MPKI",
            "Frontend %",
            "Backend %",
            "iTLB-load-misses",
            "dTLB-load-misses",
            "User ms",
            "Kernel ms",
            "task-clock",
        ] {
            write!(out, "<td>{}</td>", display(m.get(k).copied())).unwrap();
        }
        out.push_str("</tr>");
    }
    out.push_str(END);
    out.push_str("<h3>PC samples and profiler audit</h3><p>Whole-launch period shares at 1,000 Hz. Task-clock is a time fallback. Anonymous code is a JIT proxy. Unresolved PCs count towards Other. HEX timers cover instrumented regions only. Dispatch and compilation can both occupy hex.dll, so individual timer categories cannot be inferred from a DSO alone.</p>");
    table(
        out,
        &[
            "Event",
            "JIT anon",
            "hex.dll",
            "Wine / Win32",
            "Kernel",
            "glibc / shim",
            "Other",
            "Of which unresolved",
            "t_exec",
            "t_dispatch",
            "t_ec",
            "t_compile",
            "Exec − JIT (pp)",
            "Profile overhead",
        ],
    );
    for (t, f) in &extra {
        let e = t.row.engine.as_str();
        let pc =
            f.pc.as_ref()
                .filter(|s| verified_save(t, &s.sample, b.ticks));
        let profile = f
            .profile
            .as_ref()
            .filter(|s| e == "hex-v2" && verified_save(t, s, b.ticks));
        write!(
            out,
            "<tr><td>{}</td><td>{}</td>",
            name(e),
            pc.map_or_else(|| "—".into(), |s| esc(&s.event))
        )
        .unwrap();
        for k in pmu::BUCKETS {
            write!(out, "<td>{}</td>", pct(pc.and_then(|p| p.share(k)))).unwrap();
        }
        write!(
            out,
            "<td>{}</td>",
            pct(pc
                .filter(|s| s.total > 0.)
                .map(|s| 100. * s.unresolved / s.total))
        )
        .unwrap();
        let timers = ["t_exec", "t_dispatch", "t_ec", "t_compile"]
            .map(|k| profile?.hex_counters.get(k).map(|&n| n as f64));
        let total: Option<f64> = timers.iter().copied().sum();
        let shares = timers.map(|v| Some(100. * v? / total.filter(|n| *n > 0.)?));
        for v in shares {
            write!(out, "<td>{}</td>", pct(v)).unwrap();
        }
        let gap = shares[0]
            .zip(
                pc.filter(|p| p.periods.contains_key("jit_anon"))
                    .and_then(|p| p.share("jit_anon")),
            )
            .map(|(a, b)| a - b);
        let overhead = profile.and_then(|s| {
            let ts = engines.get(e)?;
            metric(ts)?;
            let baseline = stats::median(ts.iter().map(|t| t.row.samples[1].wall_s).collect())?;
            Some(100. * (s.wall_s / baseline - 1.))
        });
        write!(
            out,
            "<td>{}</td><td>{}</td></tr>",
            display(gap),
            pct(overhead)
        )
        .unwrap();
    }
    out.push_str(END);
    out.push_str("<p>Profile overhead compares one HEX_PROFILE=1 wall time with the median uninstrumented long leg. The difference includes run-to-run noise.</p>");
    let mut snapshots = vec![];
    for (t, f) in extra {
        for (s, m) in &f.memory {
            if let Some(n) = s.ticks
                && verified_save(t, s, n)
            {
                snapshots.push((t.row.engine.as_str(), n, m));
            }
        }
    }
    memory(out, &snapshots);
}

fn memory(out: &mut String, rows: &[(&str, u64, &smaps::Snapshot)]) {
    const COLOURS: [&str; 10] = [
        "#ffbf69", "#54cbb9", "#8a91ee", "#f58d9b", "#589bfa", "#eac4fa", "#ced8e0", "#ad94c8",
        "#c8d964", "#788e9f",
    ];
    out.push_str("<h3>Process-tree smaps · VMA memory autopsy</h3><p>Stacked PSS in MiB. Table cells show PSS / RSS in MiB. Wineserver owns all its mappings. PE images exclude the three translator columns. RWX and private anonymous mappings describe permissions, not allocator ownership.</p>");
    if rows.is_empty() {
        out.push_str("<strong>No verified live snapshots.</strong>");
        return;
    }
    for (k, c) in smaps::BUCKETS.iter().zip(COLOURS) {
        write!(out, "<small><span style='color:{c}'>■</span> {k} </small>").unwrap();
    }
    let max = rows
        .iter()
        .map(|(_, _, s)| s.total.pss)
        .max()
        .unwrap()
        .max(1) as f64;
    write!(
        out,
        "<svg role=\"img\" aria-label=\"Stacked PSS MiB\" viewBox=\"0 0 850 {}\">",
        rows.len() * 27 + 10
    )
    .unwrap();
    for (i, (e, n, s)) in rows.iter().enumerate() {
        let y = i * 27 + 20;
        write!(out, "<text x='0' y='{y}'>{} · {n}</text>", name(e)).unwrap();
        let mut x = 220.;
        for (k, c) in smaps::BUCKETS.iter().zip(COLOURS) {
            let pss = s.buckets.get(*k).copied().unwrap_or_default().pss as f64;
            let w = pss / max * 550.;
            write!(out,"<rect x='{x:.2}' y='{}' width='{w:.2}' height='14' fill='{c}'><title>{k} · {:.2} MiB</title></rect>",y-12,pss/1024.).unwrap();
            x += w;
        }
        write!(
            out,
            "<text x='845' text-anchor='end' y='{y}'>{:.2}</text>",
            s.total.pss as f64 / 1024.
        )
        .unwrap();
    }
    out.push_str("</svg>");
    let mut columns = vec!["Ticks", "Trigger", "PIDs", "Total", "Rollup", "Within 1%"];
    columns.extend(smaps::BUCKETS);
    table(out, &columns);
    let mib =
        |m: smaps::Memory| format!("{:.2} / {:.2}", m.pss as f64 / 1024., m.rss as f64 / 1024.);
    for (e, n, s) in rows {
        write!(
            out,
            "<tr><td>{}</td><td>{n}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>",
            name(e),
            esc(&s.trigger),
            s.pids.len(),
            mib(s.total),
            mib(s.rollup),
            if s.reconciled() {
                "<b>PASS</b>"
            } else {
                "<strong>CHECK</strong>"
            }
        )
        .unwrap();
        for key in smaps::BUCKETS {
            write!(
                out,
                "<td>{}</td>",
                mib(s.buckets.get(key).copied().unwrap_or_default())
            )
            .unwrap();
        }
        out.push_str("</tr>");
    }
    out.push_str(END);
    out.push_str("<details><summary>Five largest private anonymous rw-p mappings by PSS per snapshot</summary>");
    for (e, n, s) in rows {
        write!(out, "<h4>{} · {n} ticks</h4><ol>", name(e)).unwrap();
        for (pid, range, m) in &s.largest {
            write!(out, "<li>PID {pid} · {} · {} MiB</li>", esc(range), mib(*m)).unwrap();
        }
        out.push_str("</ol>");
    }
    out.push_str("</details>");
}
