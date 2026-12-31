mod lab;
use super::*;
mod rune;
use crate::stats::{Dataset, Group, Key, valid};
use std::{collections::BTreeSet, fmt::Write};

fn display(n: Option<f64>) -> String {
    n.map(|x| format!("{x:.3}")).unwrap_or_else(|| "—".into())
}
fn pct(n: Option<f64>) -> String {
    n.map(|x| format!("{x:.1}%")).unwrap_or_else(|| "—".into())
}
fn change(before: Option<f64>, after: Option<f64>) -> String {
    match before.zip(after) {
        Some((b, a)) if b > 0. => {
            let p = (a / b - 1.) * 100.;
            let flag = if p.abs() < 0.005 {
                "⚪"
            } else if p < 0. {
                "🟢"
            } else {
                "🔴"
            };
            format!("{flag} {p:+.2}%")
        }
        _ => "—".into(),
    }
}
fn status(g: Option<&Group>) -> String {
    match g {
        Some(g) => format!(
            "{} {}/{}",
            if g.passed() { "PASS" } else { "FAIL" },
            g.good,
            g.total
        ),
        None => "UNRUN".into(),
    }
}
fn name(e: &str) -> &str {
    match e {
        "native" => "Native ARM64",
        "hex" => "POTTER (HEX)",
        "fex" => "FEX",
        _ => "Box64EC",
    }
}
fn title(w: &str) -> &str {
    if w == "micro" {
        "Micro · checksum"
    } else {
        "OpenTTD · saves"
    }
}
fn banner(d: &Dataset) -> &str {
    if d.first().build.mode == "diagnostic-qemu" {
        "QEMU DIAGNOSTIC · functional evidence only"
    } else {
        "NATIVE ARM64"
    }
}
pub fn summary(path: &str) -> Result<()> {
    let d = Dataset::read(path)?;
    println!("{} · {path}", banner(&d));
    println!("Median wall seconds · OpenTTD 100 ticks · 95% bootstrap interval");
    for (k, g) in &d.groups {
        let span = g
            .wall
            .as_ref()
            .filter(|_| g.passed())
            .map(|s| {
                format!(
                    "{:.3} [{:.3}, {:.3}]  MAD {:.3}",
                    s.median, s.ci.0, s.ci.1, s.mad
                )
            })
            .unwrap_or_else(|| "unscored".into());
        println!(
            "{:<19} {:<5} {:<8} {:<12} {:<36} % of Native ARM64 {} · % of FEX {}",
            title(&k.workload),
            k.cache,
            name(&k.engine),
            status(Some(g)),
            span,
            pct(d.relative(k, "native")),
            pct(d.score(k))
        );
    }
    Ok(())
}
fn comparison(a: &Dataset, b: &Dataset) -> Result<String> {
    a.compatible(b)?;
    let mut out = format!(
        "Performance & Correctness Regression Table\n{} | {} → {}\nMedian wall seconds (OpenTTD 100 ticks) · lower is better · OMEN UNRUN\n",
        banner(a),
        a.first().label,
        b.first().label
    );
    writeln!(
        out,
        "{:<20} {:<6} {:<9} {:>9} {:>9} {:>12} {:>18} {:>10}  Integrity before → after",
        "Workload", "Cache", "Engine", "Before", "After", "Change", "% of Native ARM64", "% of FEX"
    )?;
    for key in a
        .groups
        .keys()
        .chain(b.groups.keys())
        .collect::<BTreeSet<_>>()
    {
        let x = a.groups.get(key);
        let y = b.groups.get(key);
        let before = x.and_then(Group::score_time);
        let after = y.and_then(Group::score_time);
        writeln!(
            out,
            "{:<20} {:<6} {:<9} {:>9} {:>9} {:>12} {:>18} {:>10}  {} → {}",
            title(&key.workload),
            key.cache,
            name(&key.engine),
            display(before),
            display(after),
            change(before, after),
            pct(b.relative(key, "native")),
            pct(b.score(key)),
            status(x),
            status(y)
        )?;
    }
    Ok(out)
}
pub fn compare(a: &str, b: &str) -> Result<()> {
    let a = read_results(a)?;
    let b = read_results(b)?;
    if schema_two(&a)? || schema_two(&b)? {
        return lab::compare(&parse_trials(&a)?, &parse_trials(&b)?);
    }
    let a = Dataset::parse(&a)?;
    let b = Dataset::parse(&b)?;
    print!("{}", comparison(&a, &b)?);
    ensure!(
        b.groups.values().all(Group::passed) && a.groups.keys().all(|k| b.groups.contains_key(k)),
        "candidate has missing or failed groups"
    );
    Ok(())
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn chart(d: &Dataset, w: &str, cache: &str, reference: &str) -> String {
    let mut data = vec![];
    for e in ENGINES {
        let k = Key {
            workload: w.into(),
            cache: cache.into(),
            engine: e.into(),
        };
        data.push((e, d.relative(&k, reference), d.groups.get(&k)));
    }
    let label = name(reference);
    let max = data.iter().filter_map(|v| v.1).fold(100., f64::max);
    let mut s = format!(
        r#"<article><h3>{} <small>{cache}</small></h3><svg viewBox="0 0 480 204" role="img" aria-label="% of {label}"><line x1="{refx}" x2="{refx}" y1="4" y2="194" stroke="currentColor" opacity=".45" stroke-dasharray="3 4"/>"#,
        title(w),
        refx = 116. + 26800. / max
    );
    for (i, (e, v, g)) in data.iter().enumerate() {
        let y = 23 + i * 49;
        let label = if v.is_some() {
            pct(*v)
        } else if g.is_some_and(|g| g.passed()) {
            "no ref".into()
        } else {
            status(*g)
        };
        write!(s,r#"<text x="0" y="{y}">{}</text><rect class="track" x="116" y="{}" width="268" height="12" rx="5"/><rect class="{e}" x="116" y="{}" width="{:.3}" height="12" rx="5"/><text x="478" y="{y}" text-anchor="end">{label}</text>"#,name(e),y-11,y-11,v.unwrap_or_default()*268./max).unwrap();
    }
    write!(s, "</svg><p>% of {label} · higher is faster</p></article>").unwrap();
    s
}
fn trend(data: &[&Dataset], key: &Key) -> String {
    let points: Vec<_> = data
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.groups.get(key)?.score_time().map(|v| (i, d, v)))
        .collect();
    if points.is_empty() {
        return String::new();
    }
    let max = points.iter().map(|p| p.2).fold(0., f64::max);
    let mut s = format!(
        "<article><h3>HEX history · {} <small>{}</small></h3>",
        title(&key.workload),
        key.cache
    );
    s.push_str(
        r#"<svg viewBox="0 0 480 145" role="img" aria-label="HEX median wall seconds by run">"#,
    );
    let mut line = String::new();
    let mut labels = String::new();
    for (i, d, v) in points {
        let x = if data.len() > 1 {
            50. + 380. * i as f64 / (data.len() - 1) as f64
        } else {
            240.
        };
        let y = 111. - v * 76. / max;
        write!(line, "{x},{y} ").unwrap();
        let sha = esc(&d.first().build.hex_git.chars().take(8).collect::<String>());
        write!(labels,r#"<circle class="hex" cx="{x}" cy="{y}" r="5"><title>{} · {sha} · {v:.3} s</title></circle>"#,esc(&d.first().label)).unwrap();
        if data.len() <= 5 || i == 0 || i + 1 == data.len() {
            write!(labels,r#"<text text-anchor="middle" x="{x}" y="{}">{v:.3} s</text><text text-anchor="middle" x="{x}" y="134">{sha}</text>"#,y-13.).unwrap();
        }
    }
    write!(s,r#"<polyline points="{line}" fill="none" stroke="var(--hex)" stroke-width="2"/>{labels}</svg><p>Median wall time · lower is faster{}</p></article>"#,if data.len()==1{" · one baseline, trend pending"}else{""}).unwrap();
    s
}
fn section(d: &Dataset) -> String {
    let r = d.first();
    let b = &r.build;
    let good = d.rows.iter().filter(|r| valid(r)).count();
    let mut s = format!(
        r#"<section><div class="eyebrow">{} · {} verified rows of {}</div><h2>{}</h2><div class="grid">"#,
        esc(&b.wine),
        good,
        d.rows.len(),
        esc(&r.label)
    );
    for (w, c) in d
        .groups
        .keys()
        .map(|k| (&k.workload, &k.cache))
        .collect::<BTreeSet<_>>()
    {
        for reference in ["native", "fex"] {
            s.push_str(&chart(d, w, c, reference));
        }
    }
    s.push_str("</div><h3>Performance &amp; integrity</h3><div class='scroll'><table><thead><tr><th>Workload</th><th>Cache</th><th>Engine</th><th>Correctness</th><th>Median s</th><th>% of Native ARM64</th><th>% of FEX</th><th>Min – max s</th><th>IQR s</th><th>MAD s</th><th>95% CI s</th><th>CPU s</th><th>RSS MiB</th></tr></thead><tbody>");
    for (k, g) in &d.groups {
        let e = &k.engine;
        write!(
            s,
            "<tr><td>{}</td><td>{}</td><td class='{e}'>{}</td><td class='{}'>{}</td>",
            title(&k.workload),
            k.cache,
            name(e),
            if g.passed() { "ok" } else { "fail" },
            status(Some(g))
        )
        .unwrap();
        if let Some(v) = &g.wall {
            write!(s,"<td>{:.3}</td><td>{}</td><td>{}</td><td>{:.3} – {:.3}</td><td>{:.3}</td><td>{:.3}</td><td>{:.3} – {:.3}</td><td>{}</td><td>{}</td>",v.median,pct(d.relative(k,"native")),pct(d.score(k)),v.min,v.max,v.iqr,v.mad,v.ci.0,v.ci.1,display(g.cpu),display(g.rss)).unwrap();
        } else {
            s.push_str("<td colspan='9'>No verified sample</td>");
        }
        s.push_str("</tr>");
    }
    s.push_str("</tbody></table></div><p>OpenTTD uses the 100-tick leg. CPU is user plus system. RSS is the median of process peak values. Failed groups cannot score. OMEN runs separately from TRIWIZARD.</p>");
    if d.rows
        .iter()
        .any(|r| r.workload == "openttd" && !r.ticks_100_only)
    {
        s.push_str("<h3>OpenTTD · paired simulation</h3><div class='scroll'><table><thead><tr><th>Engine</th><th>Cache</th><th>10 ticks · s</th><th>100 ticks · s</th><th>Fixed cost · s</th><th>Ticks / s</th><th>Positive deltas</th></tr></thead><tbody>");
        for (k, g) in d.groups.iter().filter(|(k, _)| k.workload == "openttd") {
            write!(s,"<tr><td class='{}'>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{} / {}</td></tr>",k.engine,name(&k.engine),k.cache,display(g.short),display(g.score_time()),display(g.startup.filter(|_|g.passed())),display(g.rate.filter(|_|g.passed())),g.resolved,g.good).unwrap();
        }
        s.push_str("</tbody></table></div><p>Fixed cost includes launch, world generation and exit save. The paired difference is sensitive to noise. A dash means missing or unresolved.</p>");
    }
    for r in d.rows.iter().filter(|r| !valid(r)) {
        write!(
            s,
            "<p class='fail'>{} · {} · {} #{} — {}</p>",
            name(&r.engine),
            r.workload,
            r.cache,
            r.iteration,
            esc(r.failure.as_deref().unwrap_or("invalid evidence"))
        )
        .unwrap();
    }
    s.push_str("<details><summary>Provenance &amp; run evidence</summary><table class='meta'>");
    for (key, v) in [
        ("Host", b.host.as_str()),
        ("Mode", &b.mode),
        ("Wine", &b.wine),
        ("Wine SHA-256", &b.wine_sha256),
        ("NTDLL SHA-256", &b.ntdll_sha256),
        ("QEMU SHA-256", b.qemu_sha256.as_deref().unwrap_or("direct")),
        ("HEX repository HEAD", &b.hex_git),
        ("Compiler", &b.compiler),
        ("Config SHA-256", &b.config_sha256),
    ] {
        write!(s, "<tr><th>{key}</th><td>{}</td></tr>", esc(v)).unwrap();
    }
    write!(
        s,
        "<tr><th>Seed / Unix start</th><td>{} / {}</td></tr>",
        r.seed, r.unix_s
    )
    .unwrap();
    for (key, v) in d
        .rows
        .iter()
        .flat_map(|r| {
            [
                (
                    probe_name(&r.engine),
                    r.dll_sha256.as_deref().unwrap_or(if r.engine == "native" {
                        "no translator"
                    } else {
                        "unavailable"
                    }),
                ),
                (r.workload.as_str(), r.exe_sha256.as_str()),
            ]
        })
        .collect::<BTreeSet<_>>()
    {
        write!(s, "<tr><th>{key}</th><td>{}</td></tr>", esc(v)).unwrap();
    }
    s.push_str("</table><details><summary>Individual trials · JSONL</summary><pre>");
    for row in &d.rows {
        writeln!(s, "{}", esc(&serde_json::to_string(row).unwrap())).unwrap();
    }
    s.push_str("</pre></details></details></section>");
    s
}
// Profiled datasets provide counters only. Keep their instrumented wall
// times out of the history plot and the ranked table.
fn profiled(d: &Dataset) -> bool {
    d.rows
        .iter()
        .flat_map(|r| &r.samples)
        .any(|s| s.hex_counters.get("profile") == Some(&1))
}

fn ablation(data: &[&Dataset]) -> String {
    let mut out = String::from(
        "<section><div class='eyebrow'>HEX · median wall seconds · lower is faster</div><h2>Runtime ablation</h2><div class='scroll'><table><thead><tr><th>Run</th><th>Micro</th><th>vs first</th><th>Checksums</th><th>100 ticks</th><th>vs first</th><th>Saves</th><th>JIT compiles</th><th>Pack hits</th><th>Code ratio</th><th>Peak MiB</th></tr></thead><tbody>",
    );
    let mut reference = [None; 2];
    for (i, d) in data.iter().enumerate() {
        write!(out, "<tr><td class='hex'>{}</td>", esc(&d.first().label)).unwrap();
        for (j, name) in ["micro", "openttd"].into_iter().enumerate() {
            let g = d.groups.get(&Key {
                engine: "hex".into(),
                cache: "warm".into(),
                workload: name.into(),
            });
            let wall = g.and_then(Group::score_time);
            if i == 0 {
                reference[j] = wall;
            }
            let delta = if i == 0 {
                "—".into()
            } else {
                change(reference[j], wall)
            };
            write!(
                out,
                "<td>{}</td><td>{delta}</td><td>{}</td>",
                display(wall),
                status(g)
            )
            .unwrap();
        }
        let samples: Vec<_> = d
            .rows
            .iter()
            .filter(|r| {
                r.engine == "hex" && r.workload == "openttd" && r.cache == "warm" && valid(r)
            })
            .filter_map(|r| r.samples.last())
            .collect();
        let counter = |key: &str| {
            stats::median(
                samples
                    .iter()
                    .filter_map(|s| s.hex_counters.get(key).map(|v| *v as f64))
                    .collect(),
            )
            .map(|v| format!("{v:.0}"))
            .unwrap_or_else(|| "—".into())
        };
        let expansion = stats::median(
            samples
                .iter()
                .filter_map(|s| {
                    let guest = *s.hex_counters.get("guest_bytes")?;
                    let host = *s.hex_counters.get("host_bytes")?;
                    (guest > 0).then_some(host as f64 / guest as f64)
                })
                .collect(),
        );
        let rss = stats::median(
            samples
                .iter()
                .map(|s| s.peak_rss_kib as f64 / 1024.)
                .collect(),
        );
        write!(
            out,
            "<td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            counter("compiled"),
            counter("grimoire_hits"),
            display(expansion),
            display(rss)
        )
        .unwrap();
    }
    out.push_str("</tbody></table></div><p>Warm runs. The last four columns show 100-tick medians. Code ratio divides published host bytes by the corresponding translated guest bytes, including repeated translations. Save checks cover selected simulation fields and CITY and INDY digests. Complete save files can differ.</p></section>");
    out
}

fn profile_section(d: &Dataset) -> String {
    let mut out = format!(
        "<section><div class='eyebrow'>Separate instrumented run · excluded from timings</div><h2>{}</h2><div class='scroll'><table><thead><tr><th>Workload</th><th>Translated</th><th>Dispatch</th><th>JIT / pack</th><th>Native EC</th><th>Total ticks</th><th>Frequency Hz</th><th>Host bytes</th><th>Guest bytes</th></tr></thead><tbody>",
        esc(&d.first().label)
    );
    for row in &d.rows {
        if !valid(row) {
            write!(
                out,
                "<tr><td>{}</td><td colspan='8'>Failed verification</td></tr>",
                esc(&row.workload)
            )
            .unwrap();
            continue;
        }
        let counters = &row.samples.last().unwrap().hex_counters;
        let get = |key: &str| counters.get(key).copied().unwrap_or(0);
        let ticks = ["t_exec", "t_dispatch", "t_compile", "t_ec"].map(get);
        let total = ticks.iter().sum::<u64>();
        write!(out, "<tr><td>{}</td>", title(&row.workload)).unwrap();
        for n in ticks {
            write!(
                out,
                "<td>{}</td>",
                pct((total > 0).then_some(100. * n as f64 / total as f64))
            )
            .unwrap();
        }
        write!(
            out,
            "<td>{total}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            get("cntfrq"),
            get("host_bytes"),
            get("guest_bytes")
        )
        .unwrap();
    }
    out.push_str("</tbody></table></div><p>CNTVCT_EL0 measures elapsed virtual counter ticks summed across threads. These differ from CPU cycles. EC includes waits until re-entry. The initial file integrity pass precedes dispatch. These shares describe HEX only.</p><details><summary>Profile evidence</summary><pre>");
    for row in &d.rows {
        writeln!(out, "{}", esc(&serde_json::to_string(row).unwrap())).unwrap();
    }
    out.push_str("</pre></details></section>");
    out
}

fn render(data: &[Dataset]) -> Result<String> {
    let first = data.first().context("no input files")?;
    for (i, d) in data.iter().enumerate() {
        for earlier in &data[..i] {
            earlier.compatible(d)?;
        }
    }
    let mut s = include_str!("dashboard.html").replace("@MODE@", banner(first));
    let (census, regular): (Vec<_>, Vec<_>) = data.iter().partition(|d| {
        d.rows
            .iter()
            .flat_map(|r| &r.samples)
            .any(|s| s.hex_counters.get("hot") == Some(&1))
    });
    let (profiles, timed): (Vec<_>, Vec<_>) = regular.into_iter().partition(|d| profiled(d));
    s.push_str(&rune::overview(&timed));
    for d in census {
        s.push_str(&rune::census(d));
    }
    if timed.len() > 1
        && timed
            .iter()
            .any(|d| d.rows.iter().any(|r| r.ticks_100_only))
    {
        if first.first().build.mode == "diagnostic-qemu" {
            s.push_str("<p>QEMU-hosted diagnostic</p>");
        }
        s.push_str(&ablation(&timed));
    }
    for d in profiles {
        s.push_str(&profile_section(d));
    }
    let data = &timed;
    for d in data.iter().rev() {
        s.push_str(&section(d));
    }
    let mut trends = String::new();
    for k in data
        .iter()
        .flat_map(|d| d.groups.keys())
        .filter(|k| k.engine == "hex")
        .collect::<BTreeSet<_>>()
    {
        trends.push_str(&trend(data, k));
    }
    if !trends.is_empty() {
        write!(
            s,
            "<h2>HEX across runs</h2><div class='grid'>{trends}</div>"
        )
        .unwrap();
    }
    s.push_str("</main></body></html>");
    Ok(s)
}
fn read_results(input: &str) -> Result<String> {
    let path = if Path::new(input).is_file() {
        PathBuf::from(input)
    } else {
        PathBuf::from(format!("results/{input}.jsonl"))
    };
    fs::read_to_string(&path).with_context(|| path.display().to_string())
}
fn schema_two(raw: &str) -> Result<bool> {
    let first: serde_json::Value =
        serde_json::from_str(raw.lines().next().context("empty dataset")?)?;
    Ok(first["schema"] == 2)
}
fn parse_trials(raw: &str) -> Result<Vec<experiment::Trial>> {
    raw.lines()
        .map(|line| Ok(serde_json::from_str(line)?))
        .collect()
}
pub fn html(inputs: &[String], path: &Path) -> Result<()> {
    let mut trials = vec![];
    let mut data = vec![];
    for input in inputs {
        let raw = read_results(input)?;
        if schema_two(&raw)? {
            trials.extend(parse_trials(&raw)?);
        } else {
            data.push(Dataset::parse(&raw)?);
        }
    }
    data.sort_by_key(|d| d.first().unix_s);
    let html = if trials.is_empty() {
        render(&data)?
    } else {
        let mut html = lab::render(&trials)?;
        for archive in data {
            let extra = format!(
                "<section><b>Legacy archive · {}</b>{}</section>",
                banner(&archive),
                section(&archive)
            );
            html.insert_str(html.rfind("</main>").unwrap(), &extra);
        }
        html
    };
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(path, html)?;
    println!("Wrote {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(e: &str, time: f64) -> Row {
        Row {
            schema: 1,
            ticks_100_only: false,
            label: "sample <script>".into(),
            unix_s: 1,
            build: Build {
                mode: "diagnostic-qemu".into(),
                host: "x86_64".into(),
                wine: "Hangover".into(),
                wine_sha256: "1".repeat(64),
                ntdll_sha256: "2".repeat(64),
                qemu_sha256: Some("3".repeat(64)),
                hex_git: "a".repeat(40),
                compiler: "clang".into(),
                config_sha256: "b".repeat(64),
            },
            engine: e.into(),
            hex_env: BTreeMap::new(),
            dll_sha256: Some(if e == "fex" {
                FEX.into()
            } else {
                "d".repeat(64)
            }),
            workload: "micro".into(),
            exe_sha256: "c".repeat(64),
            iteration: 1,
            position: 0,
            seed: 1,
            cache: "warm".into(),
            probe: Some(dll(e).into()),
            samples: vec![Sample {
                wall_s: time,
                user_s: time,
                peak_rss_kib: 1000,
                exit_code: Some(0),
                checksum: Some(CHECKSUM.into()),
                ..Default::default()
            }],
            startup_s: None,
            ticks_per_s: None,
            failure: None,
        }
    }
    fn dataset(rows: &[Row]) -> Result<Dataset> {
        Dataset::parse(
            &rows
                .iter()
                .map(|r| serde_json::to_string(r).unwrap())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
    #[test]
    fn single_simulation_is_explicit_and_validated() {
        let mut r: Row = include_str!("../results/stage2-baseline.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Row>(line).unwrap())
            .find(|r| r.engine == "hex" && r.workload == "openttd")
            .unwrap();
        r.samples.remove(0);
        assert!(!valid(&r));
        r.ticks_100_only = true;
        assert!(valid(&r));
        let d = dataset(std::slice::from_ref(&r)).unwrap();
        let group = d.groups.values().next().unwrap();
        assert_eq!(group.rate, None);
        assert_eq!(group.short, None);
        r.samples[0].hex_counters.insert("engine".into(), 2);
        assert!(!valid(&r));
        r.samples[0]
            .hex_counters
            .insert("save_matches_stage2".into(), 1);
        assert!(valid(&r));
        r.samples[0].save.as_mut().unwrap().indy_sha256.clear();
        assert!(!valid(&r));
    }

    #[test]
    fn profile_is_never_a_timing_series() {
        let mut r = example("hex", 2.);
        r.samples[0].hex_counters.insert("profile".into(), 1);
        let h = render(&[dataset(&[r]).unwrap()]).unwrap();
        assert!(h.contains("excluded from timings"));
        assert!(!h.contains("HEX history"));
    }

    #[test]
    fn jsonl_schema_and_failure_retention() {
        let mut r = example("hex", 1.);
        assert!(dataset(&[r.clone(), r.clone()]).is_err());
        r.schema = 2;
        assert!(dataset(&[r.clone()]).is_err());
        r.schema = 1;
        r.failure = Some("timeout".into());
        r.samples.clear();
        let d = dataset(&[r]).unwrap();
        assert_eq!(d.rows.len(), 1);
        assert!(d.groups.values().next().unwrap().score_time().is_none());
        assert!(Dataset::parse("{}").is_err());
    }
    #[test]
    fn rejects_mislabelled_translator_or_missing_resource_data() {
        let mut r = example("hex", 1.);
        assert!(valid(&r));
        r.dll_sha256 = Some(FEX.into());
        assert!(!valid(&r));
        r.dll_sha256 = Some(BOX.into());
        assert!(!valid(&r));
        r = example("fex", 1.);
        r.samples[0].user_s = 0.;
        assert!(!valid(&r));
        let h = render(&[dataset(&[example("fex", 1.)]).unwrap()]).unwrap();
        assert!(!h.contains("HEX across runs"));
    }
    #[test]
    fn regression_direction_and_normalisation() {
        let a = dataset(&[example("hex", 2.), example("fex", 1.)]).unwrap();
        let b = dataset(&[example("hex", 1.5), example("fex", 1.)]).unwrap();
        let table = comparison(&a, &b).unwrap();
        assert!(table.contains("🟢 -25.00%") && table.contains("66.7%"));
        assert!(comparison(&b, &a).unwrap().contains("🔴 +33.33%"));
        let mut failed = example("hex", 0.1);
        failed.samples[0].checksum = None;
        let c = dataset(&[failed, example("fex", 1.)]).unwrap();
        assert!(c.score(&Key::from(&c.rows[0])).is_none());
        assert!(comparison(&a, &c).unwrap().contains("FAIL 0/1"));
    }
    #[test]
    fn native_reference_can_be_beaten_in_legacy_reports() {
        let mut native = example("hex", 2.);
        native.engine = "native".into();
        native.dll_sha256 = None;
        native.probe = Some(NATIVE.into());
        native.exe_sha256 = "a".repeat(64);
        let d = dataset(&[native, example("hex", 1.), example("fex", 1.5)]).unwrap();
        let table = comparison(&d, &d).unwrap();
        let html = render(&[d]).unwrap();
        for token in ["% of Native ARM64", "% of FEX", "200.0%", "150.0%"] {
            assert!(table.contains(token) && html.contains(token), "{token}");
        }
    }
    #[test]
    fn rejects_mixed_environments() {
        let r = example("hex", 1.);
        let a = dataset(std::slice::from_ref(&r)).unwrap();
        let mut other = r.clone();
        other.build.mode = "native-arm64".into();
        other.build.qemu_sha256 = None;
        assert!(comparison(&a, &dataset(&[other]).unwrap()).is_err());
        let mut changed = r;
        changed.exe_sha256 = "1".repeat(64);
        assert!(comparison(&a, &dataset(&[changed]).unwrap()).is_err());
    }
    #[test]
    fn dashboard_escapes_content_and_embeds_history() {
        let a = dataset(&[example("hex", 2.), example("fex", 1.)]).unwrap();
        let b = dataset(&[example("hex", 1.5), example("fex", 1.)]).unwrap();
        let h = render(&[a, b]).unwrap();
        assert!(
            h.contains("QEMU DIAGNOSTIC")
                && h.contains("50.0%")
                && h.contains("<polyline")
                && h.contains("&lt;script&gt;")
        );
        assert!(!h.contains("<script") && !h.contains(" src=") && !h.contains(" href="));
    }
}
