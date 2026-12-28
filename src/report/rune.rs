//! Compare the cumulative v2 controls in dependency order, independently
//! of the (deliberately different) order in which the runner timed them.
use super::*;

fn counter(d: &Dataset, key: &str) -> Option<u64> {
    let mut values = d
        .rows
        .iter()
        .flat_map(|r| &r.samples)
        .map(|s| s.hex_counters.get(key).copied());
    let first = values.next()??;
    values.all(|n| n == Some(first)).then_some(first)
}

fn stage(d: &Dataset) -> Option<usize> {
    if counter(d, "engine") != Some(2) || counter(d, "regpin") != Some(1) {
        return None;
    }
    let settings = ["chain", "ibc", "deadflags", "trace", "cache_mb"]
        .map(|k| counter(d, k).unwrap_or(u64::MAX));
    match settings {
        [0, 0, 0, 0, 64] => Some(0),
        [1, 0, 0, 0, 64] => Some(1),
        [1, 1, 0, 0, 64] => Some(2),
        [1, 1, 1, 0, 64] => Some(3),
        [1, 1, 1, 1, 64] => Some(4),
        [1, 1, 1, 1, 16] => Some(5),
        _ => None,
    }
}

fn times(d: &Dataset, engine: &str) -> [Option<f64>; 2] {
    ["micro", "openttd"].map(|workload| {
        d.groups
            .get(&Key {
                workload: workload.into(),
                engine: engine.into(),
                cache: "warm".into(),
            })
            .and_then(Group::score_time)
    })
}

pub(super) fn overview(data: &[&Dataset]) -> String {
    let mut candidates: Vec<_> = data.iter().filter_map(|&d| Some((stage(d)?, d))).collect();
    if candidates.is_empty() {
        return String::new();
    }
    candidates.sort_by_key(|(n, _)| *n);
    let mut rows = Vec::new();
    for &d in data {
        if d.first().label == "stage2-baseline" {
            for (engine, label) in [("hex", "Stage 2"), ("fex", "FEX"), ("box64ec", "Box64EC")] {
                rows.push((label, engine, times(d, engine)));
            }
        }
        if d.first().label == "stage3-trace" {
            rows.push(("Stage 3A + TRACE", "hex", times(d, "hex")))
        }
    }
    const NAMES: [&str; 6] = [
        "v2-persist",
        "v2-chain",
        "v2-ibc",
        "v2-deadflags",
        "v2-full",
        "v2-bounded16",
    ];
    for &(n, d) in &candidates {
        rows.push((NAMES[n], "hex", times(d, "hex")))
    }
    let mut out = String::from(
        "<section><div class='eyebrow'>RUNE v2 / Persistent registers</div><h2>Wall time by configuration</h2><div class='grid'>",
    );
    for (j, name) in ["Microbenchmark", "OpenTTD · 100 ticks"]
        .into_iter()
        .enumerate()
    {
        let max = rows.iter().filter_map(|r| r.2[j]).fold(0f64, f64::max);
        write!(
            out,
            "<article><h3>{name}<small>Median · seconds</small></h3>"
        )
        .unwrap();
        for (label, engine, pair) in &rows {
            let w = pair[j].map_or(0., |v| v / max * 100.);
            write!(out,"<div class='timing {engine}'><span>{label}</span><div><i style='width:{w:.3}%'></i></div><b>{}</b></div>",display(pair[j])).unwrap();
        }
        out.push_str("</article>");
    }
    out.push_str("</div><p>Lower is faster. Archived Stage 2, FEX and Box64EC launches included a preceding 10-tick leg. Stage 3A and v2 used only 100 ticks. The v2 rows below follow switch dependencies, independently of trial order. Small differences can reflect run order, cache warming and host activity.</p><h3>What each switch changed</h3><div class='scroll'><table><thead><tr><th>Configuration</th><th>Micro Δ</th><th>OpenTTD Δ</th><th>Dispatcher returns</th><th>Patched branches</th><th>Host / guest</th><th>Save checks</th></tr></thead><tbody>");
    let mut previous = None;
    for (n, d) in candidates {
        let pair = times(d, "hex");
        let mut delta = ["—".to_owned(), "—".to_owned()];
        if let Some((k, old)) = previous
            && n == k + 1
        {
            let old: [Option<f64>; 2] = old;
            delta = [change(old[0], pair[0]), change(old[1], pair[1])];
        }
        previous = Some((n, pair));
        let worlds: Vec<_> = d
            .rows
            .iter()
            .filter(|r| r.workload == "openttd" && r.engine == "hex" && r.cache == "warm")
            .collect();
        let samples: Vec<_> = worlds
            .iter()
            .filter(|r| valid(r))
            .filter_map(|r| r.samples.last())
            .map(|s| &s.hex_counters)
            .collect();
        let count = |key: &str| {
            stats::median(
                samples
                    .iter()
                    .filter_map(|c| c.get(key).map(|&n| n as f64))
                    .collect(),
            )
            .map(|n| format!("{n:.0}"))
            .unwrap_or_else(|| "—".into())
        };
        let ratio = stats::median(
            samples
                .iter()
                .filter_map(|c| {
                    Some(*c.get("host_bytes")? as f64 / (*c.get("guest_bytes")?).max(1) as f64)
                })
                .collect(),
        );
        let saves = samples
            .iter()
            .filter(|c| c.get("save_matches_stage2") == Some(&1))
            .count();
        write!(out,"<tr><td class='hex'>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}×</td><td>{saves}/{}</td></tr>",NAMES[n],delta[0],delta[1],count("dispatcher_returns"),count("chains_patched"),display(ratio),worlds.len()).unwrap();
    }
    out.push_str("</tbody></table></div><p>Start with persistent registers. Each row then adds direct chaining, inline indirect caching, dead flags with native conditions, or trace fusion. The last row reduces the cache from 64 to 16 MiB. Each delta compares wall time to the preceding v2 configuration. Negative means faster. OpenTTD counts and expansion ratios are medians. Save checks exclude exactly the 32-byte DATE.id. Inline hits bypass Rust, so the legacy L1 counters do not measure them.</p></section>");
    out
}

pub(super) fn census(d: &Dataset) -> String {
    let mut out = String::from(
        "<section><div class='eyebrow'>Separate entry census · excluded from timings</div><h2>Code covering 90% of entries</h2><div class='scroll'><table><tr><th>Workload</th><th>Visits</th><th>Translations entered</th><th>Top translations</th><th>Body bytes</th></tr>",
    );
    for r in &d.rows {
        write!(out, "<tr><td>{}</td>", title(&r.workload)).unwrap();
        if valid(r) {
            let c = &r.samples.last().unwrap().hex_counters;
            for key in [
                "hot_visits",
                "hot_translations",
                "hot90_blocks",
                "hot90_bytes",
            ] {
                write!(
                    out,
                    "<td>{}</td>",
                    c.get(key).map(u64::to_string).unwrap_or_else(|| "—".into())
                )
                .unwrap();
            }
        } else {
            out.push_str("<td colspan='4'>Failed verification</td>")
        }
        out.push_str("</tr>");
    }
    out.push_str("</table></div><p>Visits include direct chains and inline cache hits. Each translation counts separately. Internal loops within a trace do not cross its entry counter. Body sizes include the revocation gate and exclude counter instructions.</p><details><summary>Census evidence</summary><pre>");
    for r in &d.rows {
        writeln!(out, "{}", esc(&serde_json::to_string(r).unwrap())).unwrap()
    }
    out.push_str("</pre></details></section>");
    out
}
