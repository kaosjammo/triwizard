# Supplementary Cross-Workload, ISA, and 3D API Results (`pixel-7-pro`)

Reproduced on a physical **Pixel 7 Pro** (`pixel-7-pro`, Tensor G2 / GS201, Android 17, `host_arm64_features=lse,lrcpc,crc32,dp,crypto`) via Hangover Wine 12.0-rc3 (`android-direct`) using [`scripts/build-cross-workloads.sh`](../scripts/build-cross-workloads.sh) and [`scripts/run-cross-workloads-android.sh`](../scripts/run-cross-workloads-android.sh) (3 interleaved rounds per pass, median wall time in ms, lower is faster).

## Tested HEX binaries

| Branch | Commit | `hex.dll` SHA-256 |
|---|---|---|
| **Unified `main` (`feat/hex-unified-v2`)** | **`66aaad2` / `4cbeadc`** | `1a5fca41ad5e...` (5-round sustained) · `1b51d5110b2c...` (review-hardened final sanity & 100k forensics) |
| `feat/hex-compat-perf` (preserved experimental) | `8eee655` | `b362e79d19d0cc476cbf50cd3fe56567c0e16ccab4711f05c1e3a1505cb346e0` |
| `feat/hex-rune-v2-perf` (preserved experimental) | `4fc67be` | `eb33696408ecd7b4895a7195ccc01753d4b15dd13a492515e5bfe77815dfe9b8` |

## 0. Unified HEX v2 — 5-Round Sustained Thermal, Energy & 17-Kernel Suite (`scripts/run-sustained-thermal.sh`)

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
