# Real-World 64-Bit Win64 & 3D/DXVK/Vulkan Qualification Suite

This suite extends TRIWIZARD beyond OpenTTD 16.0 and the 17 standalone C kernels to pinned open-source 64-bit Windows applications and live Direct3D 11 (DXVK 3.2.1) + Vulkan 1.0/1.1 workloads.

## Workloads

- **7-Zip 24.09 (`7z2409-x64.exe` & `7z2409-arm64.exe`)**: Deterministic LZMA2 single-thread (`-mmt=1`) and multi-thread (`-mmt=4`) compression/decompression round-trip parity plus built-in `7z b` MIPS benchmark.
- **FFmpeg 9.1 (`ffmpeg-9.1-essentials_build.7z`)**: Deterministic H.264, HEVC, and VP9 software decode (`-f framehash` bit-for-bit parity vs native Linux `ffmpeg`) plus `mpeg4` / `libx264` encode exercising hand-written x86-64 SSSE3/SSE4.2/AVX2/FMA3 assembly.
- **`workloads/dxvk_d3d11_qual.c` + DXVK 3.2.1 (`d3d11.dll`, `dxgi.dll`)**: Compiles 5+1 HLSL 5.0 shader variants via `d3dcompiler_47.dll`, runs 64 cycles of `VirtualProtect`+`FlushInstructionCache` SMC dynamic codegen stress, and drives an offscreen 3D render-to-texture D3D11/DXVK pipeline with mid-run shader compilation stutter, `p50`/`p95`/`p99` frame pacing, and deterministic RGBA framebuffer CRC-64 readback.
- **`workloads/vulkan_win64_qual.c`**: Loads `vulkan-1.dll`, measures `winevulkan` ARM64EC thunk crossing rate, and executes a `spirv-val`-verified Vulkan 1.0 compute shader across 60 frames with `p50`/`p95`/`p99` latency and CPU-vs-GPU CRC-64 parity.
- **`workloads/hex_realworld_repro.c`**: 9-case deterministic Win64 x86-64 reproducer covering every HEX `v0.4.0` (`c5a34b6`) bug uncovered by FFmpeg 9.1 (`Vpmaddwd`/`Vpack*` `xmm13` scratch clobber, legacy `PMADDUBSW`, spilled `PSIGNW xmm14`, and MMX `PSHUFB`/`PMULHRSW`).

## Quick Start

```bash
# Fetch SHA-256-pinned workloads & generate deterministic corpus + video fixtures
./scripts/fetch-realworld-workloads.sh

# Cross-compile Win64 x86-64 and ARM64 3D/Vulkan/repro binaries
./scripts/build-realworld-3d.sh

# End-to-end host qualification (qemu-aarch64 + Hangover Wine 12.0-rc3)
./scripts/run-realworld-host.sh --hex-dll <path/to/hex.dll>

# Dry-run check for Android silicon runner (no ADB invoked)
./scripts/run-realworld-android.sh --dry-run --hex-dll <path/to/hex.dll>

# Physical Pixel 7 Pro / Android silicon qualification (after exclusive device lock)
./scripts/run-realworld-android.sh --hex-dll <path/to/hex.dll> --frames 60
```

## Host Verification Summary (`qemu-aarch64` + Hangover Wine 12.0-rc3, HEX `v0.4.0` `c5a34b6`)

- **7-Zip 24.09**: PASS (ST & MT extract exact; normalized `.7z` archive SHA-256 `fecfd13fa4a6...` bit-identical to Native ARM64; `7z b` ST `813 MIPS`, MT `1898 MIPS`).
- **FFmpeg 9.1**: PASS 24/24 exact framehashes on `-cpuflags 0`/`sse2`/`sse4.2` across H.264/HEVC/VP9 and `-cpuflags avx2` on H.264; **FAIL** on default CPUID (`rc=29`, unimplemented `PMADDUBSW` / MMX `PSHUFB`), **SILENT CORRUPTION** on HEVC/VP9 `-cpuflags avx`/`avx2` (`isa.rs:2279-2323` `xmm13` clobber), and **FAIL** on `libx264` (`rc=29`, `rip=0x0` isolated to `HEX_V2_TRACE=1`, passes with `HEX_V2_TRACE=0`).
- **DXVK 3.2.1 (`d3d11.dll` + `dxgi.dll`)**: **FAIL** (`SIGSEGV`, `rc=139`) under default HEX `v2` due to `wine.rs:288` `misalign_healed` vs `HEX_V2_INLINE_IBC=1`; **PASS** (`rc=0`) with `HEX_V2_INLINE_IBC=0` or `HEX_ENGINE=stage3a` or FEX. Full GPU hardware render-to-texture & Vulkan compute metrics are **PENDING** physical Pixel 7 Pro silicon execution.
