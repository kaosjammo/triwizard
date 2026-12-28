# Android benchmarking lab

The controller runs on Linux at the root of TRIWIZARD. The phone runs Hangover Wine 12.0-rc3 on ARM64 under the ordinary ADB shell account. **Physical device qualification is outstanding.** The checked-in [replays](../reports/lab-qemu.html) are QEMU diagnostics.

## First connection

Enable USB debugging and authorise this computer once on the phone. Start with one authorised device. Use a specific serial in place of `all` if other phones are attached. Avoid connecting the same handset through both USB and Wi-Fi at once. A device lock prevents concurrent use of the same directory.

Use the [prepared HEX inputs](../README.md#quick-start), Rust stable, Android platform tools, clang, LLD, readelf, GNU tar, bsdtar, curl and sha256sum. The controller reads HEX and copies only the benchmark inputs. Supply a frozen HEX build with `deploy --hex-dll /absolute/path/to/hex.dll`. The optional Stage 2 archive is `.cache/hex.dll` with SHA-256 `227f730d69d6a5e7136abc3d8f9c2f49244a80ceff8cb81f5db68efb5ba3d72a`. The bottleneck suite needs that archive.

```sh
cd /home/mike/projects/triwizard
cargo build --release --locked
TW=./target/release/triwizard
"$TW" check
"$TW" devices --json
"$TW" deploy --device all --include-stage2
"$TW" run --device all --suite micro --iterations 1 --label fold-smoke
"$TW" run --device all --suite bottleneck --iterations 1 --label fold-first
"$TW" report --input fold-smoke fold-first --output reports/fold-first.html
```

Each label creates a new JSONL file under `results/`. Omit the label for a timestamp-based name. Keep a fresh label for each retry. The discovery command skips offline and unauthorised entries. Add `devices --all` to see x86 emulators and other ABIs. Only authorised ARM64 targets qualify for deploy, run and clean. Discovery reads device properties, common CPU features, battery, available thermal and frequency nodes, free KiB and the installed manifest digest. Some vendors hide particular nodes from shell.

Allow approximately 2.4 GiB for the distribution and around 2 GiB **per engine per prefix** based on Linux Wine copies. Actual phone usage depends on the filesystem. Check free space before the nine-engine suite, especially with cold trials. Start with a single engine on smaller phones. Use trusted inputs only. Wine and PRoot provide no security boundary against a malicious DLL or executable.

## Containment and updates

All device writes target `/data/local/tmp/triwizard/`. The controller selects every device command with `adb -s`, requires shell UID 2000 for mutations, checks the ownership marker and refuses an existing symlink or unrelated directory. There is no APK, package-manager operation, privilege change, global setting change, battery override or shared storage step. The only global ADB operation is enumeration.

The [tool fetcher](../scripts/fetch-android-tools.sh) checks pinned SHA-256 hashes for the official [Termux aarch64 packages](https://packages.termux.dev/apt/termux-main/dists/stable/main/binary-aarch64/Packages.gz). PRoot 5.1.107.106, its loader, libtalloc 2.6.0 and libandroid-shmem 0.7 ship together. The tool checks ELF machine types and shared dependencies. Android supplies Bionic libc and liblog. A static ARM64 supervisor is built against the prepared sysroot. The controller retains packages in `.cache/android-tools/` for offline reuse.

Deploy sends a tar stream containing changed files and checksum metadata. It checks the changes before publishing the manifest. Repeat the same deploy command after a rebuild, retaining `--include-stage2` if required. The controller caches file hashes by inode, size and change time. The run verifies the full device manifest against the local deployment record before launching. If a device file has been damaged, clean and redeploy. A different controller needs its own deployment record.

```sh
"$TW" clean --device all
"$TW" devices --json
```

Clean refuses a locked lab, removes only the literal owned directory and checks that it has gone. It does not inventory unrelated files. A host interruption can leave a lock. Check that there is no live run before removing an abandoned empty lock directory with `adb -s SERIAL shell rmdir /data/local/tmp/triwizard/.lock`.

## Trials

```sh
"$TW" run --device all --parallel-devices --suite startup,gameplay \
  --engines hex,fex,box64ec --iterations 3 --cold-and-warm --label paired
"$TW" run --device all --parallel-devices --suite sustained --iterations 1 \
  --sustained-mins 20 --cooldown-temp-c 34 --cooldown-timeout-s 180 --label thermal
"$TW" report --input paired thermal lab-gameplay-5000 --output reports/lab.html
```

* `micro` includes the original checksum and the new CPU suite. `cpu` selects just the latter. It uses indirect calls, heap sorting, binary searches through an index, SSE2 and LZ-style match tokens. The independent native command `cc -O2 workloads/bench_suite.c -o .cache/bench && .cache/bench` prints `TRIWIZARD 50cd7709`.
* `startup` loads the pinned network for 10 ticks. Time includes Wine launch, loading, ticks, exit save and exit. Cold prefixes are rebuilt before each timed leg. Warm prefixes retain state from the DLL probe. Neither mode flushes kernel caches.
* `gameplay` loads the same input twice, for 20 and N ticks. N defaults to 500 under QEMU and 5,000 on ARM64. Rate is (N − 20) / (long seconds − short seconds). Non-positive differences are unresolved. Group rates use the median time difference, retaining negative values. Use a longer run for noisy pairs. `--ticks 200`, 500 and 5000 use pinned references. Other endpoints above 20 trigger an independent native replay on a Linux x86-64 controller, using the pinned OpenTTD release download on first use. Keep the custom replay under `.cache/reference-games/` to validate the report later.
* `sustained` repeats independently verified N-tick launches with a warm prefix until the requested duration has elapsed. Each completion logs timing and telemetry. The rolling 60-second graph and first/last five-minute windows count completed ticks over elapsed time including restart and collection gaps. The table uses ticks divided by timed launch seconds. The two five-minute windows require at least ten minutes. The change is (last / first − 1) × 100%. Negative values indicate a slowdown. Temperature and frequency can help explain it.
* `full` combines micro, CPU, startup, gameplay and sustained. The duration applies per engine per iteration. `openttd-startup`, `openttd-gameplay` and `openttd-sustained` are aliases. The old host-only `openttd` suite remains available for historical comparisons.
* Android `bottleneck` runs micro, CPU, startup and gameplay for the preserved Stage 2 DLL, Stage 3A, v2, v2 without ordinary barriers, FEX with TSO explicitly enabled, FEX with `FEX_TSOENABLED=0`, Box64EC and two separate v2 profile and hot-block runs. It selects this fixed roster independently of `--engines`. The unsafe barrier experiment breaks x86 ordering. It and the instrumented runs are diagnostic only and excluded from the relative speed chart. Use the JSONL counters for `cntfrq`, profile timings, hot blocks and effective HEX switches. FEX rows identify the requested environment. The DLL trace alone cannot establish hardware memory ordering.

A seeded shuffle varies the order per iteration. Each device runs one engine at a time. The controller waits for battery temperature at or below 34 °C and available CPU/SoC sensors at or below 46 °C. Missing battery temperature or excessive heat at timeout fails that trial. Missing SoC sensors leave only the battery gate. The gate runs before each trial, outside the timed pair and sustained loop.

The untimed checksum probe uses `WINEDEBUG=+loaddll` and requires the selected emulator alone. The direct probe invokes glibc's ARM64 loader. If it fails, the runner creates a fresh prefix and retries under PRoot with private temporary and work directories. JSONL retains the first failure and the selected execution mode. Timed trials never switch modes. A failed checksum, conflicting DLL, unexpected counter, failed save, process timeout or unavailable mode remains a failure. Timeouts use exit code 124. Device and transport failures before a trial can terminate setup with an error.

## Power, memory and interpretation

The sampler runs on the device at roughly 1–2 Hz, subject to OS scheduling and sensor access. The supervisor uses a monotonic timer and adopts detached Wine helpers. Its timer stops at main process exit and it drains helpers separately. Memory sums descendant smaps_rollup values only for complete snapshots. RSS double-counts shared pages. PSS allocates those pages proportionally. Short trials may have no usable sample.

For a battery trial, pair wireless debugging, unplug USB and check `devices --json` for discharging and no external power. Select the wireless serial. The dashboard suppresses energy for any plugged, ambiguous, non-discharging, rising or unresolved counter interval. The estimate sums charge drop in µAh × mean voltage in µV / 1,000,000,000 per interval. It includes device background consumption and helper shutdown. Sensor resolution precludes an exact workload-only energy measurement. USB charging shows **N/A (USB charging)**.

The report separates device, run, execution mode and workload endpoint. It uses FEX within that panel as the 100% reference. QEMU diagnostics disable FEX TSO and cannot predict the handset ranking. Reports contain serials and hardware details. Review them before sharing.

## Fixture and evidence

[The generator](../fixtures/openttd/generator/main.nut) builds a ring of airport services and local bus routes using the [OpenTTD GameScript API](https://docs.openttd.org/gs-api/). The null driver starts a small idle NoAI company. After 8,000 ticks the builder is removed, then OpenTTD runs another 1,000 ticks. The idle company script stays with the workload. The canonical [save](../fixtures/openttd/busy-network.sav) has 128 × 128 tiles, 13 towns, 11 industries, 34 stations, 56 order lists and 159 cargo packets. Its 118 sparse VEHS records include effects, shadows and rotors. There are 36 buses and 20 aircraft, with 32 and 18 respectively moving at the saved instant.

```sh
scripts/openttd-reference.sh generate /home/mike/projects/hex
scripts/openttd-reference.sh 200 /home/mike/projects/hex
"$TW" run --suite cpu,startup,gameplay --ticks 200 --iterations 1 --label replay
cargo test --locked
cargo clippy --all-targets -- -D warnings
```

Generation uses the official Linux x86-64 OpenTTD 16.0 archive and OpenGFX 8.0. It writes a separate save in the cache. OpenTTD assigns a new random game ID on generation. All measured replays start from the exact checked-in file and compare the **entire** fresh uncompressed exit save to the independent native replay, including the ID. See [CPU](../results/lab-cpu.jsonl), [startup and 200 ticks](../results/lab-network.jsonl) and [5,000 ticks](../results/lab-gameplay-5000.jsonl) for the three-engine QEMU receipts.
