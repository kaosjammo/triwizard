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
    out.push_str("</details><p>Long minus short. Headline instructions, cycles and IPC prefer the dedicated unmultiplexed 2-counter baseline (or the lowest-cardinality unmultiplexed group on legacy archives). Each miss or stall ratio stays paired with its own group's numerator and denominator. Groups below 99% running coverage or drifting more than 5% from baseline are flagged as multiplexed/scaled. User and kernel times come from the supervisor.</p>");
    let mut counters = BTreeMap::new();
    let mut coverage_badges: BTreeMap<&str, String> = BTreeMap::new();
    let mut group_rows: Vec<(&str, usize, pmu::GroupAudit)> = vec![];
    let mut any_multiplexed = false;
    for (t, f) in &extra {
        let verified_pairs: Vec<&pmu::CounterPair> = f
            .stats
            .iter()
            .filter(|pair| {
                verified_save(t, &pair.short, 20) && verified_save(t, &pair.long, b.ticks)
            })
            .collect();
        // Pick the best unmultiplexed baseline group: prefer an explicit 2-counter baseline,
        // else fall back to the fewest-hardware-event non-scaled group (highest insns on ties).
        let baseline_idx = verified_pairs
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                let a = p.compute_audit(None);
                !a.any_scaled
                    && !a.warning_present
                    && a.delta_instructions.is_some_and(|v| v > 0.0)
            })
            .min_by(|(_, a), (_, b)| {
                let ab = !a.is_baseline_pair();
                let bb = !b.is_baseline_pair();
                ab.cmp(&bb)
                    .then_with(|| a.hw_event_count().cmp(&b.hw_event_count()))
                    .then_with(|| {
                        let ia = a.delta().get("instructions").copied().unwrap_or(0.0);
                        let ib = b.delta().get("instructions").copied().unwrap_or(0.0);
                        ib.total_cmp(&ia)
                    })
            })
            .map(|(idx, _)| idx);
        let baseline_insns = baseline_idx
            .and_then(|idx| verified_pairs[idx].delta().get("instructions").copied());
        let mut metrics = BTreeMap::new();
        if let Some(bidx) = baseline_idx {
            for (k, v) in verified_pairs[bidx].delta() {
                if matches!(
                    k.as_str(),
                    "instructions" | "cpu-cycles" | "IPC" | "User ms" | "Kernel ms"
                ) {
                    metrics.insert(k, v);
                }
            }
        }
        let mut eng_multiplexed = false;
        let mut eng_min_pct: Option<f64> = None;
        let mut eng_worst_drift: Option<f64> = None;
        let mut has_dedicated_base = false;
        for (idx, pair) in verified_pairs.iter().enumerate() {
            let audit = pair.compute_audit(baseline_insns);
            has_dedicated_base |= pair.is_baseline_pair() && !audit.multiplexed;
            if audit.multiplexed {
                eng_multiplexed = true;
                any_multiplexed = true;
            }
            if let Some(p) = audit.min_running_pct {
                eng_min_pct = Some(eng_min_pct.map_or(p, |m| m.min(p)));
            }
            if let Some(r) = audit.insns_vs_baseline
                && (r - 1.0).abs() > pmu::BASELINE_DRIFT_MAX_FRAC
            {
                eng_worst_drift = Some(match eng_worst_drift {
                    Some(prev) if (prev - 1.0).abs() >= (r - 1.0).abs() => prev,
                    _ => r,
                });
            }
            for (k, v) in pair.delta() {
                metrics.entry(k).or_insert(v);
            }
            group_rows.push((t.row.engine.as_str(), idx, audit));
        }
        let badge = if verified_pairs.is_empty() {
            "—".to_owned()
        } else if eng_multiplexed {
            if let Some(p) = eng_min_pct
                && p < pmu::MULTIPLEX_COVERAGE_MIN_PCT
            {
                format!("<strong>SCALED ({p:.1}%)</strong>")
            } else if let Some(r) = eng_worst_drift {
                format!("<strong>MULTIPLEXED ({r:.2}×)</strong>")
            } else {
                "<strong>MULTIPLEXED</strong>".to_owned()
            }
        } else if let Some(p) = eng_min_pct {
            format!("{p:.1}%")
        } else if has_dedicated_base {
            "exact (2-ctr)".to_owned()
        } else {
            "unmultiplexed".to_owned()
        };
        coverage_badges.insert(t.row.engine.as_str(), badge);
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
    if any_multiplexed {
        out.push_str("<strong>PMU multiplexing detected: one or more counter groups had &lt;99% running coverage or &gt;5% instruction-count drift versus the unmultiplexed baseline. Scaled counts are flagged below; do not treat multiplexed group totals as exact unmultiplexed counts.</strong>");
    }
    table(
        out,
        &[
            "ARM64 instructions",
            "× Native",
            "× FEX",
            "CPU cycles",
            "IPC",
            "PMU coverage",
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
        let cov = coverage_badges
            .get(e)
            .map(String::as_str)
            .unwrap_or("—");
        write!(
            out,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{cov}</td>",
            name(e),
            count("instructions"),
            display(relative("native")),
            display(relative("fex")),
            count("cpu-cycles"),
            display(m.get("IPC").copied()),
        )
        .unwrap();
        for k in [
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
    if !group_rows.is_empty() {
        out.push_str("<details><summary>Per-group PMU multiplexing &amp; coverage audit</summary>");
        table(
            out,
            &[
                "Group",
                "Events",
                "Δ Instructions",
                "Δ Cycles",
                "× Baseline",
                "Implied runtime (s)",
                "Running %",
                "time_running / time_enabled (ns)",
                "Status",
            ],
        );
        for (e, idx, audit) in &group_rows {
            let status = if audit.multiplexed {
                if audit.any_scaled {
                    "<strong>SCALED (&lt;99%)</strong>"
                } else {
                    "<strong>MULTIPLEXED</strong>"
                }
            } else {
                "EXACT"
            };
            let running = audit
                .min_running_pct
                .map_or_else(|| "—".into(), |p| format!("{p:.2}%"));
            let times = match (audit.time_running_ns, audit.time_enabled_ns) {
                (Some(r), Some(en)) => format!("{r} / {en}"),
                _ => "—".into(),
            };
            write!(
                out,
                "<tr><td>{}</td><td>#{idx}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{running}</td><td>{times}</td><td>{status}</td></tr>",
                name(e),
                esc(&audit.events.join(", ")),
                audit
                    .delta_instructions
                    .map_or_else(|| "—".into(), |v| format!("{v:.0}")),
                audit
                    .delta_cycles
                    .map_or_else(|| "—".into(), |v| format!("{v:.0}")),
                display(audit.insns_vs_baseline),
                display(audit.long_implied_runtime_s),
            )
            .unwrap();
        }
        out.push_str(END);
        out.push_str("</details>");
    }
    out.push_str("<h3>PC samples and profiler audit</h3><p>Whole-launch period shares at 1,000 Hz. Task-clock is a time fallback. Anonymous code is a JIT proxy. Unresolved PCs count towards Other. HEX timers cover instrumented regions only. Dispatch and compilation can both occupy hex.dll, so individual timer categories cannot be inferred from a DSO alone.</p>");
    let mut profile_attribution_notes: Vec<String> = vec![];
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
            "Timed returns",
            "Profile returns",
        ],
    );
    let mut hot_site_rows: Vec<(&str, &pmu::HotSite)> = vec![];
    let mut guest_site_rows: Vec<(&str, &pmu::GuestSite)> = vec![];
    let mut guest_attr_summary: Vec<String> = vec![];
    for (t, f) in &extra {
        let e = t.row.engine.as_str();
        let pc =
            f.pc.as_ref()
                .filter(|s| verified_save(t, &s.sample, b.ticks));
        if let Some(p) = pc {
            for site in &p.top_sites {
                hot_site_rows.push((e, site));
            }
            for gsite in &p.top_guest_sites {
                guest_site_rows.push((e, gsite));
            }
            if let Some(apct) = p.jit_attributed_pct
                && !p.top_guest_sites.is_empty()
            {
                guest_attr_summary.push(format!("{} ({apct:.1}% of JIT)", name(e)));
            }
        }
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
        let timed_returns = engines.get(e).and_then(|ts| {
            stats::median(
                ts.iter()
                    .filter(|t| valid_trial(t))
                    .filter_map(|t| {
                        t.row
                            .samples
                            .get(1)?
                            .hex_counters
                            .get("dispatcher_returns")
                            .map(|&n| n as f64)
                    })
                    .collect(),
            )
        });
        let profile_returns = profile
            .and_then(|s| s.hex_counters.get("dispatcher_returns"))
            .map(|&n| n as f64);
        if profile.is_some() {
            let note = match (timed_returns, profile_returns) {
                (Some(tr), Some(pr)) if tr > 0.0 => format!(
                    "{}: HEX_PROFILE=1 recorded {pr:.0} dispatcher returns vs {tr:.0} timed ({:.1}×). Do not attribute timed-path hotness or dispatch overhead from HEX_PROFILE=1.",
                    name(e),
                    pr / tr
                ),
                (_, Some(pr)) => format!(
                    "{}: HEX_PROFILE=1 recorded {pr:.0} dispatcher returns on an instrumented path. Do not attribute timed-path hotness from HEX_PROFILE=1.",
                    name(e)
                ),
                _ => format!(
                    "{}: HEX_PROFILE=1 instruments the dispatch path and alters chaining behaviour. Do not attribute timed-path hotness from HEX_PROFILE=1.",
                    name(e)
                ),
            };
            profile_attribution_notes.push(note);
        }
        write!(
            out,
            "<td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            display(gap),
            pct(overhead),
            timed_returns.map_or_else(|| "—".into(), |v| format!("{v:.0}")),
            profile_returns.map_or_else(|| "—".into(), |v| format!("{v:.0}")),
        )
        .unwrap();
    }
    out.push_str(END);
    if !profile_attribution_notes.is_empty() {
        out.push_str("<strong>Profiler attribution warning: ");
        for (i, note) in profile_attribution_notes.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(note);
        }
        out.push_str("</strong>");
    }
    out.push_str("<p>Profile overhead compares one HEX_PROFILE=1 wall time with the median uninstrumented long leg. Timed returns and HEX_PROFILE=1 returns are kept strictly separate because instrumentation alters chaining and dispatch frequency.</p>");
    if !hot_site_rows.is_empty() {
        out.push_str("<details><summary>Top sampled hot sites (simpleperf record)</summary>");
        table(out, &["Bucket", "DSO", "Symbol", "Share %", "Raw period"]);
        for (e, site) in &hot_site_rows {
            write!(
                out,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.2}%</td><td>{:.0}</td></tr>",
                name(e),
                esc(&site.bucket),
                esc(&site.dso),
                esc(&site.symbol),
                site.share_pct,
                site.period,
            )
            .unwrap();
        }
        out.push_str(END);
        out.push_str("</details>");
    }
    if !guest_site_rows.is_empty() {
        out.push_str("<details><summary>Top sampled guest RVAs (zero-overhead HEX_JIT_MAP attribution)</summary>");
        if !guest_attr_summary.is_empty() {
            write!(
                out,
                "<p>Timed-path simpleperf PC attribution via HEX_JIT_MAP (uninstrumented hot path; separate from HEX_PROFILE=1): {}.</p>",
                guest_attr_summary.join(", ")
            )
            .unwrap();
        }
        table(
            out,
            &[
                "Guest location",
                "Guest RIP",
                "Region",
                "Total %",
                "JIT %",
                "Raw period",
            ],
        );
        for (e, site) in &guest_site_rows {
            let region = site
                .region
                .as_deref()
                .map(esc)
                .unwrap_or_else(|| "—".into());
            write!(
                out,
                "<tr><td>{}</td><td>{}</td><td>0x{:x}</td><td>{region}</td><td>{:.2}%</td><td>{}</td><td>{:.0}</td></tr>",
                name(e),
                esc(&site.location),
                site.guest_rip,
                site.share_pct,
                pct(site.jit_share_pct),
                site.period,
            )
            .unwrap();
        }
        out.push_str(END);
        out.push_str("</details>");
    }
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

    let kib_mib = |kib: u64| format!("{:.2}", kib as f64 / 1024.);
    let rich_rows: Vec<_> = rows
        .iter()
        .filter(|(_, _, s)| !s.total_pages.is_zero() || !s.mappings.is_empty())
        .copied()
        .collect();
    if !rich_rows.is_empty() {
        out.push_str("<h3>PSS Clean/Dirty &amp; Shared/Private breakdown</h3><p>Exact per-mapping smaps sums across all participating processes (in MiB), reconciled against both per-process totals and kernel smaps_rollup so cross-process shifts cannot masquerade as reclaimed memory.</p>");
        table(
            out,
            &[
                "Ticks",
                "PIDs",
                "VMAs",
                "Total PSS",
                "Total RSS",
                "Shared Clean",
                "Shared Dirty",
                "Private Clean",
                "Private Dirty",
                "Anonymous",
                "Reconciled",
            ],
        );
        for (e, n, s) in &rich_rows {
            let p = s.total_pages;
            let vmas: usize = s.processes.iter().map(|pr| pr.vma_count).sum();
            write!(
                out,
                "<tr><td>{}</td><td>{n}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                name(e),
                s.pids.len(),
                vmas.max(s.mappings.len()),
                kib_mib(p.pss_kib),
                kib_mib(p.rss_kib),
                kib_mib(p.shared_clean_kib),
                kib_mib(p.shared_dirty_kib),
                kib_mib(p.private_clean_kib),
                kib_mib(p.private_dirty_kib),
                kib_mib(p.anonymous_kib),
                if s.fully_reconciled() {
                    "<b>PASS</b>"
                } else {
                    "<strong>CHECK</strong>"
                }
            )
            .unwrap();
        }
        out.push_str(END);

        out.push_str("<details><summary>Per-process reconciled breakdown (all participating processes)</summary>");
        for (e, n, s) in &rich_rows {
            if s.processes.is_empty() {
                continue;
            }
            write!(out, "<h4>{} · {n} ticks</h4>", name(e)).unwrap();
            out.push_str("<div class='scroll'><table><thead><tr><th>PID</th><th>Process</th><th>VMAs</th><th>PSS MiB</th><th>Rollup PSS</th><th>RSS MiB</th><th>Shared Clean</th><th>Shared Dirty</th><th>Private Clean</th><th>Private Dirty</th><th>Anonymous</th><th>Check</th></tr></thead><tbody>");
            for pr in &s.processes {
                write!(
                    out,
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    pr.pid,
                    esc(&pr.comm),
                    pr.vma_count,
                    kib_mib(pr.total.pss_kib),
                    kib_mib(pr.rollup.pss_kib),
                    kib_mib(pr.total.rss_kib),
                    kib_mib(pr.total.shared_clean_kib),
                    kib_mib(pr.total.shared_dirty_kib),
                    kib_mib(pr.total.private_clean_kib),
                    kib_mib(pr.total.private_dirty_kib),
                    kib_mib(pr.total.anonymous_kib),
                    if pr.reconciled() { "<b>PASS</b>" } else { "<strong>CHECK</strong>" },
                )
                .unwrap();
            }
            out.push_str(END);
        }
        out.push_str("</details>");

        out.push_str("<details><summary>Per-bucket Clean/Dirty &amp; Shared/Private breakdown</summary>");
        for (e, n, s) in &rich_rows {
            if s.bucket_pages.is_empty() {
                continue;
            }
            write!(out, "<h4>{} · {n} ticks</h4>", name(e)).unwrap();
            out.push_str("<div class='scroll'><table><thead><tr><th>Bucket</th><th>PSS MiB</th><th>RSS MiB</th><th>Shared Clean</th><th>Shared Dirty</th><th>Private Clean</th><th>Private Dirty</th><th>Anonymous</th></tr></thead><tbody>");
            for key in smaps::BUCKETS {
                let p = s.bucket_pages.get(key).copied().unwrap_or_default();
                if p.is_zero() {
                    continue;
                }
                write!(
                    out,
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc(key),
                    kib_mib(p.pss_kib),
                    kib_mib(p.rss_kib),
                    kib_mib(p.shared_clean_kib),
                    kib_mib(p.shared_dirty_kib),
                    kib_mib(p.private_clean_kib),
                    kib_mib(p.private_dirty_kib),
                    kib_mib(p.anonymous_kib),
                )
                .unwrap();
            }
            out.push_str(END);
        }
        out.push_str("</details>");

        let pe_rows: Vec<_> = rich_rows
            .iter()
            .filter_map(|&(e, n, s)| s.pe_sections.as_ref().map(|pe| (e, n, pe)))
            .collect();
        if !pe_rows.is_empty() {
            const PE_COLS: [&str; 9] = [
                ".text", ".rdata", ".data", ".pdata", ".rsrc", ".reloc", "header", "mixed",
                "unknown",
            ];
            out.push_str("<h3>PE-Section PSS breakdown</h3><p>Offline PE/COFF section join over resident PE/DLL/EXE mappings (PSS in MiB). Pages spanning multiple sections are preserved explicitly as <code>mixed</code>; unresolved images or unmatched offsets stay <code>unknown</code>.</p>");
            let mut cols = vec!["Ticks", "Resolved PE images", "PE Total PSS", "PE Private Dirty", "PE Shared Clean"];
            cols.extend(PE_COLS);
            cols.push("other sections");
            table(out, &cols);
            for (e, n, pe) in &pe_rows {
                let mut total = smaps::PageBreakdown::default();
                let mut other_pss = 0u64;
                for (sec, &b) in &pe.by_section {
                    total += b;
                    if !PE_COLS.contains(&sec.as_str()) {
                        other_pss += b.pss_kib;
                    }
                }
                write!(
                    out,
                    "<tr><td>{}</td><td>{n}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>",
                    name(e),
                    pe.resolved_images,
                    kib_mib(total.pss_kib),
                    kib_mib(total.private_dirty_kib),
                    kib_mib(total.shared_clean_kib),
                )
                .unwrap();
                for col in PE_COLS {
                    let pss = pe.by_section.get(col).map_or(0, |b| b.pss_kib);
                    write!(out, "<td>{}</td>", kib_mib(pss)).unwrap();
                }
                write!(out, "<td>{}</td></tr>", kib_mib(other_pss)).unwrap();
            }
            out.push_str(END);

            out.push_str("<details><summary>Top PE images by PSS (per-section breakdown)</summary>");
            for (e, n, pe) in &pe_rows {
                write!(out, "<h4>{} · {n} ticks</h4>", name(e)).unwrap();
                let mut images: Vec<_> = pe
                    .by_image
                    .iter()
                    .map(|(img, secs)| {
                        let tot: u64 = secs.values().map(|b| b.pss_kib).sum();
                        (img, secs, tot)
                    })
                    .collect();
                images.sort_by_key(|v| std::cmp::Reverse(v.2));
                images.truncate(20);
                out.push_str("<div class='scroll'><table><thead><tr><th>PE Image</th><th>Section</th><th>PSS MiB</th><th>RSS MiB</th><th>Shared Clean</th><th>Private Clean</th><th>Private Dirty</th></tr></thead><tbody>");
                for (img, secs, _) in images {
                    let mut ordered: Vec<_> = secs.iter().collect();
                    ordered.sort_by_key(|(_, b)| std::cmp::Reverse(b.pss_kib));
                    for (sec, b) in ordered {
                        write!(
                            out,
                            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                            esc(img),
                            esc(sec),
                            kib_mib(b.pss_kib),
                            kib_mib(b.rss_kib),
                            kib_mib(b.shared_clean_kib),
                            kib_mib(b.private_clean_kib),
                            kib_mib(b.private_dirty_kib),
                        )
                        .unwrap();
                    }
                }
                out.push_str(END);
            }
            out.push_str("</details>");
        }

        out.push_str("<details><summary>Top 25 resident mappings by PSS per snapshot</summary>");
        for (e, n, s) in &rich_rows {
            if s.mappings.is_empty() {
                continue;
            }
            write!(out, "<h4>{} · {n} ticks</h4>", name(e)).unwrap();
            let mut top: Vec<_> = s.mappings.iter().collect();
            top.sort_by_key(|m| std::cmp::Reverse(m.pages.pss_kib));
            top.truncate(25);
            out.push_str("<div class='scroll'><table><thead><tr><th>PID</th><th>Process</th><th>Bucket</th><th>PE Section</th><th>Perms</th><th>Offset</th><th>Size MiB</th><th>PSS MiB</th><th>RSS MiB</th><th>Shared Clean</th><th>Private Dirty</th><th>Path</th></tr></thead><tbody>");
            for m in top {
                write!(
                    out,
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>0x{:x}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    m.pid,
                    esc(&m.comm),
                    esc(&m.bucket),
                    m.pe_section.as_deref().map(esc).unwrap_or_else(|| "—".into()),
                    esc(&m.perms),
                    m.offset,
                    kib_mib(m.pages.size_kib),
                    kib_mib(m.pages.pss_kib),
                    kib_mib(m.pages.rss_kib),
                    kib_mib(m.pages.shared_clean_kib),
                    kib_mib(m.pages.private_dirty_kib),
                    esc(&m.path),
                )
                .unwrap();
            }
            out.push_str(END);
        }
        out.push_str("</details>");
    }
}
