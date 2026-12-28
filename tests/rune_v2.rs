//! Raw receipts must establish the ablation independently of the report.
use serde_json::Value;
use std::collections::BTreeSet;

fn read(label: &str) -> Vec<Value> {
    std::fs::read_to_string(format!("results/{label}.jsonl"))
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

#[test]
fn one_binary_verified_switches_and_two_unscored_runs() {
    let archive = read("stage2-baseline");
    let mut binaries = BTreeSet::new();
    for (name, bits) in [
        ("persist", [0, 0, 0, 0, 64, 0, 0]),
        ("chain", [1, 0, 0, 0, 64, 0, 0]),
        ("ibc", [1, 1, 0, 0, 64, 0, 0]),
        ("deadflags", [1, 1, 1, 0, 64, 0, 0]),
        ("full", [1, 1, 1, 1, 64, 0, 0]),
        ("bounded16", [1, 1, 1, 1, 16, 0, 0]),
        ("profile", [1, 1, 1, 1, 64, 1, 0]),
        ("hot", [1, 1, 1, 1, 64, 0, 1]),
    ] {
        let label = format!("rune-v2-final-{name}");
        let rows = read(&label);
        let mut seen = BTreeSet::new();
        let n = if name == "profile" || name == "hot" {
            1
        } else {
            3
        };
        assert_eq!(rows.len(), 2 * n);
        for r in &rows {
            let w = r["workload"].as_str().unwrap();
            let i = r["iteration"].as_u64().unwrap() as usize;
            assert!((1..=n).contains(&i) && seen.insert((w, i)));
            let reference = archive
                .iter()
                .find(|a| a["engine"] == "hex" && a["workload"] == w)
                .unwrap();
            assert_eq!(r["label"], label);
            assert_eq!(
                r["ticks_100_only"].as_bool().unwrap_or(false),
                w == "openttd"
            );
            assert_eq!(
                r["build"]["hex_git"],
                "c21c33f63f34e494f80826fd1ce0a0fc21040389"
            );
            assert_eq!(r["cache"], "warm");
            assert_eq!(r["engine"], "hex");
            assert_eq!(r["probe"], "hex.dll");
            assert_eq!(r["seed"], 12345);
            for key in [
                "host",
                "wine_sha256",
                "ntdll_sha256",
                "qemu_sha256",
                "config_sha256",
                "compiler",
                "mode",
            ] {
                assert_eq!(r["build"][key], reference["build"][key]);
            }
            assert_eq!(r["exe_sha256"], reference["exe_sha256"]);
            binaries.insert(r["dll_sha256"].as_str().unwrap().to_string());
            assert!(r["failure"].is_null());
            assert_eq!(r["samples"].as_array().unwrap().len(), 1);
            let s = &r["samples"][0];
            assert_eq!(s["exit_code"], 0);
            assert!(s["failure"].is_null() && s["wall_s"].as_f64().unwrap() > 0.);
            let c = &s["hex_counters"];
            assert_eq!(c["engine"], 2);
            assert_eq!(c["regpin"], 1);
            assert_eq!(c["grimoire_hits"], 0);
            for (key, v) in [
                "chain",
                "ibc",
                "deadflags",
                "trace",
                "cache_mb",
                "profile",
                "hot",
            ]
            .into_iter()
            .zip(bits)
            {
                assert_eq!(c[key], v, "{name} {key}")
            }
            assert_eq!(c["chains_patched"].as_u64().unwrap() > 0, bits[0] == 1);
            for key in [
                "hot90_bytes",
                "hot90_blocks",
                "hot_visits",
                "hot_translations",
            ] {
                assert_eq!(c[key].as_u64().unwrap_or(0) > 0, name == "hot");
            }
            for key in ["t_exec", "t_dispatch", "t_compile", "t_ec", "cntfrq"] {
                assert_eq!(c[key].as_u64().unwrap_or(0) > 0, name == "profile");
            }
            if w == "openttd" {
                assert_eq!(s["ticks"], 100);
                assert_eq!(s["save"], reference["samples"][1]["save"]);
                assert_eq!(c["save_matches_stage2"], 1);
                assert_eq!(s["save_sha256"].as_str().unwrap().len(), 64);
                if name == "bounded16" {
                    assert!(c["ward_reclaimed_slabs"].as_u64().unwrap() > 0);
                    assert!(c["curse_reclaimed_blocks"].as_u64().unwrap() > 0);
                }
            } else {
                assert_eq!(s["checksum"], "TRIWIZARD aba8e2f9")
            }
        }
    }
    assert_eq!(
        binaries,
        BTreeSet::from([
            "417886560869cf1758bd5a19d6d932b5d1df5d4cff7b704e6c0423a730e6d530".to_owned()
        ])
    )
}

#[test]
fn dashboard_orders_controls_and_excludes_instrumented_trials() {
    let path = std::env::temp_dir().join(format!("rune-v2-report-{}.html", std::process::id()));
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_triwizard"))
        .args([
            "report",
            "--format",
            "html",
            "--input",
            "stage2-baseline",
            "stage3-trace",
            "rune-v2-final-full",
            "rune-v2-final-chain",
            "rune-v2-final-profile",
            "rune-v2-final-bounded16",
            "rune-v2-final-persist",
            "rune-v2-final-deadflags",
            "rune-v2-final-hot",
            "rune-v2-final-ibc",
            "--output",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let html = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let first = html.split_once("</section>").unwrap().0;
    assert_eq!(first.matches("class='timing ").count(), 20);
    assert_eq!(first.matches("<td>3/3</td>").count(), 6);
    let mut chart = first;
    for label in [
        "Stage 2",
        "FEX",
        "Box64EC",
        "Stage 3A + TRACE",
        "v2-persist",
        "v2-chain",
        "v2-ibc",
        "v2-deadflags",
        "v2-full",
        "v2-bounded16",
    ] {
        chart = chart
            .split_once(&format!("<span>{label}</span>"))
            .unwrap()
            .1;
    }
    let runtime = html
        .split_once("Runtime ablation")
        .unwrap()
        .1
        .split_once("</section>")
        .unwrap()
        .0;
    assert!(!runtime.contains("final-hot") && !runtime.contains("final-profile"));
    assert!(html.contains("Code covering 90% of entries"));
    assert!(html.contains("CNTVCT_EL0 measures elapsed virtual counter ticks"));
}
