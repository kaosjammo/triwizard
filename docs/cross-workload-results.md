# Supplementary Cross-Workload, ISA, and 3D API Results (`pixel-7-pro`)

Reproduced on a physical **Pixel 7 Pro** (`pixel-7-pro`, Tensor G2 / GS201, Android 17, `host_arm64_features=lse,lrcpc,crc32,dp,crypto`) via Hangover Wine 12.0-rc3 (`android-direct`) using [`scripts/build-cross-workloads.sh`](../scripts/build-cross-workloads.sh) and [`scripts/run-cross-workloads-android.sh`](../scripts/run-cross-workloads-android.sh) (3 interleaved rounds per pass, median wall time in ms, lower is faster).

## Tested HEX binaries

| Branch | Commit | `hex.dll` SHA-256 |
|---|---|---|
| `feat/hex-compat-perf` | `8eee655` | `b362e79d19d0cc476cbf50cd3fe56567c0e16ccab4711f05c1e3a1505cb346e0` |
| `feat/hex-rune-v2-perf` | `4fc67be` | `eb33696408ecd7b4895a7195ccc01753d4b15dd13a492515e5bfe77815dfe9b8` |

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
