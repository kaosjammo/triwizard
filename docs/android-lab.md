# Android benchmarking lab

The controller runs on Linux at the root of TRIWIZARD. The phone runs Hangover Wine 12.0-rc3 on ARM64 under the ordinary ADB shell account. The [first Fold 6 probes](fold6-first-results.md) document partial physical qualification. The checked-in [replays](../reports/lab-qemu.html) are QEMU diagnostics.

## First connection

Enable USB debugging and authorise this computer once on the phone. Start with one authorised device. Use a specific serial in place of `all` if other phones are attached. Avoid connecting the same handset through both USB and Wi-Fi at once. A device lock prevents concurrent use of the same directory.

Use the [prepared HEX inputs](../README.md#quick-start), Rust stable, Android platform tools, clang, LLD, readelf, GNU tar, bsdtar, curl, unzip and sha256sum. The controller reads HEX and copies only the benchmark inputs. Supply a frozen HEX build with `deploy --hex-dll /absolute/path/to/hex.dll`. The optional Stage 2 archive is `.cache/hex.dll` with SHA-256 `227f730d69d6a5e7136abc3d8f9c2f49244a80ceff8cb81f5db68efb5ba3d72a`. The bottleneck suite needs that archive.

```sh
cd /path/to/triwizard
cargo build --release --locked
TW=./target/release/triwizard
"$TW" check
"$TW" devices --json
"$TW" deploy --device all --include-stage2
"$TW" run --device all --engines native,hex,fex,box64ec --suite micro --iterations 1 --label fold-smoke
"$TW" run --device all --suite bottleneck --iterations 1 --label fold-first
"$TW" report --input fold-smoke fold-first --output reports/fold-first.html
```

Each label creates a new JSONL file under `results/`. Omit the label for a timestamp-based name. Keep a fresh label for each retry. The discovery command skips offline and unauthorised entries. Add `devices --all` to see x86 emulators and other ABIs. Only authorised ARM64 targets qualify for deploy, run and clean. Discovery reads device properties, common CPU features, battery, available thermal and frequency nodes, free KiB and the installed manifest digest. Some vendors hide particular nodes from shell.

Allow approximately 2.4 GiB for the distribution and around 2 GiB **per engine per prefix** based on Linux Wine copies. Actual phone usage depends on the filesystem. Check free space before the ten-lane suite, especially with cold trials. Start with a single engine on smaller phones. Use trusted inputs only. Wine and PRoot provide no security boundary against a malicious DLL or executable.

## Long baseline and forensics

From the TRIWIZARD root after `cargo build --release --locked`, this one-liner updates the phone, runs the direct Wine suite and writes the dashboard with a fresh label. Pass an anonymised device ID (such as `pixel-7-pro` or `galaxy-z-fold6`), a specific ADB serial, or `all`. The six contenders do not require the archived Stage 2 DLL.

```sh
TW=./target/release/triwizard && L=device-forensics-$(date +%Y%m%d-%H%M%S) && "$TW" deploy --device pixel-7-pro && "$TW" run --device pixel-7-pro --android-direct-only --suite forensics --cooldown-temp-c 36 --cooldown-timeout-s 300 --label "$L" && "$TW" report --input "$L" --output "reports/$L.html"
```

Use `--suite long-baseline` for the same timed run alone. Both suites use warm prefixes and shuffle Native ARM64, HEX Stage 3A, HEX v2, FEX TSO=1, FEX TSO=0 and Box64EC. They default to `--ticks 50000 --iterations 5 --min-delta-s 1.5`. If any first-round long leg takes less than 1.5 seconds more than its 20-tick partner, the controller discards the whole round, raises the endpoint, regenerates the reference and repeats the guard. All retained pairs use the same endpoint on that device. The badge shows the smallest retained delta. Later short pairs stay visible as LOW. The dashboard transforms the median delta and its 2,000-resample percentile interval to ticks/s and shows median absolute deviation in ticks/s. Five pairs give a coarse interval.

The Linux x86-64 controller runs the pinned independent OpenTTD replay for uncached endpoints. Keep `.cache/reference-games/<ticks>.sav` with the JSONL for report verification. The traced Native ARM64 exit saves must match the independent reference, the expected tick count and the calendar. Every timed and diagnostic launch must then match the native decoded state, including CITY, INDY and VEHS, and the entire native byte stream. Only the 32 payload bytes of DATE.id are normalised to the fixture ID. The record retains both the raw and normalised SHA-256 digests.

After all baseline pairs pass, `forensics` adds separate diagnostic records. None contributes to the throughput or comparison results.

* **Counters** — The probe records `perf_event_paranoid`, `simpleperf --version` and the result of each shell event test. Android's [simpleperf launcher](https://android.googlesource.com/platform/system/extras/+/refs/heads/main/simpleperf/main.cpp) can change `security.perf_harden` when invoked by shell. The runner checks and restores the prior value on normal shell exit. It never requests root or writes the kernel sysctl. A blocked probe leaves its diagnostic in the report and the other passes continue.
* **Gameplay deltas** — [Simpleperf stat](https://android.googlesource.com/platform/system/extras/+/refs/heads/main/simpleperf/cmd_stat.cpp) wraps the subreaper and inherits Wine descendants. Small event batches repeat cycles and instructions when available. Each ratio uses paired long-minus-short counts from its own batch. MPKI means misses per thousand retired instructions. User and kernel milliseconds come from child resource usage after the helpers drain. Negative deltas indicate noise. Hardware and permissions can limit kernel visibility.
* **PCs and timers** — [Simpleperf record](https://android.googlesource.com/platform/system/extras/+/refs/heads/main/simpleperf/cmd_record.cpp) samples each full long launch at 1,000 Hz, preferring cycles and falling back to task-clock. The DSO and symbol report uses period weights. Anonymous execution is a JIT proxy. Where available, sampled addresses and same-run executable maps help distinguish anonymous RWX slabs from private PE copies. Unknown periods remain in Other. These shares include startup and helpers. One separate HEX v2 launch enables `HEX_PROFILE=1`. Its wall-time overhead is 100 × (profiled seconds / median ordinary long seconds − 1). The four timer shares use their own sum. Neither the gap nor kernel time alone identifies a particular syscall or dispatch cost.
* **Memory** — Each endpoint gets its own pre-exit pass. The direct shim briefly holds creation of the exit save while the sampler reads every descendant. An `exit-save` snapshot caught this hook. A `live` snapshot is the last complete fallback before main exit and can be earlier. The sampler rejects changing PID sets. Wineserver owns all its VMAs, translator images have dedicated columns and the rest of the PE files share one column. Anonymous permissions cannot identify the owning allocator. The top five private anonymous mappings are ranked by PSS. CHECK flags a difference above 1% against either rollup total. Per-mapping rounding and changes between reads can contribute.

## Native ARM64 provenance

The [GitHub tag](https://github.com/OpenTTD/OpenTTD/releases/tag/16.0) has no attached Windows binaries. The [official release manifest](https://cdn.openttd.org/openttd-releases/16.0/manifest.yaml) lists `openttd-16.0-windows-arm64.zip` with SHA-256 `3bbb4403dd9d610cd30f1942cb20c79d296dd45e2a7e9f482fbd714246bcdd0c`. The [fetcher](../scripts/fetch-openttd-arm64.sh) checks the ZIP before extracting `.cache/workloads/openttd-arm64/openttd.exe` (SHA-256 `65a9ca9aeb01d00dbffdc98ff96d19a87652cd3be188a9487b188a13de86c812`). Run the script to prefetch for offline deployment. Check, deploy and native game runs fetch it automatically on a cache miss.

The [Windows release workflow](https://github.com/OpenTTD/OpenTTD/blob/16.0/.github/workflows/release-windows.yml) uses MSVC, Ninja and RelWithDebInfo for Windows ARM64 and x64. Both run under Hangover Wine 12.0-rc3 with shared data. The official `openttd-16.0-windows-win64.zip` has SHA-256 `db4a41bb5f5c4fa331a4fa0fd3a35222d3c61465351955c67001d701b435038a`. Comparing the two verified archives by relative path and file contents found just one difference, `openttd.exe`. The mounted Win64 files matched the x64 archive. The Linux x86-64 replay supplies only the independent save oracle. Compiler and ABI differences can affect speed.

The incremental manifest includes `work/microbench-arm64.exe`, `work/bench_suite-arm64.exe` and `work/openttd-arm64/openttd.exe`. Each native prefix uses those binaries under the same filenames as the x64 workload. No emulator is installed by the runner and `HODLL64` is unset. JSONL records the native runtime as `native-arm64-wine`, a null DLL hash, the actual executable hash and its paired x64 digest. The latter allows comparison while keeping unrelated binaries apart.

## Containment and updates

All device writes target `/data/local/tmp/triwizard/`. The controller selects every device command with `adb -s`, requires shell UID 2000 for mutations, checks the ownership marker and refuses an existing symlink or unrelated directory. There is no APK, package-manager operation, privilege change, battery override or shared storage step. See the simpleperf property caveat above for forensics. The only global ADB operation is enumeration.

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
  --engines native,hex,fex,box64ec --iterations 3 --cold-and-warm --label paired
"$TW" run --device all --parallel-devices --suite sustained --iterations 1 \
  --sustained-mins 20 --cooldown-temp-c 34 --cooldown-timeout-s 180 --label thermal
"$TW" report --input paired thermal lab-gameplay-5000 --output reports/lab.html
```

* `micro` includes the original checksum and the new CPU suite. `cpu` or `cpu-suite` selects just the latter. It uses indirect calls, heap sorting, binary searches through an index, four-lane SIMD (SSE2 or NEON) and LZ-style match tokens. The independent native command `cc -O2 workloads/bench_suite.c -o .cache/bench && .cache/bench` prints `TRIWIZARD 50cd7709`.
* `startup` loads the pinned network for 10 ticks. Time includes Wine launch, loading, ticks, exit save and exit. Cold prefixes are rebuilt before each timed leg. Warm prefixes retain state from the DLL probe. Neither mode flushes kernel caches.
* `gameplay` loads the same input twice, for 20 and N ticks. N defaults to 500 under QEMU and 5,000 on ARM64. Rate is (N − 20) / (long seconds − short seconds). Non-positive differences are unresolved. Group rates use the median time difference, retaining negative values. Use a longer run for noisy pairs. `--ticks 200`, 500 and 5000 use pinned references. Other endpoints above 20 trigger an independent native replay on a Linux x86-64 controller, using the pinned OpenTTD release download on first use. Keep the custom replay under `.cache/reference-games/` to validate the report later.
* `sustained` repeats independently verified N-tick launches with a warm prefix until the requested duration has elapsed. Each completion logs timing and telemetry. The rolling 60-second graph and first/last five-minute windows count completed ticks over elapsed time including restart and collection gaps. The table uses ticks divided by timed launch seconds. The two five-minute windows require at least ten minutes. The change is (last / first − 1) × 100%. Negative values indicate a slowdown. Temperature and frequency can help explain it.
* `full` combines micro, CPU, startup, gameplay and sustained. The duration applies per engine per iteration. `openttd-startup`, `openttd-gameplay` and `openttd-sustained` are aliases. The old host-only `openttd` suite remains available for historical comparisons.
* Android `bottleneck` runs micro, CPU, startup and gameplay for Native ARM64, the preserved Stage 2 DLL, Stage 3A, v2, v2 without ordinary barriers, FEX with TSO explicitly enabled, FEX with `FEX_TSOENABLED=0`, Box64EC and two separate v2 profile and hot-block runs. It selects this fixed roster independently of `--engines`. The unsafe barrier experiment breaks x86 ordering. It and the instrumented runs are diagnostic only and excluded from the relative speed chart. Use the JSONL counters for `cntfrq`, profile timings, hot blocks and effective HEX switches. FEX rows identify the requested environment. The DLL trace alone cannot establish hardware memory ordering.

A seeded shuffle varies the order per iteration. Each device runs one engine at a time. The controller waits for battery temperature at or below 34 °C and available CPU/SoC sensors at or below 46 °C. Missing battery temperature or excessive heat at timeout fails that trial. Missing SoC sensors leave only the battery gate. The gate runs before each trial, outside the timed pair and sustained loop.

The untimed checksum probe uses `WINEDEBUG=+loaddll` and requires the selected emulator alone for translated runs. The native lane requires the target executable and rejects HEX, FEX, either Box64EC filename and xtajit64.dll. It also probes the selected CPU suite and every requested OpenTTD endpoint before timing them. These extra launches can warm the native prefix and filesystem caches. Each probe records a trace digest. The direct probe invokes glibc's ARM64 loader with the manifest-checked `libtriwizard_android.so`. The shim redirects Wine paths and temporary files, uses an abstract Unix socket for the server and loads private PE sections into anonymous memory when executable file mappings fail. Wine resolves its own loader via `realpath` and populates each prefix. Avoid symlinking the shared DLL tree into system32 because prefix setup can remove the link targets.

Use `--android-direct-only` to fail closed for direct measurements. Otherwise, if the direct launch fails, the runner creates a fresh prefix and retries under PRoot with private temporary and work directories. JSONL retains the first failure and the selected execution mode. Timed trials never switch modes. A failed checksum, conflicting DLL, unexpected counter, failed save, process timeout or unavailable mode remains a failure. Timeouts use exit code 124. Device and transport failures before a trial can terminate setup with an error.

## Power, memory and interpretation

The sampler runs on the device at roughly 1–2 Hz, subject to OS scheduling and sensor access. The supervisor uses a monotonic timer and adopts detached Wine helpers. Its timer stops at main process exit and it drains helpers separately. Memory sums descendant smaps_rollup values only for complete snapshots. RSS double-counts shared pages. PSS allocates those pages proportionally. Short trials may have no usable sample.

For a battery trial, pair wireless debugging, unplug USB and check `devices --json` for discharging and no external power. Select the wireless serial. The dashboard suppresses energy for any plugged, ambiguous, non-discharging, rising or unresolved counter interval. The estimate sums charge drop in µAh × mean voltage in µV / 1,000,000,000 per interval. It includes device background consumption and helper shutdown. Sensor resolution precludes an exact workload-only energy measurement. USB charging shows **N/A (USB charging)**.

The report separates device, run, execution mode and workload endpoint. The table and SVG charts show % of Native ARM64 and % of FEX within each panel, with no cap at 100%. A direct run cannot borrow a PRoot reference. Compare two matching runs with `"$TW" compare --baseline fold-first --candidate fold-repeat`. The percentages use the candidate’s own references. QEMU diagnostics disable FEX TSO and cannot predict the handset ranking. Reports contain anonymised device identifiers (derived from model/SoC, never raw ADB serials) and hardware/kernel metadata. Review them before sharing.

## Fixture and evidence

[The generator](../fixtures/openttd/generator/main.nut) builds a ring of airport services and local bus routes using the [OpenTTD GameScript API](https://docs.openttd.org/gs-api/). The null driver starts a small idle NoAI company. After 8,000 ticks the builder is removed, then OpenTTD runs another 1,000 ticks. The idle company script stays with the workload. The canonical [save](../fixtures/openttd/busy-network.sav) has 128 × 128 tiles, 13 towns, 11 industries, 34 stations, 56 order lists and 159 cargo packets. Its 118 sparse VEHS records include effects, shadows and rotors. There are 36 buses and 20 aircraft, with 32 and 18 respectively moving at the saved instant.

```sh
scripts/openttd-reference.sh generate ../hex
scripts/openttd-reference.sh 200 ../hex
"$TW" run --suite cpu,startup,gameplay --ticks 200 --iterations 1 --label replay
cargo test --locked
cargo clippy --all-targets -- -D warnings
```

Generation uses the official Linux x86-64 OpenTTD 16.0 archive and OpenGFX 8.0. It writes a separate save in the cache. OpenTTD assigns a new random game ID on generation. All replays start from the exact checked-in file. The original suites compare the **entire** fresh uncompressed exit save to the independent native replay, including the ID. The two long suites apply the DATE.id exception described above. The [four-engine QEMU run](../results/lab-native-qemu.jsonl) and [native traces](../results/lab-native-probes/) cover micro, CPU, startup and the 20 / 5,000-tick pair. See [CPU](../results/lab-cpu.jsonl), [startup and 200 ticks](../results/lab-network.jsonl) and [5,000 ticks](../results/lab-gameplay-5000.jsonl) for the three-engine QEMU receipts.
