#!/usr/bin/env bash
# Cross-compiles TRIWIZARD's real-world 3D/DXVK/Vulkan qualification workloads
# and HEX v0.4.0 bug reproducers for Win64 x86-64 and Win64 ARM64.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HEX_ROOT="${HEX_ROOT:-$ROOT/../hex}"
MINGW_BIN="${MINGW_BIN:-$HEX_ROOT/.toolchain/llvm-mingw/bin}"
OUT_DIR="${1:-$ROOT/.cache/realworld/bin3d}"

X64_CC="$MINGW_BIN/x86_64-w64-mingw32-clang"
ARM64_CC="$MINGW_BIN/aarch64-w64-mingw32-clang"

if [ ! -x "$X64_CC" ] || [ ! -x "$ARM64_CC" ]; then
    echo "error: LLVM-MinGW compilers not found in $MINGW_BIN" >&2
    echo "hint: set HEX_ROOT or MINGW_BIN to a prepared LLVM-MinGW toolchain" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"
echo "Building real-world 3D/DXVK/Vulkan qualification binaries into $OUT_DIR ..."

"$X64_CC"   -O2 -Wall -Wextra "$ROOT/workloads/dxvk_d3d11_qual.c"     -o "$OUT_DIR/dxvk_d3d11_qual.exe"        -luuid
"$ARM64_CC" -O2 -Wall -Wextra "$ROOT/workloads/dxvk_d3d11_qual.c"     -o "$OUT_DIR/dxvk_d3d11_qual-arm64.exe"  -luuid
"$X64_CC"   -O2 -Wall -Wextra "$ROOT/workloads/vulkan_win64_qual.c"   -o "$OUT_DIR/vulkan_win64_qual.exe"
"$ARM64_CC" -O2 -Wall -Wextra "$ROOT/workloads/vulkan_win64_qual.c"   -o "$OUT_DIR/vulkan_win64_qual-arm64.exe"
"$X64_CC"   -O2 -Wall -Wextra "$ROOT/workloads/hex_realworld_repro.c" -o "$OUT_DIR/hex_realworld_repro.exe"

(cd "$OUT_DIR" && sha256sum *.exe > SHA256SUMS)
cat "$OUT_DIR/SHA256SUMS"
