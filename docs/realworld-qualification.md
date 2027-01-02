# Real-World 64-Bit Win64 & 3D/DXVK/Vulkan Qualification Suite

This suite extends TRIWIZARD beyond OpenTTD 16.0 and the 17 standalone C kernels to pinned open-source 64-bit Windows applications and live Direct3D 11 (DXVK 3.2.1) + Vulkan 1.0/1.1 workloads.

## Workloads

- **7-Zip 24.09 (`7z2409-x64.exe` & `7z2409-arm64.exe`)**: Deterministic LZMA2 single-thread (`-mmt=1`) and multi-thread (`-mmt=4`) compression/decompression round-trip parity plus built-in `7z b` MIPS benchmark.
- **FFmpeg 9.1 (`ffmpeg-9.1-essentials_build.7z`)**: Deterministic H.264, HEVC, and VP9 software decode (`-f framehash` bit-for-bit parity vs native Linux `ffmpeg`) plus `mpeg4` / `libx264` encode exercising hand-written x86-64 SSSE3/SSE4.2/AVX2/FMA3 assembly.
- **`workloads/dxvk_d3d11_qual.c` + DXVK 3.2.1 (`d3d11.dll`, `dxgi.dll`)**: Compiles 5+1 HLSL 5.0 shader variants via `d3dcompiler_47.dll`, runs 64 cycles of `VirtualProtect`+`FlushInstructionCache` SMC dynamic codegen stress, and drives an offscreen 3D render-to-texture D3D11/DXVK pipeline with mid-run shader compilation stutter, `p50`/`p95`/`p99` frame pacing, and deterministic RGBA framebuffer CRC-64 readback.
- **`workloads/vulkan_win64_qual.c`**: Loads `vulkan-1.dll`, measures `winevulkan` ARM64EC thunk crossing rate, and executes a `spirv-val`-verified Vulkan 1.0 compute shader across 60 frames (with explicit `vkCmdPipelineBarrier` synchronization between dispatches and CPU oracle computation outside timed GPU frames) with `p50`/`p95`/`p99` latency and CPU-vs-GPU CRC-64 parity.
- **`workloads/hex_realworld_repro.c`**: 9-case deterministic Win64 x86-64 reproducer covering every HEX `v0.4.0` (`c5a34b6`) bug uncovered by FFmpeg 9.1 (`Vpmaddwd`/`Vpack*` `xmm13` scratch clobber, legacy `PMADDUBSW`, spilled `PSIGNW xmm14`, and MMX `PSHUFB`/`PMULHRSW`).

## Quick Start

```bash
# Fetch SHA-256-pinned workloads & generate deterministic corpus + video fixtures
./scripts/fetch-realworld-workloads.sh

# Cross-compile Win64 x86-64 and ARM64 3D/Vulkan/repro binaries into .cache/realworld/bin3d
./scripts/build-realworld-3d.sh

# End-to-end host qualification (qemu-aarch64 + Hangover Wine 12.0-rc3)
./scripts/run-realworld-host.sh --hex-dll <path/to/hex.dll>

# Dry-run check for Android silicon runner (no downloads, builds, or ADB)
./scripts/run-realworld-android.sh --dry-run --hex-dll <path/to/hex.dll>

# Physical Pixel 7 Pro / Android USB handset qualification
./scripts/run-realworld-android.sh --hex-dll <path/to/hex.dll> --frames 60
```

## Verification Summary (`HEX v0.5.1` `5a70725` vs `v0.4.0` `c5a34b6` on Pixel 7 Pro)

All physical silicon measurements below were captured on `pixel-7-pro` (Tensor G2 / GS201, Android 17, unrooted `android-direct` Hangover Wine 12.0-rc3) with `HEX v0.5.1` (`5a70725`, `hex.dll` SHA-256 `c8f7086737df`, `CODEGEN_REV = 91`, default `HEX_ENGINE=v2`, `HEX_V2_TRACE=1`, `HEX_V2_INLINE_IBC=1`, `HEX_CACHE=1`).

| Workload | `HEX v0.4.0` (`c5a34b6`) | **`HEX v0.5.1` (`c8f7086737df`)** | FEX (TSO=1) | Box64EC | Native ARM64 |
|---|---|---|---|---|---|
| `hex_realworld_repro.exe all` | 0/9 FAIL | **9/9 PASS** | 9/9 PASS | 9/9 PASS | — |
| **FFmpeg 9.1 default CPUID** (H.264 / HEVC / VP9) | 0/3 FAIL (`rc=29`) | **3/3 24/24 EXACT** (`7.47 / 7.49 / 7.32 s`, `rc=0`) | 3/3 EXACT (`7.34 / 7.55 / 7.51 s`) | 3/3 EXACT (`7.65 / 7.44 / 7.61 s`) | — |
| **FFmpeg 9.1 `-cpuflags avx2`** (H.264 / HEVC / VP9) | H.264 PASS; **HEVC & VP9 24/24 CORRUPT** | **3/3 24/24 EXACT** (`7.21 / 7.21 / 7.28 s`, `rc=0`) | — | — | — |
| **FFmpeg 9.1 `libx264` encode** (`HEX_V2_TRACE=1`) | FAIL (`rip=0x0`) | **PASS (`rc=0`, `7.86 s`, `45,315 B`, exact MP4 SHA-256 `c53f8dd40403...`)** | PASS (`7.93 s`, `c53f8dd40403...`) | PASS (`7.90 s`, `c53f8dd40403...`) | — |
| **DXVK 3.2.1 + `dxvk_d3d11_qual`** (`HEX_V2_INLINE_IBC=1`) | Host `SIGSEGV` (`rc=139`); silicon `NO_GPU_ICD` | **PASS (`rc=0`)**: HLSL 5/5 (`14.70 ms` / `1.68 ms`), SMC 64/64 (`p50=16.20 us`, `p99=155.71 us`), DXVK init `35.87 ms` (`NO_GPU_ICD`) | PASS: HLSL `25.58 ms`, SMC `p50=76.70 us / p99=170.63 us`, init `50.59 ms` (`NO_GPU_ICD`) | PASS: HLSL `31.25 ms`, SMC `p50=26.60 us / p99=1346.37 us`, init `39.80 ms` (`NO_GPU_ICD`) | PASS: HLSL `18.26 ms`, SMC `p50=5.20 us / p99=12.69 us`, init `3.09 ms` (`NO_GPU_ICD`) |
| **7-Zip 24.09 ST (`-mmt1 -md18`)** | 5,648 MIPS | **5,656 MIPS** (**75.0%** Native) | 5,501 MIPS (73.0%) | 5,377 MIPS (71.3%) | 7,538 MIPS |
| **7-Zip 24.09 MT (`-mmt4 -md18`)** | 13,104 MIPS | **13,224 MIPS** (**65.6%** Native) | 14,419 MIPS (71.6%) | 14,824 MIPS (73.6%) | 20,152 MIPS |
| **7-Zip 24.09 round-trip `.7z` parity** | EXACT | **EXACT** (`.7z` `fecfd13fa4a6...`, corpus `6172dc3a2c68...`) | EXACT (`fecfd13fa4a6...`) | EXACT (`fecfd13fa4a6...`) | EXACT (`fecfd13fa4a6...`) |

- **17-kernel 5-round sustained regression check (`pixel-7-pro`, 20 s cooldown)**: `HEX v0.5.1` (`c8f7086737df`) achieved **17/17 bit-exact x86-64 CRCs**, **`74.36%` of Native ARM64 geomean** (`+1.71 pp` vs `v0.5.0`'s `72.65%`; `70.75%` with `HEX_CRT_INTRINSICS=0`), **`39.46 GHz·s`** policy energy (`−0.90 GHz·s` vs `v0.5.0`'s `40.36 GHz·s`), **`+1.0%` R1→R5 drift**, peak BIG `43.0 °C`, and `Thermal Status = 0` — confirming zero throughput or energy regression versus `v0.5.0`.
- **Hardware GPU ICD caveat**: `vulkan_win64_qual` (`VK_LOADER status=LOADED`, `VK_DEVICE status=NO_ICD create_instance_res=-3`) and DXVK 3.2.1 (`NO_GPU_ICD`) confirm that live Mali-G710 hardware GPU rendering and Vulkan compute remain gated on a glibc/Bionic Mali-G710 Vulkan ICD bridge (tracked separately).
