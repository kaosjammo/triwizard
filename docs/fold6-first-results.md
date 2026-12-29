# Galaxy Z Fold 6 · first direct Wine probes

**28 December 2026 · Partial device qualification.** Six of ten untimed microbenchmark probes passed on the physical Samsung SM-F956B (SM8650, Android 17). USB ADB disconnected during the seventh probe. No timed samples were returned. There is no four-way ranking, gameplay throughput or measured bottleneck yet.

[Probe dashboard](../reports/fold6-bottleneck.html) · [Raw interrupted smoke run](../results/fold6-smoke.jsonl) · [Android lab guide](android-lab.md)

## What ran

The controller selected only `galaxy-z-fold6` (Samsung SM-F956B). The shell reported UID 2000. Hangover Wine 12.0-rc3 ran via the ARM64 glibc loader with `--preload`. The command used `--android-direct-only`, so the controller could never retry with PRoot. The device runner used no root, ptrace or QEMU. The x86-64 controller uses QEMU for its local Wine version check during deployment.

The final incremental deploy transferred one updated shim. Before starting, the controller checked all 2,779 files against manifest `88d1d41ec7328a34ee75ad8ffc2e3a3faefaf0344f3b7a0f2c2968d1060025e2`. The shim SHA-256 was `a02394f21f8a5420cf43423ffd080c439c410ca82573eea2de62a83525cae021`.

Each completed probe returned exit code 0 and `TRIWIZARD aba8e2f9`. The controller required the actual workload and the expected set of translator DLLs in each `+loaddll` trace. The JSONL records each trace digest, with the same probe repeated across its engine's four scheduled rows. Deduplicate by engine before counting. All 40 rows have empty timed sample arrays.

| Probe | Translator in trace | Peak PSS MiB | Peak RSS MiB | Hottest CPU/SoC °C | Battery °C | CPU 7 MHz |
|---|---|---:|---:|---:|---:|---:|
| Native ARM64 | None | 161.735 | 186.648 | 67.6 | 32.3 | 672–2,304 |
| HEX Stage 2 | hex.dll | 161.849 | 186.840 | 66.6 | 32.3–32.6 | 672–3,340.8 |
| HEX Stage 3A | hex.dll | 161.911 | 187.168 | 69.2 | 32.6–32.8 | 672–3,340.8 |
| HEX v2 | hex.dll | 161.775 | 187.121 | 67.0 | 33.0 | 672–3,340.8 |
| HEX v2, barriers disabled (unsafe) | hex.dll | 162.249 | 187.633 | 75.1 | 33.2–33.5 | 672–3,244.8 |
| FEX, TSO requested on | libarm64ecfex.dll | 161.825 | 186.949 | 70.1 | 33.5–33.7 | 672–3,110.4 |

These readings include prefix creation, Wine services, tracing and helper shutdown. Memory peaks come from complete process-tree snapshots. RSS can count shared pages repeatedly. Across the six probes, sampled CPU frequencies were 672–2,265.6 MHz on CPUs 0–1, 614.4–3,148.8 on CPUs 2–4, 499.2–2,956.8 on CPUs 5–6 and 672–3,340.8 on CPU 7. These are cluster readings. They cannot tell us which core ran the workload. USB charging prevents a useful battery energy estimate.

## Where measurement stopped

ADB exited with status 255 during FEX with TSO requested off. The device then disappeared from enumeration. Box64EC, HEX v2 profile and HEX v2 hot had no launch receipts. None of these four results establishes an engine failure. The controller also lost the connection needed to release the device lock.

The CPU suite checksum `50cd7709` and OpenTTD 16.0 exit saves remain unverified on this phone. The official ARM64 executable was deployed. No phone save reached the 5,000-tick comparison against SHA-256 `255f677161d63a7c6f57fa7b7fbceabc8fede6e63341d632c51f7a18e756995d`. The three-iteration matrix and sustained test remain unrun.

## What the evidence supports

The Stage 3A and v2 probes reported engine values 1 and 2 respectively. The unsafe diagnostic changed `diag_no_barriers` from 0 to 1 and preserved this microbenchmark checksum. Removing barriers can violate x86 memory ordering. The checksum does not establish correctness under concurrency. FEX's environment records a requested TSO setting. The load trace alone cannot establish the memory ordering in effect.

The v2 probe log reported `host_arm64_features=lse,lrcpc,crc32,dp,crypto,jscvt,lse2`. The smoke controller retained numeric counters only. The updated parser retains the feature string and requires a complete timer profile. No physical `cntvct_el0` breakdown was collected. A comparison of paired gameplay rates could estimate the whole-program effect of removing barriers. It could not isolate the latency of one DMB ISH on the Cortex-X4 without controlling core placement, frequency and other execution differences.

## Reproduction

Check that the disconnected run has stopped before removing an abandoned empty lock as described in the [lab guide](android-lab.md). Preserve the original smoke receipts and use a fresh label.

```sh
TW=./target/release/triwizard
"$TW" deploy --device galaxy-z-fold6 --include-stage2
"$TW" run --device galaxy-z-fold6 --android-direct-only --suite bottleneck --iterations 1 \
  --cooldown-temp-c 36.0 --cooldown-timeout-s 90 --label fold6-smoke-retry
"$TW" run --device galaxy-z-fold6 --android-direct-only --suite bottleneck --iterations 3 \
  --cooldown-temp-c 36.0 --cooldown-timeout-s 90 --label fold6-bottleneck
```

The current dashboard is reproducible with `./target/release/triwizard report --input fold6-smoke --output reports/fold6-bottleneck.html`.
