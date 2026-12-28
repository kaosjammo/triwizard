// No real ADB or device. Exercise the public CLI across two independent
// transports, including probe fallback and a preserved process failure.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, os::unix::fs::PermissionsExt, process::Command};
#[test]
fn parallel_devices_and_failed_probe_receipts() {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!(".cache/adb-test-{}", std::process::id()));
    let cache = root.join(".cache/android-tools");
    fs::create_dir_all(&cache).unwrap();
    fs::create_dir_all(root.join("fixtures/openttd")).unwrap();
    fs::copy(
        "fixtures/openttd/busy-network.sav",
        root.join("fixtures/openttd/busy-network.sav"),
    )
    .unwrap();
    let archived: Value = serde_json::from_str(
        include_str!("../results/lab-cpu.jsonl")
            .lines()
            .nth(1)
            .unwrap(),
    )
    .unwrap();
    let manifest = format!(
        "{:x}  bin/triwizard-device-run.sh\n{}  engines/libarm64ecfex.dll\n{}  work/bench_suite.exe\n{}  work/microbench-arm64.exe\n{}  work/bench_suite-arm64.exe\n",
        Sha256::digest(include_bytes!("../scripts/android-device-runner.sh")),
        archived["dll_sha256"].as_str().unwrap(),
        archived["exe_sha256"].as_str().unwrap(),
        "1".repeat(64),
        "2".repeat(64)
    );
    let key = format!("{:x}", Sha256::digest(&manifest));
    fs::write(cache.join(format!("{key}.manifest")), manifest).unwrap();
    fs::write(
        cache.join(format!("{key}.build")),
        archived["build"].to_string(),
    )
    .unwrap();
    let adb = root.join("adb");
    fs::write(&adb,r#"#!/bin/bash
set -eu
if [[ $1 = devices ]]; then
    printf 'phone device usb:1-2\n10.0.0.1:5555 device\nemulator-5554 device\n'
    exit
fi
[[ $1 == -s && $3 == shell && $4 == -T ]]
case "$5" in
    'set -- info'*)
        if [[ $2 == emulator* ]]; then echo ro.product.cpu.abi=x86_64; exit; fi
        printf 'machine=aarch64\nro.product.cpu.abi=arm64-v8a\nmanifest=%s\n' "$KEY" ;;
    *'mkdir .lock'*|*'rmdir triwizard/.lock'*) exit 0 ;;
    *'sh bin/triwizard-device-run.sh run '*)
        if [[ $2 == phone && $5 == *android-direct* ]]; then
            printf '0.050 126\nTW-OUTPUT\nTW-LOG\nloader blocked\n'
        elif [[ $5 == *'run native '* ]]; then
            case "$5" in
                *' probe 0 360 1') printf '2.0 0\nTW-OUTPUT\nTRIWIZARD aba8e2f9\nTW-LOG\n0024:trace:loaddll:build_module Loaded L"microbench.exe" at 00: native\n' ;;
                *' cpu 0 360 1') printf '1.0 0\nTW-OUTPUT\nTRIWIZARD 50cd7709\nTW-LOG\n0024:trace:loaddll:build_module Loaded L"bench_suite.exe" at 00: native\n' ;;
                *' cpu 0 360 0') printf '1.5 0\nTW-OUTPUT\nTRIWIZARD 50cd7709\nTW-LOG\n' ;;
                *) exit 90 ;;
            esac
        elif [[ $5 == *' probe '* ]]; then
            printf '2.0 0\nTW-OUTPUT\nTRIWIZARD aba8e2f9\nTW-LOG\n0024:trace:loaddll:build_module Loaded L"libarm64ecfex.dll" at 00: builtin\n0024:trace:loaddll:build_module Loaded L"microbench.exe" at 00: native\n'
        elif [[ $2 == phone ]]; then
            printf '1.0 29\nTW-OUTPUT\nTW-LOG\nexample failure\n'
        else
            printf '1.0 0\nUP 10\nUSB powered: true\nTW-OUTPUT\nTRIWIZARD 50cd7709\nTW-LOG\n'
        fi ;;
    *'sense') echo 'temperature: 310' ;;
    *) exit 88 ;;
esac
"#).unwrap();
    fs::set_permissions(adb, fs::Permissions::from_mode(0o755)).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_triwizard"))
        .current_dir(&root)
        .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
        .env("KEY", &key)
        .args([
            "run",
            "--device",
            "all",
            "--parallel-devices",
            "--engines",
            "native,fex",
            "--suite",
            "cpu",
            "--iterations",
            "1",
            "--label",
            "mock",
        ])
        .output()
        .unwrap();
    assert!(!o.status.success());
    let raw = fs::read_to_string(root.join("results/mock.jsonl")).unwrap();
    let rows: Vec<Value> = raw
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 4, "{}", String::from_utf8_lossy(&o.stderr));
    let native: Vec<_> = rows.iter().filter(|r| r["engine"] == "native").collect();
    assert_eq!(native.len(), 2);
    for r in native {
        assert!(r["failure"].is_null(), "{r}");
        assert_eq!(r["runtime"], "native-arm64-wine");
        assert!(r["dll_sha256"].is_null());
        assert_eq!(r["exe_sha256"], "2".repeat(64));
        assert_eq!(r["x64_exe_sha256"], archived["exe_sha256"]);
        assert_eq!(r["workload_probes"][0]["wall_s"], 1.0);
        assert_eq!(r["samples"][0]["wall_s"], 1.5);
        assert_eq!(
            r["exec_mode"],
            if r["hardware"]["transport"] == "usb" {
                "android-proot"
            } else {
                "android-direct"
            }
        );
    }
    let rows: Vec<_> = rows.iter().filter(|r| r["engine"] == "fex").collect();
    let usb = rows
        .iter()
        .find(|r| r["hardware"]["transport"] == "usb")
        .unwrap();
    assert_eq!(usb["samples"][0]["exit_code"], 29);
    assert!(usb["failure"].as_str().unwrap().contains("example failure"));
    assert_eq!(usb["exec_mode"], "android-proot");
    assert!(
        usb["probe_sample"]["direct_failure"]
            .as_str()
            .unwrap()
            .contains("126")
    );
    let wifi = rows
        .iter()
        .find(|r| r["hardware"]["transport"] == "wifi")
        .unwrap();
    assert_eq!(wifi["exec_mode"], "android-direct");
    assert!(wifi["failure"].is_null());
    let direct = Command::new(env!("CARGO_BIN_EXE_triwizard"))
        .current_dir(&root)
        .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
        .env("KEY", &key)
        .args([
            "run",
            "--device",
            "phone",
            "--android-direct-only",
            "--engines",
            "native",
            "--suite",
            "cpu",
            "--iterations",
            "1",
            "--label",
            "direct",
        ])
        .output()
        .unwrap();
    assert!(!direct.status.success());
    let row: Value =
        serde_json::from_str(&fs::read_to_string(root.join("results/direct.jsonl")).unwrap())
            .unwrap();
    assert_eq!(row["exec_mode"], "android-direct");
    assert_eq!(row["probe_sample"]["exit_code"], 126);
    assert!(row["samples"].as_array().unwrap().is_empty());
    fs::remove_dir_all(root).unwrap();
}
