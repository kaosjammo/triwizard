# TRIWIZARD

TRIWIZARD compares HEX, FEX and Box64EC against Native ARM64 on the same Hangover Wine 12.0-rc3 distribution. Translators run identical Windows x86-64 executables. The native reference runs equivalent Windows ARM64 builds. The runner, state checker and reports live in this repository. The mounted HEX checkout supplies read-only inputs.

**The [Stage 2 dashboard](reports/stage2-baseline.html) is a QEMU diagnostic.** Translation costs, instruction ordering and startup costs under QEMU can differ substantially from those on a Snapdragon device. The raw [JSONL](results/stage2-baseline.jsonl) and [load evidence](results/stage2-baseline.probes.txt) accompany it. See [feasibility](docs/feasibility.md) for the Box64EC build, required settings and outstanding device work.

## Unrooted Android lab

See the [operator guide](docs/android-lab.md) for USB and wireless ADB, incremental deployment, cooldowns, paired gameplay, sustained trials and the ten-lane Fold 6 diagnostic. The [four-engine diagnostic dashboard](reports/lab-qemu.html) uses real Win64 workloads under QEMU. [Six direct probes passed on a physical Galaxy Z Fold 6](docs/fold6-first-results.md). Timed Android trials remain unverified.

```sh
cargo build --release --locked
TW=./target/release/triwizard
"$TW" check
"$TW" devices --json
"$TW" deploy --device all --include-stage2
"$TW" run --device all --engines native,hex,fex,box64ec --suite micro --iterations 1 --label fold-smoke
"$TW" run --device all --suite bottleneck --iterations 1 --label fold-first
"$TW" report --input fold-smoke fold-first --output reports/fold-first.html
```

Use `--device SERIAL` to limit operations to one handset. The lab stores device files under `/data/local/tmp/triwizard/`. The new schema 2 suites use a pinned network with 56 transport vehicles and an independently checked CPU workload. Run `--suite startup,gameplay,cpu` without a device for a host diagnostic. The original schema 1 ablations and comparison commands remain available below.

## Native ARM64 reference

The default roster is `native,hex,fex,box64ec`. The lab uses HEX v2 for `hex`. The native lane selects no emulator DLL and records `native-arm64-wine` separately from the host or Android execution mode. The controller checks the ARM64 PE headers. Each untimed native Wine trace must show the selected executable and zero translator DLLs. Timed runs disable tracing.

Both CPU executables use the same C source, unsigned four-lane SIMD and LLVM-MinGW flags (`-O2 -nostdlib -Wl,-e,entry,--no-insert-timestamp -lkernel32`). The ARM64 compiler emits NEON and the x86-64 compiler emits SSE2. The expected checksums are `aba8e2f9` for micro and `50cd7709` for CPU. The official [OpenTTD 16.0 Windows ARM64 package](https://cdn.openttd.org/openttd-releases/16.0/openttd-16.0-windows-arm64.zip) supplies only the executable. Both ABIs use the same game data, OpenGFX, configuration, idle AI and network. See [provenance and hashes](docs/android-lab.md#native-arm64-provenance).

Reproduce the [four-engine QEMU diagnostic](results/lab-native-qemu.jsonl) with a fresh label. The [five native load traces](results/lab-native-probes/) cover both CPU binaries and all three simulation endpoints.

```sh
cargo build --release --locked
TW=./target/release/triwizard
"$TW" run --suite micro,startup,openttd-gameplay --ticks 5000 --iterations 1 \
  --engines native,hex,fex,box64ec --label replay-native
"$TW" report --input replay-native --output reports/replay-native.html
"$TW" compare --baseline lab-native-qemu --candidate replay-native
```

Both references are local to each run, workload, endpoint, cache state, device and execution mode. Relative throughput uses reference time divided by contestant time, or contestant rate divided by reference rate. Both percentages can exceed 100%. An unavailable reference leaves a dash. QEMU emulates ARM64 even for native code. The single warm iteration is a functional check only.

## Quick start

Run from the repository root on Linux with Rust stable supporting edition 2024 and let chains, GNU coreutils, Git, Bubblewrap with PID namespaces, and a prepared HEX input tree. Allow approximately 10 GiB per warm four-engine run or 18 GiB with cold trials. The private copies under `.cache/runs` may be removed after collecting evidence.

The default input tree is `/home/mike/projects/hex`. Supply another with `--hex-repo /path/to/hex`. It must contain the following files and their supporting directories.

| Path relative to HEX | Use |
| --- | --- |
| `.toolchain/arm64-sysroot` | Hangover Wine 12.0-rc3, loader, libraries and FEX |
| `.toolchain/bin/qemu-aarch64` | x86-64 diagnostic host only |
| `.toolchain/llvm-mingw/bin` | Host-compatible x86_64-w64-mingw32-clang, aarch64-w64-mingw32-clang and llvm-readobj |
| `target/hex-dll/hex.dll` | Candidate, replaceable with `--hex-dll /absolute/path/hex.dll` |
| `.cache/openttd` | OpenTTD 16.0 Win64, including OpenGFX 8.0 |

Install curl and unzip for the ARM64 OpenTTD fetch on first use. Fetch the pinned Box64EC upstream CI artefact with an authenticated GitHub CLI and unzip. A cached verified ZIP can be reused offline. The binary is excluded from Git.

```sh
scripts/fetch-box64ec.sh
cargo build --release --locked
cargo test --locked
TW=./target/release/triwizard
"$TW" check
"$TW" run --engines hex,fex,box64ec --suite micro,openttd \
  --iterations 3 --micro-iterations 10 --seed 12345 --label candidate
"$TW" compare --baseline stage2-baseline --candidate candidate
"$TW" report --format html --input results/stage2-baseline.jsonl results/candidate.jsonl \
  --output reports/history.html
```

Labels are write-once. A fresh label avoids overwriting evidence. The legacy combined suite (`micro,openttd`) with three iterations defaults to ten micro trials and three simulation pairs per engine. Otherwise `--iterations N` applies to every selected workload. An explicit `--micro-iterations N` always wins. For a short smoke test use `--suite micro --iterations 1`. The new `full` suite includes sustained runs of 15 minutes per engine per iteration by default. The default timeout is 360 seconds per process including server drain. Adjust with `--timeout`.

`check` verifies the Wine version and loader and NTDLL digests, inspects PE machine type and exports, checks pinned FEX, Box64EC and OpenTTD digests, and records the host, compiler, QEMU, repository HEAD and selected HEX digest. A custom HEX build is identified by its bytes. Repository HEAD alone does not establish which sources produced that DLL. Engine selection is verified live by `run`. If Box64EC is unavailable, `check` exits unsuccessfully and a three-engine run records failures for that lane. Explicitly select `--engines hex,fex` to run two.

## Reading a legacy trial

* A run snapshots the Wine tree and DLLs. The diagnostic launcher wraps the ARM64 Wine preloader and server with QEMU inside that copy. The outer filesystem is mounted read-only in each Bubblewrap namespace. Each engine has a separate writable home, prefix and temporary directory. The run never invokes the HEX project’s Wine scripts.
* A separate Win64 checksum probe uses `WINEDEBUG=+loaddll`. Translation requires the requested DLL and no other recognised emulator in the trace. Native requires the executable without any recognised emulator. Timed launches use `WINEDEBUG=-all`. The runner rechecks workload and installed DLL hashes, including after execution for the DLL. A failed probe blocks scoring and leaves a failure row for every scheduled trial.
* SplitMix64 drives a Fisher–Yates shuffle each iteration. The seed controls ordering. The simulation always uses map seed 12345. Timed workloads run sequentially. Warm trials retain their prefix and disk caches after the probe. With `--cold-and-warm`, a separate cold directory is rebuilt for each invocation, including each half of a simulation pair. Cold time includes Wine prefix initialisation. No host cache flush occurs.
* The microbenchmark performs two million iterations of unsigned arithmetic, data-dependent branching, indirect calls and SSE2. It builds with `-O2` and a timestamp-free PE header, using only kernel32 for output and process exit. A native x86-64 reference build with `cc -O2 workloads/microbench.c -o .cache/reference` produced `TRIWIZARD aba8e2f9`. Every translated run must print exactly that line and exit successfully.
* OpenTTD executes `-c C:\ttd\openttd.cfg -x -v null:ticks=N -s null -m null -b 32bpp-simple -G 12345 -g` at 10 then 100 ticks. The null driver internally switches to the null blitter. Sprite fonts avoid the headless font failure. The configuration requests an uncompressed exit save. Each old save is removed before launching. The Rust decoder walks the actual version-368 OTTN chunk boundaries and table headers. It checks both new saves against the same [reference states](docs/feasibility.md#save-validation).
* JSONL schema 1 uses one row per workload, engine, cache state and iteration. The `samples` array contains one micro launch or two simulation launches, with wall seconds, user and system CPU seconds, peak RSS in KiB, exit code, failure, available HEX counters and checksum or save evidence. A failed probe has no timed samples. A timeout normally returns 124. Missing resource measurements on failed launches are zero and excluded from statistics. Each completed row is flushed. Failure rows are retained and the command exits unsuccessfully if any trial failed.
* Wall timing starts immediately before Wine launch and ends at the main process exit. The in-namespace supervisor is a Linux child subreaper. It drains Wine helpers, then reads `getrusage(RUSAGE_CHILDREN)`. CPU includes helper shutdown, can exceed wall time and excludes the outer launcher. Peak RSS is the highest individual process high-water mark in the reaped tree. Summing process RSS would count shared pages repeatedly.
* The dashboard reports median, range, linearly interpolated IQR, MAD and a reproducible percentile interval from 2,000 bootstrap medians. Each relative score is 100 × median reference time (Native ARM64 or FEX) / median contestant time for micro or the 100-tick leg. Any failed row disqualifies its group. Comparisons reject differing environments or workloads. Green means lower wall time, red means higher. The command exits unsuccessfully for missing or failed candidate groups. No arbitrary slowdown threshold is imposed. OMEN is a separate suite and is marked UNRUN.
* Per pair, estimated ticks/s = 90 / (T100 − T10) and fixed cost = T10 − 10 × (T100 − T10) / 90. This intercept includes world creation, save and exit. Aggregation uses the median paired difference, retaining negative deltas, and median paired intercept. Non-positive slopes or negative intercepts are unresolved. Three noisy pairs support an exploratory estimate only. The report shows the number of positive differences alongside it.

## RUNE ablation

Run `scripts/stage3-ablation.sh <fresh-prefix>` after building the release DLL and TRIWIZARD. The script uses the existing Stage 2 archive as the historical reference and runs eight new HEX configurations sequentially, followed by one separate instrumented configuration. Set `HEX_ROOT` and `HEX_DLL` to select another prepared checkout or a frozen DLL. The OpenTTD pack must already exist under `.cache/grimoires` in that checkout.

The Stage 3A script uses the five `HEX_CHARM_*` switches, `HEX_CODE_CACHE_MB`, `HEX_GRIMOIRE` and `HEX_PROFILE`. The DLL must confirm requested numeric values in its counters. OpenTTD with a requested pack must report a positive hit count. The unmatched micro executable still pays the cost of opening the configured pack. A user-supplied pack contains executable machine code and must come from a trusted build.

The optional `--ticks-100-only` flag records one validated 100-tick save per simulation row, with `ticks_100_only: true`. The default still requires both saves. Single-leg trials have no paired startup or ticks-per-second estimate. Reports separate profile evidence from uninstrumented medians. Compare with the HEX rows of the archive when only HEX was rerun. The original three-engine archive remains unchanged.

## RUNE v2

The [v2 dashboard](reports/rune-v2-ablation.html) compares the archived Stage 2 three-engine run and Stage 3A with TRACE against six cumulative configurations of one v2 DLL. The first chart uses warm medians. The switch table reports changes against the previous configuration in dependency order. The timer profile and entry census have separate sections and do not contribute to timed medians.

Build HEX with `scripts/build-dll.sh`, then run these commands in TRIWIZARD. The optional `HEX_DLL` variable selects a frozen release DLL. Allow approximately 35 GiB for the private copies of Wine and the workloads.

```sh
cargo build --release --locked
scripts/rune-v2-ablation.sh my-v2
scripts/rune-v2-report.sh my-v2
```

The runner forwards `HEX_ENGINE` and the numeric controls `HEX_V2_CHAIN`, `HEX_V2_INLINE_IBC`, `HEX_V2_DEADFLAGS`, `HEX_V2_TRACE`, `HEX_V2_HOT`, `HEX_CODE_CACHE_MB` and `HEX_PROFILE`. The DLL must report the effective values, including engine 2 for v2. Leave these unset when measuring the original Stage 2 DLL, which predates the controls. The v2 runner verifies every 100-tick save against the preserved Stage 2 replay after excluding only the 32 hexadecimal bytes of DATE.id. It records that check in `save_matches_stage2` alongside the DLL counters. The complete raw file digest is retained.

The [HEX prototype report](../hex/docs/rune-v2-prototype.md) covers the register convention, controlled comparisons, OMEN, Wine and the limitations of the QEMU diagnostic.
