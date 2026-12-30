#!/usr/bin/env bash
# Cross-compiles TRIWIZARD's supplementary C workloads and compatibility probes
# for both Win64 x86-64 and Win64 ARM64 using HEX's pinned LLVM-MinGW toolchain.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HEX_ROOT="${HEX_ROOT:-$ROOT/../hex}"
MINGW_BIN="${MINGW_BIN:-$HEX_ROOT/.toolchain/llvm-mingw/bin}"
OUT_DIR="${1:-$ROOT/.cache/cross-workloads}"

X64_CC="$MINGW_BIN/x86_64-w64-mingw32-clang"
ARM64_CC="$MINGW_BIN/aarch64-w64-mingw32-clang"

if [ ! -x "$X64_CC" ] || [ ! -x "$ARM64_CC" ]; then
    echo "error: LLVM-MinGW compilers not found in $MINGW_BIN" >&2
    echo "hint: run ./scripts/setup.sh in HEX (or set HEX_ROOT / MINGW_BIN)" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"

echo "Building cross-workloads into $OUT_DIR ..."

"$X64_CC"   -O2 "$ROOT/workloads/compat_api_probe.c"     -o "$OUT_DIR/compat_api_probe.exe"           -lgdi32 -luser32 -lwinmm
"$ARM64_CC" -O2 "$ROOT/workloads/compat_api_probe.c"     -o "$OUT_DIR/compat_api_probe-arm64.exe"     -lgdi32 -luser32 -lwinmm

"$X64_CC"   -O2 "$ROOT/workloads/cross_workload_suite.c" -o "$OUT_DIR/cross_workload_suite.exe"
"$ARM64_CC" -O2 "$ROOT/workloads/cross_workload_suite.c" -o "$OUT_DIR/cross_workload_suite-arm64.exe"

"$X64_CC"   -O2 "$ROOT/workloads/gfx3d_api_probe.c"      -o "$OUT_DIR/gfx3d_api_probe.exe"            -lgdi32 -luser32 -lopengl32
"$ARM64_CC" -O2 "$ROOT/workloads/gfx3d_api_probe.c"      -o "$OUT_DIR/gfx3d_api_probe-arm64.exe"      -lgdi32 -luser32 -lopengl32

"$X64_CC"   -O2 -msse4.2 -mbmi -mbmi2 -mpopcnt -DTEST_SSE42_BMI "$ROOT/workloads/isa_ext_probe.c" -o "$OUT_DIR/isa_sse42_bmi2.exe"
"$X64_CC"   -O2 -mavx2 -mfma -DTEST_AVX2       "$ROOT/workloads/isa_ext_probe.c" -o "$OUT_DIR/isa_avx2_fma3.exe"

"$X64_CC"   -O2 -maes                          "$ROOT/workloads/realworld_3d_suite.c" -o "$OUT_DIR/realworld_3d_suite.exe"
"$ARM64_CC" -O2 -march=armv8-a+crypto          "$ROOT/workloads/realworld_3d_suite.c" -o "$OUT_DIR/realworld_3d_suite-arm64.exe"

sha256sum "$OUT_DIR"/*.exe > "$OUT_DIR/SHA256SUMS"
echo "Built $(ls -1 "$OUT_DIR"/*.exe | wc -l) binaries."
