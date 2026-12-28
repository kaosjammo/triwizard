# Three translators on one Hangover build

**Feasible under QEMU on this host.** Three different ARM64EC simulators passed an x86-64 Win64 probe through the same `wine-12.0-rc3 (Hangover)` build. Each probe used a separate Wine prefix and the same executable. The only translator selection variable was `HODLL64`. The [trace extracts](../results/stage2-baseline.probes.txt) include each full log’s SHA-256 and the matching load line.

| Engine | HODLL64 | Origin | SHA-256 |
| --- | --- | --- | --- |
| HEX | `hex.dll` | Local Stage 2 candidate | `227f730d69d6a5e7136abc3d8f9c2f49244a80ceff8cb81f5db68efb5ba3d72a` |
| FEX | `libarm64ecfex.dll` | Sysroot, byte-identical to Hangover DLL bundle | `c374dbee9a58cdb4ce9f727b0d7af9269e6043fdb0f7f4e1608a797cd7af7cf0` |
| Box64EC | `box64ec.dll` | Upstream main CI, v0.4.5 e273803 | `16efb02c7c16982541886158e2de7e0990500788fd46da0338e12aab2a51594b` |

Wine loader SHA-256 is `b51c9870768eb76e1741de2dfc667aaf2a39ef941bfa76ea0a5a5674aaa9d3bf`. Windows NTDLL is `364b432211333ae107a8f34dae2ceed7b4f0385d84800bbbb999d93d83ab5c02`. The HEX repository HEAD observed at launch was `827b9ec2d513a020870df768922516d4c0687aab`. The DLL digest is the candidate identifier. No source-build attestation is implied.

## Why the choice of Box64 binary matters

The [Hangover 12.0-rc3 release](https://github.com/AndreRH/hangover/releases/tag/hangover-12.0-rc3) supplies `hangover_12.0-rc3_dlls.tar`. The archive matched the published SHA-256 `794ba4d89d6555cda4fcdea80ecd04eb84e93f626cbb734d40fcfd169467b0a6`. It contains DXVK, two FEX DLLs and `wowbox64.dll`. That last DLL has SHA-256 `16babda413f5e2c2f1ba5dd3ca648d5e116325339bcada504e7f891f0e29f870`. Its ARM64 PE exports include `BTCpuSimulate` and `BTCpuGetBopCode`, the 32-bit WoW64 interface. It lacks `BeginSimulation`, `DispatchJump` and `ProcessInit`. Renaming it cannot supply the Win64 simulator ABI.

The [Box64 tagged releases](https://github.com/ptitSeb/box64/releases) examined did not supply the needed standalone DLL. The project’s [official CI run](https://github.com/ptitSeb/box64/actions/runs/52094990259) did. The [box64ec-Release artefact](https://github.com/ptitSeb/box64/actions/runs/52094990259/artifacts/17970707089) came from upstream main commit `e2738036495d00516e805ff6430075d83ec78b87`. Its ZIP matched GitHub’s SHA-256 `30a2f77da2438e129740a87b188cc3988945a8c4389063dd8dbea1a1512537d4` before extraction. The artefact metadata lists expiry on 27 March 2027 UTC. Preserve the verified archive locally at `.cache/engines/box64ec/box64ec.zip`. After expiry, a fresh checkout needs that archive or the pinned DLL. The fetch script never upgrades to a different CI run silently.

LLVM’s PE inspection identifies each selected DLL as COFF-ARM64EC with the required simulator exports. Generic file identification can report x86-64 for these hybrid DLLs. Evidence comes from release metadata, binary headers, export names and black-box execution. No FEX or Box64 source was consulted.

## Execution modes and limitations

* **diagnostic-qemu** runs the x86-64 application through an ARM64EC translator generating ARM64 instructions, executed by QEMU user mode on x86-64. QEMU SHA-256 is `73cc2584f119f9e74c85c0a8549dbb6fd104ae3897a06a7500797f9e5b4d0943`. The private sysroot wraps the preloader and wineserver because the host has no AArch64 binfmt handler. All contestants share the same wrapper and settings. Host scheduling, QEMU translation and Wine startup all affect the outcome.
* With default FEX settings, the OpenTTD startup probe faulted, including an unhandled page fault at executable offset `0x40b2`. The diagnostic profile passes `FEX_TSOENABLED=0`, `FEX_VECTORTSOENABLED=0` and `FEX_MEMCPYSETTSOENABLED=0` to every process. These FEX-specific options relax memory-ordering behaviour. They allowed startup to progress. The exact cause and which option was necessary were not isolated. The observed results apply to that profile only.
* The sysroot lacks a working FreeType setup. Headless trials without sprite fonts encountered an access violation or stack overflow during font handling. All engines receive the same `prefer_sprite_font = true` configuration, and all use the same OpenGFX 8.0 archive, SHA-256 `9389bcb0807058c80bd95121e978f05d9ef86b4b1bc3ac2da8da8bb02456043c`. Wine may still warn about fonts or display drivers. Passing requires the actual workload output and state checks.
* **native-arm64** selects direct execution on an AArch64 Linux host with a native CLI, a compatible loader and libraries, the pinned Wine distribution, host-compatible LLVM-MinGW tools and Bubblewrap support. The native path omits the QEMU-specific FEX options. It remains untested. Android needs a suitable Linux userland or an adapted device-side runner. The [Fold 6 preflight](../scripts/fold6-preflight.sh) reads the selected device’s model, SoC, ABI, architecture and page size via ADB. It does not install software or produce benchmark results. Physical Fold 6 testing remains unrun.
* OMEN is outside the two workloads measured here. A matching checksum and selected save state support these tests only. No claim of full instruction-set, memory-model or game compatibility follows.

## Save validation

The [OpenTTD 16.0 null driver](https://github.com/OpenTTD/OpenTTD/blob/16.0/src/video/null_v.cpp) advances game loops and requests an exit save if enabled. TRIWIZARD independently decodes the resulting uncompressed OTTN file. It reads `game_creation.generation_seed` from PATS and the tick counter, calendar day and fraction from DATE. It counts non-empty CITY and INDY records and hashes their serialised payloads in table order. The reference was calibrated on two separate FEX Win64 saves. The same fixed values are required of FEX itself, HEX and Box64EC, irrespective of order or which engines were selected.

| Requested ticks | Seed | Stored ticks | Calendar day | Fraction | Towns | Industries |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | 12345 | 1290 | 712223 | 10/74 | 2 | 10 |
| 100 | 12345 | 1380 | 712224 | 26/74 | 2 | 10 |

The seed and 64 × 64 generation profile contribute 1,280 initial ticks. Reference record hashes live in [the decoder](../src/save.rs). The full file digest is retained for audit. Whole-file equality is not required because incidental metadata can differ. Unrelated chunks, individual vehicles and every map tile are outside this equivalence test. The shared reference can detect regressions in the checked fields. It cannot prove that the game itself behaves correctly.

## Measurement audit

An exploratory 110-second timeout was too short for HEX under QEMU. The baseline uses 360 seconds. An earlier instrumentation trial captured resource use from the outer Bubblewrap monitor, reporting implausibly low CPU time. That incomplete trial was excluded before establishing the baseline. The recorded run uses an in-namespace child subreaper and Linux RUSAGE_CHILDREN after all Wine helpers exit. A separate FEX cold/warm smoke test confirmed non-zero child CPU and RSS. The outer supervisor and server drain are excluded from wall timing.

The measurement binary was built with `cargo build --release --locked` from TRIWIZARD commit `5604f753d8f6a87ba3583509165ae652cfa41cae` and retained during the run. Its SHA-256 was `cdb91b00eb6d547f98404995f98ec59a2ae012e745dba72396137372139d1e6f`. The Stage 2 command was `triwizard run --label stage2-baseline --suite micro,openttd --iterations 3`. Subsequent reporting and input checks reject mislabelled reference binaries and absent CPU evidence. The timing and workload code stayed the same.

The Win64 micro executable was `b374dbaeae73b77e5784d1fd6f0d80897c77aaf6716ad50e9d4004ea6e6a4ec9` and OpenTTD was `90c82ddd0136088cd705c95cbe3e249dd9455a5a2fc142693286e23b118e0af7`. The report checks the archived evidence again when loading it. A self-comparison exercises regression reporting only. No second HEX commit was measured.

## Stage 2 diagnostic outcome

All 30 timed checksums and all 18 exit saves passed. The 39 JSONL rows comprise ten micro trials and three pairs per engine. The following values are median warm wall seconds under QEMU, including application startup.

| Engine | Micro | OpenTTD 10 | OpenTTD 100 | Positive differences |
| --- | ---: | ---: | ---: | ---: |
| HEX | 7.427813 | 116.944154 | 117.606642 | 2/3 |
| FEX | 2.552085 | 13.218362 | 12.793436 | 1/3 |
| Box64EC | 2.632861 | 11.991043 | 12.003150 | 2/3 |

The 90-tick difference changed sign for every engine. FEX has a negative median difference. Even the positive medians for HEX and Box64EC are too sensitive to run-to-run noise to establish steady-state rankings. The primary diagnostic score uses total wall time. Longer windows on physical ARM64 hardware are needed to measure simulation throughput reliably.
