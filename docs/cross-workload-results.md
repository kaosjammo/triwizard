# Supplementary Cross-Workload, ISA, and 3D API Results (`pixel-7-pro`)

Reproduced on a physical **Pixel 7 Pro** (`pixel-7-pro`, Tensor G2 / GS201, Android 17, `host_arm64_features=lse,lrcpc,crc32,dp,crypto`) via Hangover Wine 12.0-rc3 (`android-direct`) using [`scripts/build-cross-workloads.sh`](../scripts/build-cross-workloads.sh) and [`scripts/run-cross-workloads-android.sh`](../scripts/run-cross-workloads-android.sh) (3 interleaved rounds per pass, median wall time in ms, lower is faster).

## Tested HEX binaries

| Branch | Commit | `hex.dll` SHA-256 |
|---|---|---|
| **Unified `main` (`v0.5.0`, Wave 10)** | **`c189e19`** | `586060577c43b5d3eed9764ca9c7669ab8064483ace16ff57f9717d6acb92a77` (5-round sustained & 100k forensics) |
| Unified `main` (`v0.4.0`, Waves 2–9 + Adaptive x87) | `952be90` / `c5a34b6` | `4ce68495f6f9...` (5-round sustained baseline) |
| Unified `main` (`v0.2.0`, `feat/hex-unified-v2`) | `66aaad2` / `4cbeadc` | `1a5fca41ad5e...` (5-round sustained) · `1b51d5110b2c...` (100k forensics) |
| `feat/hex-compat-perf` (preserved experimental) | `8eee655` | `b362e79d19d0cc476cbf50cd3fe56567c0e16ccab4711f05c1e3a1505cb346e0` |
| `feat/hex-rune-v2-perf` (preserved experimental) | `4fc67be` | `eb33696408ecd7b4895a7195ccc01753d4b15dd13a492515e5bfe77815dfe9b8` |

## 0. Unified HEX v2 `v0.5.0` (Wave 10) — 5-Round Sustained Thermal, Energy & 17-Kernel Suite (`scripts/run-sustained-thermal.sh`)

Captured on physical `pixel-7-pro` (`ROUNDS=5 COOLDOWN_S=20`) comparing Native ARM64, **HEX v2 `v0.5.0` (`HEX_CRT_INTRINSICS=1`)**, **HEX v2 `v0.5.0` opt-out (`HEX_CRT_INTRINSICS=0`)**, prior **HEX v2 `v0.4.0`**, FEX (TSO=1), and Box64EC. All 17/17 x86-64 kernels matched FEX-TSO1's deterministic 64-bit CRC bit-for-bit across all 5 rounds.

| Workload | Native (ms) | HEX `v0.4.0` (ms) | **HEX `v0.5.0`** (ms) | HEX `v0.5.0` noCRT (ms) | FEX TSO=1 (ms) | Box64EC (ms) | `v0.5/v0.4` | HEX % Native | HEX vs FEX-1 | HEX vs Box64 | CRC |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `app_lz4_compress` | 39.52 | 44.45 | 53.16* | 50.22 | 78.36 | 90.35 | 0.84× | 74.3% | **1.47×** | **1.70×** | EXACT |
| `app_json_sql_btree` | 14.06 | 17.14 | 19.52* | **16.66** | 16.95 | 18.54 | 0.88× | 72.0% | 0.87× | 0.95× | EXACT |
| `app_chacha20` | 25.26 | 30.12 | 31.39 | **28.59** | 31.64 | 27.00 | 0.96× | 80.5% | **1.01×** | 0.86× | EXACT |
| `app_aes128_hw` | 13.73 | 14.28 | **14.79** | 14.78 | 24.06 | 32.31 | 0.97× | **92.8%** | **1.63×** | **2.18×** | EXACT (`aes_hw=1`) |
| `app_3d_rasterizer` | 30.68 | 64.15 | **53.50** | 67.97 | 79.80 | 156.78 | **1.20×** | 57.3% | **1.49×** | **2.93×** | EXACT |
| `fp32_scalar_nbody` | 53.03 | 71.57 | 81.51* | 86.51 | 107.61 | 77.86 | 0.88× | 65.1% | **1.32×** | 0.96× | EXACT |
| `fp64_scalar_matmul` | 2.59 | 2.81 | **2.91** | 2.87 | 5.73 | 5.97 | 0.97× | **89.1%** | **1.97×** | **2.05×** | EXACT |
| `fp32_simd_raytrace` | 1.75 | 3.25 | **3.03** | 3.35 | 4.07 | 5.56 | **1.07×** | 57.7% | **1.34×** | **1.83×** | EXACT |
| `int_simd_image` | 398.01 | 485.22 | 487.41 | 489.66 | 473.85 | 492.73 | 1.00× | 81.7% | 0.97× | **1.01×** | EXACT |
| `mem_stream_unaligned` | 4.55 | 6.03 | 6.37 | 6.37 | 24.66 | 5.59 | 0.95× | 71.4% | **3.87×** | 0.88× | EXACT |
| `mem_ptr_chase` | 285.75 | 295.77 | **285.71** | 287.58 | 295.00 | 296.06 | **1.04×** | **100.0%** | **1.03×** | **1.04×** | EXACT |
| `branch_vtable_vm` | 35.63 | 53.99 | **51.51** | 53.57 | 53.59 | 73.13 | **1.05×** | 69.2% | **1.04×** | **1.42×** | EXACT |
| `int_crypto_hash` | 9.87 | 12.39 | **12.09** | 12.11 | 14.40 | 15.17 | **1.03×** | 81.6% | **1.19×** | **1.25×** | EXACT |
| `x87_legacy_fp` | 3.81 | 3.83 | **3.87** | 3.84 | 50.43 | 8.24 | 0.99× | **98.4%** | **13.03×** | **2.13×** | EXACT |
| `mt_parallel_compute` | 16.09 | 17.83 | **14.58** | 16.41 | 30.44 | 27.11 | **1.22×** | **110.3%** | **2.09×** | **1.86×** | EXACT |
| `mt_lock_contention` | 58.96 | 106.62 | **67.22** | **64.10** | 62.81 | 91.87 | **1.59×** | **87.7%** | 0.93× | **1.37×** | EXACT |
| `jit_footprint` | 3.05 | 26.09 | **16.74** | **13.77** | 33.17 | 27.25 | **1.56×** | 18.2% | **1.98×** | **1.63×** | EXACT |
| **Geomean (17 kernels)** | **100.0%** | **69.14% Nat** | **72.65% Nat** | **74.57% Nat** | **45.70% Nat** | **50.65% Nat** | **1.051×** | **72.65%** | **1.590×** | **1.434×** | **17/17 EXACT** |

*\*Tensor G2 BIG/MID EAS scheduling variance across rounds: on `hex-v2`, `app_lz4_compress` reached `42.27 ms` on Round 5 (BIG core, faster than `v0.4.0`'s `44.45 ms`), `app_json_sql_btree` reached `17.22 ms` on Round 5 (`16.66 ms` median on `hex-v2-nocrt`), and `fp32_scalar_nbody` reached `66.36 ms` on Round 2 (BIG core, faster than `v0.4.0`'s `71.57 ms`). On `mt_lock_contention`, BIG-core rounds reached `50.13 ms` and `53.10 ms` (faster than Native `58.96 ms`).*

### Sustained Thermal & Policy-Residency Energy Proxy (`v0.5.0`, 5 Rounds, 20 s Cooldown)

| Engine | Total Wall | R1 Sum | R5 Sum | R1 → R5 Drift | Peak BIG °C | Peak Skin °C (Δ) | Thermal Status | Total Policy GHz·s | BIG Mean MHz |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Native ARM64 | 9.54 s | 965 ms | 1,035 ms | +7.2% | 41.0 °C | 30.11 °C (+0.47) | 0 | 35.03 | 1,782 |
| **HEX v2 `v0.5.0` (`CRT=1`)** | 10.85 s | 1,198 ms | **1,156 ms** | **−3.5%** | **41.0 °C** | **29.28 °C (+0.03)** | **0** | **40.36** | 1,856 |
| HEX v2 `v0.5.0` (`CRT=0`) | 10.20 s | 1,258 ms | 1,196 ms | −4.9% | 44.0 °C | 29.69 °C (+0.06) | 0 | 40.99 | 2,031 |
| FEX (TSO=1) | 11.84 s | 1,428 ms | 1,446 ms | +1.3% | 44.0 °C | 29.75 °C (−0.02) | 0 | 45.97 | 1,964 |
| Box64EC | 11.88 s | 1,428 ms | 1,468 ms | +2.8% | 43.0 °C | 30.10 °C (+0.17) | 0 | 46.89 | 2,008 |

### Companion DroidDeck-HEX Shared Sealed-`memfd` PSS Validation (`pixel-7-pro`, Android 17 / Linux `6.1.157`)

Tested `DroidDeck-HEX` `feat/noexec-shared-memfd` (`6ee3a9fd1`, abstract socket `@dd-noexec-p7p`, raw `SYS_getsockopt(SO_PEERCRED)` + `SYS_geteuid` peer auth, `SYS_memfd_create` + `F_ADD_SEALS` + `SCM_RIGHTS`) directly on physical `pixel-7-pro` with 8 concurrent ARM64 processes mapping a 4 MiB executable image (plus COW isolation verification):

| Mode (8 procs × 4 MiB image) | Total PSS | `Shared_Clean` | `Shared_Dirty` | `Private_Dirty` | COW Isolation |
|---|---:|---:|---:|---:|---|
| Uncached per-process `memfd` | 34,288 KiB | 10,144 KiB | 4,608 KiB | 33,792 KiB | PASS (`cow=1`) |
| **Shared sealed `memfd` (`@dd-noexec-p7p`)** | **5,808 KiB (−83.1%, 5.90×)** | 10,456 KiB | **37,308 KiB** | **1,216 KiB (−96.4%, 27.8×)** | **PASS (`cow=1`)** |

## 0b. Historical Unified HEX v2 `v0.2.0` — 5-Round Sustained Thermal, Energy & 17-Kernel Suite (`scripts/run-sustained-thermal.sh`)

Captured on physical `pixel-7-pro` across 5 continuous rounds per engine (15 s cooldown between engines) comparing Native ARM64, **HEX v2 (`HEX_CRT_INTRINSICS=1`)**, **HEX v2 opt-out (`HEX_CRT_INTRINSICS=0`)**, FEX (TSO=1), and Box64EC. All 17/17 kernels matched FEX-TSO1's deterministic 64-bit CRC bit-for-bit, and all 4 compatibility/ISA/3D probes (`compat_api_probe`, `gfx3d_api_probe` 10/10 HLSL, `isa_sse42_bmi2` `23.84 ms`, `isa_avx2_fma3` `5.88 ms`) passed.

| Workload | Native (ms) | **HEX v2** (ms) | HEX noCRT (ms) | FEX TSO=1 (ms) | Box64EC (ms) | HEX % Native | HEX vs FEX-1 | HEX vs Box64 | CRC |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `app_3d_rasterizer` | 32.13 | **85.56** | 101.24 | 79.52 | 156.71 | 37.6% | 0.93× | **1.83×** | EXACT |
| `app_aes128_hw` | 14.53 | **15.99** | 15.95 | 23.23 | 32.76 | **90.9%** | **1.45×** | **2.05×** | EXACT (`aes_hw=1`) |
| `app_chacha20` | 28.22 | 32.97 | 32.20 | 31.14 | 27.82 | 85.6% | 0.94× | 0.84× | EXACT |
| `app_json_sql_btree` | 16.18 | 18.27 | 17.65 | 16.46 | 19.03 | 88.6% | 0.90× | **1.04×** | EXACT |
| `app_lz4_compress` | 51.53 | **61.35** | 70.17 | 69.42 | 97.25 | 84.0% | **1.13×** | **1.59×** | EXACT |
| `branch_vtable_vm` | 35.56 | **50.51** | 52.73 | 53.69 | 73.14 | 70.4% | **1.06×** | **1.45×** | EXACT |
| `fp32_scalar_nbody` | 53.25 | **101.35** | 103.23 | 121.16 | 90.90 | 52.5% | **1.20×** | 0.90× | EXACT |
| `fp32_simd_raytrace` | 1.76 | **4.70** | 4.94 | 4.13 | 5.70 | 37.5% | 0.88× | **1.21×** | EXACT |
| `fp64_scalar_matmul` | 2.75 | 7.15 | 7.15 | 6.53 | 6.21 | 38.5% | 0.91× | 0.87× | EXACT |
| `int_crypto_hash` | 9.84 | **12.84** | 12.89 | 14.37 | 15.20 | 76.7% | **1.12×** | **1.18×** | EXACT |
| `int_simd_image` | 400.52 | 494.74 | 494.07 | 474.29 | 492.93 | 81.0% | 0.96× | 1.00× | EXACT |
| `jit_footprint` | 3.08 | **21.44** | 20.67 | 37.84 | 38.55 | 14.4% | **1.77×** | **1.80×** | EXACT |
| `mem_ptr_chase` | 286.06 | **280.95** | 288.26 | 286.49 | 285.36 | **101.8%** | **1.02×** | **1.02×** | EXACT |
| `mem_stream_unaligned` | 5.28 | **6.49** | 6.36 | 25.38 | 6.26 | 81.3% | **3.91×** | 0.96× | EXACT |
| `mt_lock_contention` | 56.32 | 105.57 | **48.92** | 63.45 | 109.84 | 53.3% | 0.60× | **1.04×** | EXACT |
| `mt_parallel_compute` | 19.18 | **22.10** | 20.50 | 24.48 | 27.38 | 86.8% | **1.11×** | **1.24×** | EXACT |
| `x87_legacy_fp` | 3.83 | **7.29** | 7.32 | 50.42 | 8.20 | 52.6% | **6.92×** | **1.12×** | EXACT |
| **Geomean (17 kernels)** | **100.0%** | **60.7% Nat** | — | — | — | **60.7%** | **1.25×** | **1.20×** | **17/17 EXACT** |

*Post-review sanity check on final `4cbeadc` (`1b51d5110b2c`) confirmed identical/improved timings after the SEH `stp`-before-increment fix: `app_aes128_hw` `15.56–15.88 ms`, `mem_stream_unaligned` `4.07–5.14 ms` (beating Native `5.28 ms`), `app_3d_rasterizer` `85.30 ms`, `branch_vtable_vm` `50.46 ms`, `int_simd_image` `494.3–494.5 ms`.*

### Sustained Thermal & Policy-Residency Energy Proxy (5 Continuous Rounds)

| Engine | Total Wall | R1 Sum | R5 Sum | R1 → R5 Drift | Peak BIG °C | Peak Skin °C (Δ) | Thermal Status | Total Policy GHz·s | BIG Mean MHz |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Native ARM64 | 52.9 s | 1,037 ms | 1,025 ms | −1.2% | 36.0 °C | 30.2 °C (+0.1) | 0 | 115.32 | 869 |
| **HEX v2 (`CRT=1`)** | 55.2 s | 1,378 ms | **1,329 ms** | **−3.6%** | **38.0 °C** | **30.7 °C (+0.2)** | **0** | **125.08** | 913 |
| HEX v2 (`CRT=0`) | 53.9 s | 1,381 ms | 1,293 ms | −6.4% | 37.0 °C | 30.4 °C (+0.1) | 0 | 123.26 | 927 |
| FEX (TSO=1) | 54.7 s | 1,371 ms | 1,421 ms | +3.6% | 37.0 °C | 30.7 °C (−0.7) | 0 | 125.55 | 945 |
| Box64EC | 54.1 s | 1,501 ms | 1,536 ms | +2.3% | 40.0 °C | 31.5 °C (+0.2) | 0 | 159.08 | 1,166 |

*(Note: `mt_lock_contention` exhibits high run-to-run big.LITTLE thread-placement variance across short 50–100 ms windows — e.g., `48.92 ms` on `hex-v2-nocrt` vs `105.57 ms` on `hex-v2`.)*

## 1. Compatibility, ISA, and 3D API probes

| Probe | Native ARM64 | `feat/hex-compat-perf` (`8eee655`) | `feat/hex-rune-v2-perf` (`4fc67be`) | FEX (TSO=1) | Box64EC |
|---|---|---|---|---|---|
| `compat_api_probe` (`CPUID` non-YMM) | `native_arm64=1` | SSE3–SSE4.2, PCLMUL, POPCNT, AES, BMI1/2 (`AVX=0`) | Baseline SSE2 (`SSE3..SSE4.2=0`, `AES=0`, `AVX=0`) | SSE3–AVX2, FMA, AES, SHA | SSE3–AVX2, FMA, AES |
| `compat_api_probe` (`MXCSR_ROUND` + `GDI_PROBE`) | PASS (`c1e154bd...`) | PASS (`c1e154bd...`) | PASS (`c1e154bd...`) | PASS (`c1e154bd...`) | PASS (`c1e154bd...`) |
| `gfx3d_api_probe` (`d3dcompiler_47.dll` 10/10 HLSL) | PASS `77.00 ms` (`e22a70a0...`) | PASS `76.24 ms` (`e22a70a0...`) | PASS (`e22a70a0...`) | PASS `100.85 ms` (`e22a70a0...`) | PASS `83.81 ms` (`e22a70a0...`) |
| `isa_sse42_bmi2.exe` (`-DTEST_SSE42_BMI`) | — (x86-64 only) | PASS `26.43 ms` (`4551def2...`) | PASS `23.95 ms` (`4551def2...`) | PASS `19.65 ms` (`4551def2...`) | PASS `24.85 ms` (`4551def2...`) |
| `isa_avx2_fma3.exe` (`-DTEST_AVX2`) | — (x86-64 only) | PASS `4.45 ms` (`ccaf89f7...`) | **FAIL** (`exit 29`) | PASS `2.55 ms` (`ccaf89f7...`) | PASS `2.35 ms` (`ccaf89f7...`) |

## 2. Pass A — `feat/hex-compat-perf` (`8eee655`) vs references (3 interleaved rounds)

All 17/17 workloads matched FEX-TSO1's deterministic 64-bit CRC bit-for-bit. (On `fp32_simd_raytrace` and `app_3d_rasterizer`, Native ARM64 produces a different CRC because Clang emits fused `FMADD`, whereas baseline x86-64 SSE2 does not.)

| Suite / Workload | Native ARM64 (ms) | **HEX `compat-perf`** (ms) | FEX TSO=1 (ms) | FEX TSO=0 (ms) | Box64EC (ms) | HEX vs FEX-TSO1 | CRC vs FEX-TSO1 |
|---|---:|---:|---:|---:|---:|---:|---|
| `cross` / `branch_vtable_vm` | 35.55 | **53.22** | 53.65 | 50.83 | 72.89 | 1.01× | EXACT |
| `cross` / `fp32_scalar_nbody` | 46.02 | **96.12** | 122.43 | 120.81 | 85.45 | 1.27× | EXACT |
| `cross` / `fp32_simd_raytrace` | 1.73 | 5.45 | 4.43 | 4.21 | 5.68 | 0.81× | EXACT |
| `cross` / `fp64_scalar_matmul` | 2.42 | **4.58** | 6.80 | 6.73 | 5.82 | 1.48× | EXACT |
| `cross` / `int_crypto_hash` | 9.86 | **12.98** | 14.39 | 14.32 | 15.29 | 1.11× | EXACT |
| `cross` / `int_simd_image` | 400.16 | 495.77 | 475.06 | 474.19 | 493.30 | 0.96× | EXACT |
| `cross` / `jit_footprint` | 3.20 | **21.42** | 33.61 | 37.74 | 28.14 | 1.57× | EXACT |
| `cross` / `mem_ptr_chase` | 287.45 | **279.80** | 289.20 | 304.57 | 283.80 | 1.03× | EXACT |
| `cross` / `mem_stream_unaligned` | 6.27 | **5.74** | 25.68 | 5.96 | 7.50 | 4.47× | EXACT |
| `cross` / `mt_lock_contention` | 43.25 | **54.31** | 116.02 | 47.38 | 112.59 | 2.14× | EXACT |
| `cross` / `mt_parallel_compute` | 27.47 | **17.17** | 23.72 | 24.52 | 27.54 | 1.38× | EXACT |
| `cross` / `x87_legacy_fp` | 3.83 | **6.94** | 50.42 | 50.42 | 8.23 | 7.26× | EXACT |
| `rw3d` / `app_3d_rasterizer` | 31.59 | 111.02 | 79.69 | 80.02 | 154.07 | 0.72× | EXACT |
| `rw3d` / `app_aes128_hw` | 15.03 | **17.89** | 23.62 | 23.22 | 32.54 | 1.32× | EXACT (`aes_hw=1`) |
| `rw3d` / `app_chacha20` | 27.88 | **31.36** | 31.61 | 32.32 | 27.88 | 1.01× | EXACT |
| `rw3d` / `app_json_sql_btree` | 18.28 | 18.49 | 16.86 | 17.39 | 18.73 | 0.91× | EXACT |
| `rw3d` / `app_lz4_compress` | 45.47 | **71.90** | 73.86 | 59.43 | 98.31 | 1.03× | EXACT |

## 3. Pass B — `feat/hex-rune-v2-perf` (`4fc67be`) vs references (3 interleaved rounds)

16/17 workloads matched FEX-TSO1's CRC bit-for-bit; `app_aes128_hw` detects `aes_hw=0` (baseline `CPUID`, no AES-NI) and returns its skip sentinel (`00000000dead0001`), so its timing is not comparable to engines executing AES-NI.

| Suite / Workload | Native ARM64 (ms) | **HEX `rune-v2-perf`** (ms) | FEX TSO=1 (ms) | Box64EC (ms) | HEX vs FEX-TSO1 | CRC vs FEX-TSO1 |
|---|---:|---:|---:|---:|---:|---|
| `cross` / `branch_vtable_vm` | 35.50 | 54.22 | 53.75 | 72.75 | 0.99× | EXACT |
| `cross` / `fp32_scalar_nbody` | 59.24 | 141.64 | 121.62 | 90.96 | 0.86× | EXACT |
| `cross` / `fp32_simd_raytrace` | 1.73 | 7.28 | 4.25 | 5.66 | 0.58× | EXACT |
| `cross` / `fp64_scalar_matmul` | 2.61 | 10.30 | 6.27 | 6.04 | 0.61× | EXACT |
| `cross` / `int_crypto_hash` | 9.80 | **14.39** | 14.41 | 15.20 | 1.00× | EXACT |
| `cross` / `int_simd_image` | 400.32 | 498.78 | 474.52 | 493.18 | 0.95× | EXACT |
| `cross` / `jit_footprint` | 2.90 | **20.70** | 33.51 | 28.32 | 1.62× | EXACT |
| `cross` / `mem_ptr_chase` | 281.78 | **269.69** | 293.50 | 284.86 | 1.09× | EXACT |
| `cross` / `mem_stream_unaligned` | 5.90 | **17.40** | 24.18 | 6.82 | 1.39× | EXACT |
| `cross` / `mt_lock_contention` | 36.54 | **75.47** | 109.08 | 110.17 | 1.45× | EXACT |
| `cross` / `mt_parallel_compute` | 18.91 | **20.14** | 34.27 | 26.34 | 1.70× | EXACT |
| `cross` / `x87_legacy_fp` | 3.81 | **11.50** | 50.39 | 8.22 | 4.38× | EXACT |
| `rw3d` / `app_3d_rasterizer` | 31.98 | 103.08 | 79.64 | 154.05 | 0.77× | EXACT |
| `rw3d` / `app_aes128_hw` | 15.83 | *skipped (`aes_hw=0`)* | 23.95 | 32.56 | N/A | SKIPPED (`aes_hw=0`) |
| `rw3d` / `app_chacha20` | 28.19 | **31.41** | 32.02 | 27.77 | 1.02× | EXACT |
| `rw3d` / `app_json_sql_btree` | 15.19 | **16.34** | 16.88 | 18.14 | 1.03× | EXACT |
| `rw3d` / `app_lz4_compress` | 50.23 | **58.45** | 75.84 | 89.38 | 1.30× | EXACT |

## Caveats

- These workloads are self-contained synthetic and small real-world C kernels (not full Direct3D/Vulkan PC games).
- Big.LITTLE core placement and thermal throttling on mobile SoCs introduce notable run-to-run variance on short multithreaded kernels (`mt_lock_contention`, `mt_parallel_compute`).
- `app_3d_rasterizer` exposes a known ARM64EC transition cost: Native ARM64 compiles `floorf()` to a single `frintm`, whereas baseline x86-64 SSE2 (`-O2`) calls `ucrtbase!floorf` across the ARM64EC boundary roughly two million times.
