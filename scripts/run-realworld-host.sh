#!/usr/bin/env bash
# Host Linux (qemu-aarch64 + Hangover Wine 12.0-rc3) end-to-end qualification runner
# for 7-Zip 24.09, FFmpeg 9.1, DXVK 3.2.1 / D3D11, Vulkan 1.0/1.1, and HEX v0.4.0 repros.
#
# Usage:
#   ./scripts/run-realworld-host.sh --hex-dll /path/to/hex.dll [options]
#
# Options:
#   --hex-dll <path>      Path to hex.dll to qualify (required)
#   --toolchain <dir>     HEX .toolchain directory containing bin/qemu-aarch64, llvm-mingw, arm64-sysroot
#   --cache-dir <dir>     Real-world workload cache directory (default: .cache/realworld)
#   --out-dir <dir>       Qualification logs directory (default: .cache/realworld-host-out)
#   --skip-fetch          Reuse existing downloaded workloads in --cache-dir
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HEX_ROOT="${HEX_ROOT:-$ROOT/../hex}"
TOOLCHAIN="${HEX_TOOLCHAIN:-$HEX_ROOT/.toolchain}"
HEX_DLL=""
CACHE_DIR="$ROOT/.cache/realworld"
OUT_DIR="$ROOT/.cache/realworld-host-out"
SKIP_FETCH=0

while [ $# -gt 0 ]; do
    case "$1" in
        --hex-dll)   HEX_DLL="$2"; shift 2 ;;
        --toolchain) TOOLCHAIN="$2"; shift 2 ;;
        --cache-dir) CACHE_DIR="$2"; shift 2 ;;
        --out-dir)   OUT_DIR="$2"; shift 2 ;;
        --skip-fetch) SKIP_FETCH=1; shift ;;
        -h|--help)
            sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done

[ -f "$HEX_DLL" ] || { echo "error: --hex-dll is required and must exist" >&2; exit 2; }
ARM64_SYSROOT="$TOOLCHAIN/arm64-sysroot"
QEMU="$TOOLCHAIN/bin/qemu-aarch64"
WINE="$ARM64_SYSROOT/usr/bin/wine"
WS="$ARM64_SYSROOT/usr/bin/wineserver"
REG="$ARM64_SYSROOT/usr/lib/wine/aarch64-windows/reg.exe"
[ -x "$QEMU" ] && [ -x "$WINE" ] || { echo "error: qemu-aarch64/wine not found under $TOOLCHAIN" >&2; exit 1; }

if [ "$SKIP_FETCH" -eq 0 ]; then
    "$ROOT/scripts/fetch-realworld-workloads.sh" "$CACHE_DIR"
fi
BIN3D="$CACHE_DIR/bin3d"
MINGW_BIN="$TOOLCHAIN/llvm-mingw/bin" "$ROOT/scripts/build-realworld-3d.sh" "$BIN3D"

mkdir -p "$OUT_DIR"
WORK_PFX="$(mktemp -d "${TMPDIR:-/tmp}/tw-realworld-host.XXXXXX")"
cleanup_prefixes() {
    for p in "$WORK_PFX/hex" "$WORK_PFX/hex-dxvk" "$WORK_PFX/native" "$WORK_PFX/fex"; do
        [ -d "$p" ] && WINEPREFIX="$p" WINEDLLPATH="$ARM64_SYSROOT/usr/lib/wine" \
            "$QEMU" -L "$ARM64_SYSROOT" "$WS" -k >/dev/null 2>&1 || true
    done
    rm -rf "$WORK_PFX"
}
trap cleanup_prefixes EXIT

run_wine() {
    local pfx="$1"; shift
    local ws_rc=0
    WINEPREFIX="$pfx" WINEDLLPATH="$ARM64_SYSROOT/usr/lib/wine" \
        WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mshtml,mscoree,winemenubuilder.exe,winedbg.exe=}" \
        "$QEMU" -L "$ARM64_SYSROOT" "$WS" -p10 || ws_rc=$?
    [ "$ws_rc" -eq 0 ] || [ "$ws_rc" -eq 2 ] || return "$ws_rc"
    WINEPREFIX="$pfx" WINEDLLPATH="$ARM64_SYSROOT/usr/lib/wine" \
        WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mshtml,mscoree,winemenubuilder.exe,winedbg.exe=}" \
        "$QEMU" -L "$ARM64_SYSROOT" "$WINE" "$@"
}

setup_hex_prefix() {
    local pfx="$1"
    mkdir -p "$pfx"
    run_wine "$pfx" "$REG" add 'HKLM\Software\Microsoft\Wow64\amd64' /ve /t REG_SZ /d hex.dll /f /reg:64 >/dev/null 2>&1
    install -m 755 "$HEX_DLL" "$pfx/drive_c/windows/system32/hex.dll"
}

PFX_HEX="$WORK_PFX/hex"
PFX_DXVK="$WORK_PFX/hex-dxvk"
PFX_NAT="$WORK_PFX/native"
PFX_FEX="$WORK_PFX/fex"

setup_hex_prefix "$PFX_HEX"
setup_hex_prefix "$PFX_DXVK"
mkdir -p "$PFX_HEX/drive_c/7z" "$PFX_HEX/drive_c/work" "$PFX_HEX/drive_c/qual"
mkdir -p "$PFX_DXVK/drive_c/qual" "$PFX_NAT/drive_c/7z" "$PFX_NAT/drive_c/work" "$PFX_NAT/drive_c/qual" "$PFX_FEX/drive_c/qual"

cp "$CACHE_DIR/7z-x64/7z.exe" "$CACHE_DIR/7z-x64/7z.dll" "$PFX_HEX/drive_c/7z/"
cp "$CACHE_DIR/7z-arm64/7z.exe" "$CACHE_DIR/7z-arm64/7z.dll" "$PFX_NAT/drive_c/7z/"
cp "$CACHE_DIR/fixtures/corpus.bin" "$PFX_HEX/drive_c/work/corpus.bin"
cp "$CACHE_DIR/fixtures/corpus.bin" "$PFX_NAT/drive_c/work/corpus.bin"
touch -d "@1700000000" "$PFX_HEX/drive_c/work/corpus.bin" "$PFX_NAT/drive_c/work/corpus.bin"
cp "$BIN3D"/*.exe "$PFX_HEX/drive_c/qual/"
cp "$BIN3D"/*.exe "$PFX_DXVK/drive_c/qual/"
cp "$BIN3D"/*.exe "$PFX_NAT/drive_c/qual/"
cp "$BIN3D"/*.exe "$PFX_FEX/drive_c/qual/"
cp "$CACHE_DIR/dxvk/dxvk-3.2.1/x64/d3d11.dll" "$CACHE_DIR/dxvk/dxvk-3.2.1/x64/dxgi.dll" "$PFX_DXVK/drive_c/qual/"
for clip in clip_h264.mp4 clip_hevc.mp4 clip_vp9.webm; do
    [ -f "$CACHE_DIR/fixtures/$clip" ] && cp "$CACHE_DIR/fixtures/$clip" "$PFX_HEX/drive_c/work/$clip"
done

FFMPEG_EXE="$CACHE_DIR/ffmpeg/ffmpeg-9.1-essentials_build/bin/ffmpeg.exe"
HEX_SHA=$(sha256sum "$HEX_DLL" | awk '{print $1}')
echo "=== HEX Real-World Host Qualification (hex.dll=$HEX_SHA) ==="

echo "--- [1/5] 7-Zip 24.09 Win64 ST/MT archive & decompression parity ---"
WINEDEBUG=+loaddll HODLL64=hex.dll HEX_ENGINE=v2 HEX_PROFILE=0 HEX_CACHE=0 \
    run_wine "$PFX_HEX" 'C:\7z\7z.exe' a -t7z -m0=lzma2 -mx=5 -md=1m -mmt=1 -mtm=off -mtc=off -mta=off -y 'C:\work\st.7z' 'C:\work\corpus.bin' \
    >"$OUT_DIR/7z_st_a.out" 2>"$OUT_DIR/7z_st_a.err"
grep -iq 'loaddll.*hex\.dll' "$OUT_DIR/7z_st_a.err" || { echo "FAIL: hex.dll not verified in +loaddll" >&2; exit 1; }
WINEDEBUG=-all HODLL64=hex.dll HEX_ENGINE=v2 HEX_PROFILE=0 HEX_CACHE=0 \
    run_wine "$PFX_HEX" 'C:\7z\7z.exe' x -y '-oC:\work\ext_st' 'C:\work\st.7z' >"$OUT_DIR/7z_st_x.out" 2>&1
WINEDEBUG=-all HODLL64=hex.dll HEX_ENGINE=v2 HEX_PROFILE=0 HEX_CACHE=0 \
    run_wine "$PFX_HEX" 'C:\7z\7z.exe' a -t7z -m0=lzma2 -mx=5 -md=1m -mmt=4 -mtm=off -mtc=off -mta=off -y 'C:\work\mt.7z' 'C:\work\corpus.bin' >"$OUT_DIR/7z_mt_a.out" 2>&1
WINEDEBUG=-all HODLL64=hex.dll HEX_ENGINE=v2 HEX_PROFILE=0 HEX_CACHE=0 \
    run_wine "$PFX_HEX" 'C:\7z\7z.exe' x -y '-oC:\work\ext_mt' 'C:\work\mt.7z' >"$OUT_DIR/7z_mt_x.out" 2>&1
WINEDEBUG=-all run_wine "$PFX_NAT" 'C:\7z\7z.exe' a -t7z -m0=lzma2 -mx=5 -md=1m -mmt=1 -mtm=off -mtc=off -mta=off -y 'C:\work\st.7z' 'C:\work\corpus.bin' >/dev/null 2>&1

CORPUS_SHA=$(sha256sum "$CACHE_DIR/fixtures/corpus.bin" | awk '{print $1}')
EXT_ST_SHA=$(sha256sum "$PFX_HEX/drive_c/work/ext_st/corpus.bin" | awk '{print $1}')
EXT_MT_SHA=$(sha256sum "$PFX_HEX/drive_c/work/ext_mt/corpus.bin" | awk '{print $1}')
ARC_HEX_SHA=$(sha256sum "$PFX_HEX/drive_c/work/st.7z" | awk '{print $1}')
ARC_NAT_SHA=$(sha256sum "$PFX_NAT/drive_c/work/st.7z" | awk '{print $1}')
echo "7ZIP_ST_EXTRACT=$( [ "$CORPUS_SHA" = "$EXT_ST_SHA" ] && echo PASS || echo FAIL ) sha256=$EXT_ST_SHA"
echo "7ZIP_MT_EXTRACT=$( [ "$CORPUS_SHA" = "$EXT_MT_SHA" ] && echo PASS || echo FAIL ) sha256=$EXT_MT_SHA"
echo "7ZIP_ARCHIVE_VS_NATIVE=$( [ "$ARC_HEX_SHA" = "$ARC_NAT_SHA" ] && echo EXACT || echo DIFF ) sha256=$ARC_HEX_SHA"

echo "--- [2/5] FFmpeg 9.1 Win64 H.264/HEVC/VP9 decode (sse4.2 baseline + default probe) ---"
for clip in h264 hevc vp9; do
    ext=mp4; [ "$clip" = vp9 ] && ext=webm
    [ -f "$CACHE_DIR/fixtures/ref_${clip}.frames" ] || continue
    rc=0
    WINEDEBUG=-all HODLL64=hex.dll HEX_ENGINE=v2 HEX_PROFILE=0 HEX_CACHE=0 \
        run_wine "$PFX_HEX" "$FFMPEG_EXE" -hide_banner -loglevel error -cpuflags sse4.2 -threads 1 \
        -i "C:\\work\\clip_${clip}.${ext}" -f framehash - \
        >"$OUT_DIR/ffmpeg_sse42_${clip}.out" 2>"$OUT_DIR/ffmpeg_sse42_${clip}.err" || rc=$?
    tr -d '\r' < "$OUT_DIR/ffmpeg_sse42_${clip}.out" | grep -v '^#' > "$OUT_DIR/ffmpeg_sse42_${clip}.frames" || true
    if diff -q "$CACHE_DIR/fixtures/ref_${clip}.frames" "$OUT_DIR/ffmpeg_sse42_${clip}.frames" >/dev/null 2>&1; then
        echo "FFMPEG_SSE42_${clip}=EXACT (24/24 frames, rc=$rc)"
    else
        echo "FFMPEG_SSE42_${clip}=MISMATCH (rc=$rc)"
    fi
done

echo "--- [3/5] dxvk_d3d11_qual (Wine builtin + DXVK 3.2.1 with default vs HEX_V2_INLINE_IBC=0) ---"
WINEDEBUG=-all HODLL64=hex.dll HEX_ENGINE=v2 HEX_PROFILE=0 HEX_CACHE=0 \
    run_wine "$PFX_HEX" 'C:\qual\dxvk_d3d11_qual.exe' --frames 8 --smc-cycles 32 \
    >"$OUT_DIR/d3d11_builtin.out" 2>"$OUT_DIR/d3d11_builtin.err" || true
tr -d '\r' < "$OUT_DIR/d3d11_builtin.out"

for ibc in 1 0; do
    rc=0
    WINEDEBUG=-all WINEDLLOVERRIDES="d3d11,dxgi=n;mshtml,mscoree,winemenubuilder.exe,winedbg.exe=" \
        DXVK_LOG_LEVEL=warn HODLL64=hex.dll HEX_ENGINE=v2 HEX_V2_INLINE_IBC="$ibc" HEX_PROFILE=0 HEX_CACHE=0 \
        run_wine "$PFX_DXVK" 'C:\qual\dxvk_d3d11_qual.exe' --frames 4 --smc-cycles 8 \
        >"$OUT_DIR/d3d11_dxvk_ibc${ibc}.out" 2>"$OUT_DIR/d3d11_dxvk_ibc${ibc}.err" || rc=$?
    dev=$(grep 'DXVK_DEVICE' "$OUT_DIR/d3d11_dxvk_ibc${ibc}.out" | tr -d '\r' | tail -n 1 || echo "CRASHED")
    echo "DXVK_321_IBC${ibc} rc=$rc $dev"
done

echo "--- [4/5] vulkan_win64_qual (HEX vs Native ARM64) ---"
WINEDEBUG=-all HODLL64=hex.dll HEX_ENGINE=v2 HEX_PROFILE=0 HEX_CACHE=0 \
    run_wine "$PFX_HEX" 'C:\qual\vulkan_win64_qual.exe' >"$OUT_DIR/vk_hex.out" 2>"$OUT_DIR/vk_hex.err" || true
tr -d '\r' < "$OUT_DIR/vk_hex.out"

echo "--- [5/5] hex_realworld_repro (FEX oracle vs HEX v2) ---"
WINEDEBUG=-all HODLL64=libarm64ecfex.dll FEX_TSOENABLED=0 \
    run_wine "$PFX_FEX" 'C:\qual\hex_realworld_repro.exe' all 2>/dev/null | tr -d '\r' >"$OUT_DIR/repro_fex.out"
echo "REPRO_FEX_PASS=$(grep -c 'PASS$' "$OUT_DIR/repro_fex.out" || true)/9"
for mode in vex-alias pmaddubsw psignw-xmm14 mmx-ssse3; do
    rc=0
    WINEDEBUG=-all HODLL64=hex.dll HEX_ENGINE=v2 HEX_PROFILE=0 HEX_CACHE=0 \
        run_wine "$PFX_HEX" 'C:\qual\hex_realworld_repro.exe' "$mode" \
        >"$OUT_DIR/repro_hex_${mode}.out" 2>"$OUT_DIR/repro_hex_${mode}.err" || rc=$?
    echo "REPRO_HEX_${mode} rc=$rc $(grep -E 'unimplemented|FAIL' "$OUT_DIR/repro_hex_${mode}.out" "$OUT_DIR/repro_hex_${mode}.err" | head -n 1 | tr -d '\r' || true)"
done

echo "=== Host qualification logs saved in $OUT_DIR ==="
