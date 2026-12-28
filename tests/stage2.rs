// Audit the checked-in diagnostic without needing Wine or the HEX tree.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

const LABEL: &str = "stage2-baseline";
const ENGINES: [&str; 3] = ["hex", "fex", "box64ec"];

#[test]
fn archived_trial_matrix_is_complete() {
    let file = std::fs::read_to_string(format!("results/{LABEL}.jsonl")).unwrap();
    let rows: Vec<Value> = file
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let mut seen = BTreeSet::new();
    let mut positions = BTreeSet::new();
    let mut states = BTreeMap::new();
    let mut binaries = BTreeMap::new();
    let mut launches = 0;
    assert_eq!(rows.len(), 39);
    for r in &rows {
        assert_eq!(r["schema"], 1);
        assert_eq!(r["label"], LABEL);
        assert_eq!(r["build"], rows[0]["build"]);
        assert_eq!(r["build"]["mode"], "diagnostic-qemu");
        assert_eq!(r["seed"], 12345);
        assert_eq!(r["cache"], "warm");
        let engine = r["engine"].as_str().unwrap();
        assert!(ENGINES.contains(&engine));
        let w = r["workload"].as_str().unwrap();
        let iteration = r["iteration"].as_u64().unwrap();
        let position = r["position"].as_u64().unwrap();
        let n = match w {
            "micro" => 10,
            "openttd" => 3,
            _ => panic!("unexpected workload"),
        };
        assert!((1..=n).contains(&iteration) && position < 3);
        assert!(seen.insert((w, iteration, engine)));
        assert!(positions.insert((w, iteration, position)));
        assert_eq!(
            *binaries.entry(w).or_insert(&r["exe_sha256"]),
            &r["exe_sha256"]
        );
        let samples = r["samples"].as_array().unwrap();
        if !r["failure"].is_null() {
            // Incompatibilities must stay visible. Never count a failed run as evidence.
            assert!(!r["failure"].as_str().unwrap().is_empty());
            continue;
        }
        assert_eq!(samples.len(), if w == "micro" { 1 } else { 2 });
        for s in samples {
            launches += 1;
            assert_eq!(s["exit_code"], 0);
            assert!(s["failure"].is_null());
            assert!(s["user_s"].as_f64().unwrap() > 0. && s["peak_rss_kib"].as_u64().unwrap() > 0);
            if engine == "hex" {
                assert!(s["hex_counters"]["instructions"].as_u64().unwrap() > 0);
            }
            if w == "micro" {
                assert_eq!(s["checksum"], "TRIWIZARD aba8e2f9");
            } else {
                let t = s["ticks"].as_u64().unwrap();
                assert_eq!(s["save"]["ticks"], 1280 + t);
                assert_eq!(*states.entry(t).or_insert(&s["save"]), &s["save"]);
            }
        }
    }
    assert_eq!(states.len(), 2);
    assert_eq!(launches, 48);
}

#[test]
fn archived_baseline_compares_without_drift() {
    let output = Command::new(env!("CARGO_BIN_EXE_triwizard"))
        .args([
            "compare",
            "--baseline",
            LABEL,
            "--candidate",
            "results/stage2-baseline.jsonl",
        ])
        .output()
        .unwrap();
    let table = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{table}");
    assert_eq!(table.matches("+0.00%").count(), 6);
    assert!(table.contains("QEMU DIAGNOSTIC"));
}
