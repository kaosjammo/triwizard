// Validate the archived matrix without invoking a guest or reading its sources.
use serde_json::Value;
use std::collections::BTreeSet;

fn read(label: &str) -> Vec<Value> {
    std::fs::read_to_string(format!("results/{label}.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn ablation_has_one_candidate_and_correct_effective_controls() {
    let baseline = read("stage2-baseline");
    let reference = |w: &str| {
        baseline
            .iter()
            .find(|r| r["engine"] == "hex" && r["workload"] == w)
            .unwrap()
    };
    let state = &reference("openttd")["samples"][1]["save"];
    let mut binaries = BTreeSet::new();
    for (label, bits) in [
        ("chain", [1, 0, 0, 0, 0, 64, 0]),
        ("ibc", [0, 1, 0, 0, 0, 64, 0]),
        ("deadflags", [0, 0, 1, 0, 0, 64, 0]),
        ("regpin", [0, 0, 0, 1, 0, 64, 0]),
        ("core", [1, 1, 1, 1, 0, 64, 0]),
        ("trace", [1, 1, 1, 1, 1, 64, 0]),
        ("bounded", [1, 1, 1, 1, 1, 16, 0]),
        ("magic", [1, 1, 1, 1, 1, 16, 0]),
        ("profile", [1, 1, 1, 1, 1, 16, 1]),
    ] {
        let name = format!("stage3-{label}");
        let rows = read(&name);
        let mut seen = BTreeSet::new();
        assert_eq!(rows.len(), if label == "profile" { 2 } else { 13 });
        for r in &rows {
            let w = r["workload"].as_str().unwrap();
            let n = match (w, label) {
                ("openttd" | "micro", "profile") => 1,
                ("openttd", _) => 3,
                ("micro", _) => 10,
                _ => panic!("unknown workload"),
            };
            let i = r["iteration"].as_u64().unwrap();
            assert!((1..=n).contains(&i) && seen.insert((w, i)));
            assert_eq!(r["label"], name);
            assert_eq!(r["engine"], "hex");
            assert_eq!(r["cache"], "warm");
            assert_eq!(r["probe"], "hex.dll");
            assert_eq!(r["seed"], 12345);
            assert_eq!(r["exe_sha256"], reference(w)["exe_sha256"]);
            assert_eq!(r["build"], reference(w)["build"]);
            assert_ne!(r["dll_sha256"], reference(w)["dll_sha256"]);
            binaries.insert(r["dll_sha256"].as_str().unwrap().to_string());
            assert!(r["failure"].is_null());
            assert_eq!(r["samples"].as_array().unwrap().len(), 1);
            let s = &r["samples"][0];
            assert_eq!(s["exit_code"], 0);
            assert!(s["failure"].is_null() && s["wall_s"].as_f64().unwrap() > 0.);
            let c = &s["hex_counters"];
            for (k, v) in [
                "chain",
                "ibc",
                "deadflags",
                "regpin",
                "trace",
                "cache_mb",
                "profile",
            ]
            .into_iter()
            .zip(bits)
            {
                assert_eq!(c[k], v, "{label} {k}");
            }
            for key in ["t_exec", "t_dispatch", "t_compile", "t_ec", "cntfrq"] {
                if label == "profile" {
                    assert!(c[key].as_u64().unwrap() > 0);
                } else {
                    assert!(c[key].is_null());
                }
            }
            for key in ["guest_bytes", "host_bytes", "dispatcher_returns"] {
                assert!(c[key].as_u64().unwrap() > 0);
            }
            assert_eq!(c["chains_patched"].as_u64().unwrap() > 0, bits[0] != 0);
            assert_eq!(c["l1_hits"].as_u64().unwrap() > 0, bits[1] != 0);
            assert_eq!(
                c["grimoire_hits"].as_u64().unwrap() > 0,
                w == "openttd" && matches!(label, "magic" | "profile")
            );
            if w == "openttd" {
                assert_eq!(r["ticks_100_only"], true);
                assert_eq!(s["ticks"], 100);
                assert_eq!(&s["save"], state);
                assert_eq!(s["save_sha256"].as_str().unwrap().len(), 64);
            } else {
                assert_eq!(s["checksum"], "TRIWIZARD aba8e2f9");
            }
        }
    }
    assert_eq!(binaries.len(), 1);
}
