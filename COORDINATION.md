# Cross-Project Coordination Workflow (HEX ↔ TRIWIZARD ↔ ALCHEMY)

TRIWIZARD serves as the physical-hardware truth layer for [HEX](https://github.com/kaosjammo/hex) and [ALCHEMY](https://github.com/kaosjammo/hex/blob/main/COORDINATION.md). Every performance, memory, energy, and sustained thermal claim published in HEX must trace back to an immutable, schema-validated TRIWIZARD log and HTML dashboard.

## 1. Autonomous Verification Loop

When a candidate `hex.dll` passes HEX's six host verification gates (`cargo test`, OMEN, `build-dll.sh`, `v2` & `stage3a` `bridge.sh`, `mem_stress.sh`), TRIWIZARD executes four hardware validation stages:

1. **Clean incremental deployment**:
   ```bash
   ./target/release/triwizard --hex-repo <hex-dir> --hex-dll <hex-dll> deploy --device <device-id>
   ```
2. **Real-world simulation forensics (`openttd-gameplay`, 100k ticks × 3)**:
   ```bash
   ./target/release/triwizard --hex-repo <hex-dir> --hex-dll <hex-dll> run \
     --device <device-id> --android-direct-only --suite forensics \
     --ticks 100000 --iterations 3 --label <run-label>
   ./target/release/triwizard report --input <run-label> --output reports/<run-label>.html
   ```
   Verifies byte-identical canonical save SHA-256, `simpleperf` user-mode PMU deltas, `/proc/<pid>/smaps` VMA PSS autopsies, live AIDL ThermalHAL temperatures (`BIG`, `MID`, `LITTLE`, `VIRTUAL-SKIN`, `battery`, `Thermal Status`), and `cpufreq/stats/time_in_state` frequency-integrated `active GHz·s` compute-energy proxies.
3. **Diverse workload & sustained thermal/energy benchmark**:
   ```bash
   ADB_SERIAL=<serial> ROUNDS=5 HEX_DLL_NAME=hex.dll ./scripts/run-sustained-thermal.sh <out-dir>
   ```
   Runs Native ARM64, HEX v2 (`HEX_CRT_INTRINSICS=1` and opt-out `=0`), FEX (TSO=1), and Box64EC across 17 CRC-verified kernels (`cross_workload_suite` + `realworld_3d_suite`), measuring early-vs-late thermal degradation, peak/delta temperatures, and cluster `GHz·s`.
4. **Compatibility, ISA & 3D API probes**:
   Verifies `compat_api_probe`, `gfx3d_api_probe` (`d3dcompiler_47.dll` 10/10 HLSL), `isa_sse42_bmi2`, and `isa_avx2_fma3`.

## 2. Privacy & Integrity Guardrails

- **Zero raw serials**: Never commit ADB device serial numbers, host usernames/paths, or credentials. `triwizard` serialises only deterministic model slugs (`pixel-7-pro`, `galaxy-z-fold6`) and scrubs serials from error paths; verify with `git diff` before pushing.
- **No cherry-picking**: Retain failed trials, Stage 3A failures, opt-out A/B comparisons (`HEX_CRT_INTRINSICS=0`), and regressions in committed results and Markdown reports.
- **Never rewrite published history**: Preserve committed JSONL baselines and consolidate validated harness improvements into `main` only after `cargo test --locked` (0 warnings) and an independent read-only code review pass.
