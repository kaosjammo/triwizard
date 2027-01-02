#!/usr/bin/env bash
# Runs real-world 64-bit Win64 CPU (7-Zip 24.09, FFmpeg 9.1) and 3D/DXVK/Vulkan
# qualification workloads on an unrooted ARM64 Android handset prepared via `triwizard deploy`.
#
# Usage:
#   ./scripts/run-realworld-android.sh [options]
#
# Options:
#   --serial <adb-serial>     ADB device serial (or set ADB_SERIAL; never written to logs)
#   --hex-dll <path>          Local hex.dll to test (pushed as engines/hex-rw.dll)
#   --engines "<list>"        Space-separated engines (default: "native hex-v2 hex-v2-noibc fex-tso1 box64ec")
#   --vk-icd <device-path>    Optional VK_ICD_FILENAMES path on device (e.g. Turnip/system Vulkan ICD)
#   --frames <N>              3D/Vulkan frames per run (default: 60)
#   --cache-dir <dir>         Local realworld cache dir (default: .cache/realworld)
#   --out-dir <dir>           Output logs dir (default: .cache/realworld-android-out)
#   --dry-run                 Validate local inputs and print execution plan without invoking adb
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE_DIR="$ROOT/.cache/realworld"
OUT_DIR="$ROOT/.cache/realworld-android-out"
SERIAL="${ADB_SERIAL:-}"
HEX_DLL=""
ENGINES="native hex-v2 hex-v2-noibc fex-tso1 box64ec"
VK_ICD=""
FRAMES=60
DRY_RUN=0

while [ $# -gt 0 ]; do
    case "$1" in
        --serial)    SERIAL="$2"; shift 2 ;;
        --hex-dll)   HEX_DLL="$2"; shift 2 ;;
        --engines)   ENGINES="$2"; shift 2 ;;
        --vk-icd)    VK_ICD="$2"; shift 2 ;;
        --frames)    FRAMES="$2"; shift 2 ;;
        --cache-dir) CACHE_DIR="$2"; shift 2 ;;
        --out-dir)   OUT_DIR="$2"; shift 2 ;;
        --dry-run)   DRY_RUN=1; shift ;;
        -h|--help)
            sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done

BIN3D="$CACHE_DIR/bin3d"
if [ ! -f "$CACHE_DIR/7z-x64/7z.exe" ] || [ ! -f "$CACHE_DIR/dxvk/dxvk-3.2.1/x64/d3d11.dll" ]; then
    "$ROOT/scripts/fetch-realworld-workloads.sh" "$CACHE_DIR"
fi
if [ ! -f "$BIN3D/dxvk_d3d11_qual.exe" ]; then
    "$ROOT/scripts/build-realworld-3d.sh" "$BIN3D"
fi

if [ "$DRY_RUN" -eq 1 ]; then
    echo "DRY_RUN=1 (no adb commands issued)"
    echo "  engines:   $ENGINES"
    echo "  frames:    $FRAMES"
    echo "  vk_icd:    ${VK_ICD:-<device default>}"
    echo "  cache_dir: $CACHE_DIR"
    echo "  hex_dll:   ${HEX_DLL:-<device staged hex.dll>}"
    exit 0
fi

if [ -z "$SERIAL" ]; then
    mapfile -t DEVS < <(adb devices | awk 'NR>1 && $2=="device" && $1 !~ /^emulator-/ {print $1}')
    if [ "${#DEVS[@]}" -eq 1 ]; then
        SERIAL="${DEVS[0]}"
    else
        echo "error: specify --serial or ADB_SERIAL (found ${#DEVS[@]} non-emulator adb devices)" >&2
        exit 1
    fi
fi

adb_cmd() {
    adb -s "$SERIAL" "$@"
}

mkdir -p "$OUT_DIR"

HEX_REMOTE_DLL="hex.dll"
if [ -n "$HEX_DLL" ]; then
    [ -f "$HEX_DLL" ] || { echo "error: --hex-dll not found: $HEX_DLL" >&2; exit 1; }
    HEX_REMOTE_DLL="hex-rw.dll"
    adb_cmd push "$HEX_DLL" "/data/local/tmp/triwizard/engines/$HEX_REMOTE_DLL" >/dev/null
    adb_cmd shell "chmod 755 /data/local/tmp/triwizard/engines/$HEX_REMOTE_DLL"
fi

REMOTE_RW="/data/local/tmp/triwizard/work/realworld"
adb_cmd shell "mkdir -p $REMOTE_RW/7z-x64 $REMOTE_RW/7z-arm64 $REMOTE_RW/ffmpeg $REMOTE_RW/dxvk $REMOTE_RW/bin3d $REMOTE_RW/fixtures"

adb_cmd push "$CACHE_DIR/7z-x64/7z.exe" "$CACHE_DIR/7z-x64/7z.dll" "$REMOTE_RW/7z-x64/" >/dev/null
adb_cmd push "$CACHE_DIR/7z-arm64/7z.exe" "$CACHE_DIR/7z-arm64/7z.dll" "$REMOTE_RW/7z-arm64/" >/dev/null
adb_cmd push "$CACHE_DIR/ffmpeg/ffmpeg-9.1-essentials_build/bin/ffmpeg.exe" "$REMOTE_RW/ffmpeg/" >/dev/null
adb_cmd push "$CACHE_DIR/dxvk/dxvk-3.2.1/x64/d3d11.dll" "$CACHE_DIR/dxvk/dxvk-3.2.1/x64/dxgi.dll" "$REMOTE_RW/dxvk/" >/dev/null
for exe in "$BIN3D"/*.exe; do
    adb_cmd push "$exe" "$REMOTE_RW/bin3d/$(basename "$exe")" >/dev/null
done
for fix in corpus.bin clip_h264.mp4 clip_hevc.mp4 clip_vp9.webm; do
    [ -f "$CACHE_DIR/fixtures/$fix" ] && adb_cmd push "$CACHE_DIR/fixtures/$fix" "$REMOTE_RW/fixtures/$fix" >/dev/null
done

cat <<'REMOTE' > "$OUT_DIR/remote_rw_run.sh"
#!/system/bin/sh
set -eu
root=/data/local/tmp/triwizard
sys=$root/sys
bin=$root/bin
lib=$sys/usr/lib/aarch64-linux-gnu
ld=$lib/ld-linux-aarch64.so.1
rw=$root/work/realworld

engine=$1
use_dxvk=$2
vk_icd=$3
hex_dll=$4
exe_win=$5
shift 5 || true

unset HODLL64 HEX_ENGINE HEX_PROFILE HEX_V2_INLINE_IBC HEX_V2_TRACE HEX_CACHE FEX_TSOENABLED
case "$engine" in
    native)
        lane=$root/runs/rw-native
        ;;
    hex-v2)
        lane=$root/runs/rw-hex-v2
        dll=$hex_dll
        export HODLL64=$dll HEX_ENGINE=v2 HEX_CACHE=1
        ;;
    hex-v2-noibc)
        lane=$root/runs/rw-hex-v2-noibc
        dll=$hex_dll
        export HODLL64=$dll HEX_ENGINE=v2 HEX_V2_INLINE_IBC=0 HEX_CACHE=1
        ;;
    fex-tso1)
        lane=$root/runs/rw-fex-tso1
        dll=libarm64ecfex.dll
        export HODLL64=$dll FEX_TSOENABLED=1
        ;;
    box64ec)
        lane=$root/runs/rw-box64ec
        dll=libarm64ecbox64.dll
        export HODLL64=$dll
        ;;
    *) echo "unknown engine $engine" >&2; exit 64 ;;
esac

drive=$lane/prefix/drive_c
mkdir -p "$drive/windows/system32" "$drive/rw/7z" "$drive/rw/ffmpeg" "$drive/rw/qual" "$drive/rw/work" "$lane/home" "$lane/tmp"
if [ "$engine" != native ]; then
    cp "$root/engines/$dll" "$drive/windows/system32/$dll"
    cp "$rw/7z-x64/"* "$drive/rw/7z/"
else
    cp "$rw/7z-arm64/"* "$drive/rw/7z/"
fi
cp "$rw/ffmpeg/ffmpeg.exe" "$drive/rw/ffmpeg/"
cp "$rw/bin3d/"*.exe "$drive/rw/qual/"
cp "$rw/fixtures/"* "$drive/rw/work/"
if [ "$use_dxvk" = 1 ]; then
    cp "$rw/dxvk/d3d11.dll" "$rw/dxvk/dxgi.dll" "$drive/rw/qual/"
    export WINEDLLOVERRIDES="d3d11,dxgi=n;mscoree,mshtml,winemenubuilder.exe,winedbg.exe="
    export DXVK_LOG_LEVEL=warn DXVK_HUD=0
else
    rm -f "$drive/rw/qual/d3d11.dll" "$drive/rw/qual/dxgi.dll"
    export WINEDLLOVERRIDES="mscoree,mshtml,winemenubuilder.exe,winedbg.exe="
fi
if [ -n "$vk_icd" ] && [ "$vk_icd" != "none" ]; then
    export VK_ICD_FILENAMES="$vk_icd"
fi

export HOME=$lane/home TMPDIR=$lane/tmp WINEPREFIX=$lane/prefix
export WINESERVER=$bin/wineserver WINELOADERNOEXEC=1 WINELOADER=$sys/usr/bin/wine
export TRIWIZARD_FAKE_EXE=$WINELOADER
export LANG=C TZ=UTC WINEDEBUG=-all

cd "$drive"
exec "$ld" --preload "$bin/libtriwizard_android.so" --argv0 "$WINELOADER" \
    --library-path "$lib:$sys/usr/lib/wine/aarch64-unix" "$WINELOADER" "$exe_win" "$@"
REMOTE

adb_cmd push "$OUT_DIR/remote_rw_run.sh" /data/local/tmp/triwizard/bin/rw-run.sh >/dev/null
adb_cmd shell "chmod 755 /data/local/tmp/triwizard/bin/rw-run.sh && rm -rf /data/local/tmp/triwizard/runs/rw-*"
ICD_ARG="${VK_ICD:-none}"

echo "=== 1. 7-Zip 24.09 LZMA2 ST & MT Benchmark + Round-Trip Parity ==="
for eng in $ENGINES; do
    echo "--- 7z [$eng] ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $eng 0 '$ICD_ARG' '$HEX_REMOTE_DLL' 'C:\\rw\\7z\\7z.exe' b -mmt1 -md18 1" \
        >"$OUT_DIR/7z-b-st-$eng.log" 2>&1 || true
    grep -E '(18:|Avr:|Tot:|\[HEX\])' "$OUT_DIR/7z-b-st-$eng.log" | tail -n 6 || true
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $eng 0 '$ICD_ARG' '$HEX_REMOTE_DLL' 'C:\\rw\\7z\\7z.exe' b -mmt4 -md18 1" \
        >"$OUT_DIR/7z-b-mt-$eng.log" 2>&1 || true
    grep -E '(18:|Avr:|Tot:|\[HEX\])' "$OUT_DIR/7z-b-mt-$eng.log" | tail -n 6 || true
done

echo "=== 2. FFmpeg 9.1 Win64 Decode (H.264 / HEVC / VP9) ==="
for eng in $ENGINES; do
    [ "$eng" = native ] && continue
    for clip in h264 hevc vp9; do
        ext=mp4; [ "$clip" = vp9 ] && ext=webm
        echo "--- ffmpeg [$eng] $clip (sse4.2) ---"
        adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $eng 0 '$ICD_ARG' '$HEX_REMOTE_DLL' 'C:\\rw\\ffmpeg\\ffmpeg.exe' -hide_banner -loglevel error -cpuflags sse4.2 -threads 1 -i 'C:\\rw\\work\\clip_${clip}.${ext}' -f framehash -" \
            >"$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.log" 2>&1 || echo "RC=$?" >>"$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.log"
        grep -E '(RC=|unimplemented|unreadable|\[HEX\]|0,         23)' "$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.log" | tail -n 5 || true
    done
done

echo "=== 3. D3D11 + DXVK 3.2.1 3D Render-to-Texture + SMC Qualification ==="
for eng in $ENGINES; do
    exe='C:\rw\qual\dxvk_d3d11_qual.exe'
    use_dxvk=1
    if [ "$eng" = native ]; then
        exe='C:\rw\qual\dxvk_d3d11_qual-arm64.exe'
        use_dxvk=0
    fi
    echo "--- dxvk_d3d11_qual [$eng] dxvk=$use_dxvk ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $eng $use_dxvk '$ICD_ARG' '$HEX_REMOTE_DLL' '$exe' --frames $FRAMES --smc-cycles 64" \
        >"$OUT_DIR/dxvk-${eng}.log" 2>&1 || echo "RC=$?" >>"$OUT_DIR/dxvk-${eng}.log"
    grep -E '^(DXVK_|RC=|\[HEX\])' "$OUT_DIR/dxvk-${eng}.log" | tail -n 10 || true
done

echo "=== 4. Vulkan 1.0/1.1 Win64 Compute + ARM64EC Thunk Qualification ==="
for eng in $ENGINES; do
    exe='C:\rw\qual\vulkan_win64_qual.exe'
    [ "$eng" = native ] && exe='C:\rw\qual\vulkan_win64_qual-arm64.exe'
    echo "--- vulkan_win64_qual [$eng] ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $eng 0 '$ICD_ARG' '$HEX_REMOTE_DLL' '$exe' --frames $FRAMES" \
        >"$OUT_DIR/vulkan-${eng}.log" 2>&1 || echo "RC=$?" >>"$OUT_DIR/vulkan-${eng}.log"
    grep -E '^(VK_|RC=|\[HEX\])' "$OUT_DIR/vulkan-${eng}.log" | tail -n 10 || true
done

echo "=== 5. HEX Real-World Bug Reproducer Suite ==="
for eng in $ENGINES; do
    [ "$eng" = native ] && continue
    echo "--- hex_realworld_repro [$eng] vex-alias ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $eng 0 '$ICD_ARG' '$HEX_REMOTE_DLL' 'C:\\rw\\qual\\hex_realworld_repro.exe' vex-alias" \
        >"$OUT_DIR/repro-${eng}.log" 2>&1 || echo "RC=$?" >>"$OUT_DIR/repro-${eng}.log"
    grep -E '^(REPRO|RC=|\[HEX\])' "$OUT_DIR/repro-${eng}.log" | tail -n 10 || true
done

rm -f "$OUT_DIR/remote_rw_run.sh"
echo "=== DONE (Android silicon logs in $OUT_DIR) ==="
