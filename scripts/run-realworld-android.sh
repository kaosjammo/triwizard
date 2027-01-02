#!/usr/bin/env bash
# Runs real-world 64-bit Win64 CPU (7-Zip 24.09, FFmpeg 9.1) and 3D/DXVK/Vulkan
# qualification workloads on an unrooted ARM64 Android handset prepared via `triwizard deploy`.
#
# Usage:
#   ./scripts/run-realworld-android.sh [options]
#
# Options:
#   --serial <adb-serial>     ADB USB handset serial (or set ADB_SERIAL; never written to logs)
#   --hex-dll <path>          Local hex.dll to test (pushed as engines/hex-rw.dll)
#   --engines "<list>"        Space-separated engines (default: "native hex-v2 hex-v2-noibc fex-tso1 box64ec")
#   --vk-icd <device-path>    Optional VK_ICD_FILENAMES path on device
#   --frames <N>              3D/Vulkan frames per run (positive integer, default: 60)
#   --cache-dir <dir>         Local realworld cache dir (default: .cache/realworld)
#   --out-dir <dir>           Output logs dir (default: .cache/realworld-android-out)
#   --dry-run                 Validate arguments and print plan without downloads, builds, or adb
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

if [[ ! "$FRAMES" =~ ^[1-9][0-9]*$ ]]; then
    echo "error: --frames must be a positive integer (got '$FRAMES')" >&2
    exit 2
fi
if [ -n "$HEX_DLL" ] && [ ! -f "$HEX_DLL" ]; then
    echo "error: --hex-dll not found: $HEX_DLL" >&2
    exit 1
fi

BIN3D="$CACHE_DIR/bin3d"

if [ "$DRY_RUN" -eq 1 ]; then
    echo "DRY_RUN=1 (no downloads, builds, or adb commands issued)"
    echo "  engines:   $ENGINES"
    echo "  frames:    $FRAMES"
    echo "  vk_icd:    ${VK_ICD:-<device default>}"
    echo "  cache_dir: $CACHE_DIR"
    echo "  bin3d_dir: $BIN3D"
    echo "  hex_dll:   ${HEX_DLL:-<device staged hex.dll>}"
    exit 0
fi

if [ ! -f "$CACHE_DIR/7z-x64/7z.exe" ] || [ ! -f "$CACHE_DIR/dxvk/dxvk-3.2.1/x64/d3d11.dll" ]; then
    "$ROOT/scripts/fetch-realworld-workloads.sh" "$CACHE_DIR"
fi
if [ ! -f "$BIN3D/dxvk_d3d11_qual.exe" ]; then
    "$ROOT/scripts/build-realworld-3d.sh" "$BIN3D"
fi

# Enforce non-emulator USB physical handset for both auto-selected and explicit serials.
mapfile -t USB_DEVS < <(adb devices -l | awk 'NR>1 && $2=="device" && $1 !~ /^emulator-/ && $0 ~ /(^| )usb:/ {print $1}')
if [ -z "$SERIAL" ]; then
    if [ "${#USB_DEVS[@]}" -eq 1 ]; then
        SERIAL="${USB_DEVS[0]}"
    else
        echo "error: specify --serial or ADB_SERIAL for a USB handset (found ${#USB_DEVS[@]} USB devices)" >&2
        exit 1
    fi
else
    if [[ "$SERIAL" == emulator-* ]]; then
        echo "error: refusing emulator serial; physical USB handset required" >&2
        exit 1
    fi
    found_usb=0
    for d in "${USB_DEVS[@]}"; do
        [ "$d" = "$SERIAL" ] && found_usb=1
    done
    if [ "$found_usb" -ne 1 ]; then
        echo "error: specified device is not connected over USB transport as an authorized handset" >&2
        exit 1
    fi
fi

adb_cmd() {
    adb -s "$SERIAL" "$@"
}

sh_quote() {
    printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"
}

mkdir -p "$OUT_DIR"
TMP_REMOTE="$(mktemp "${TMPDIR:-/tmp}/tw-remote-rw.XXXXXX")"
trap 'rm -f "${TMP_REMOTE:-}"' EXIT

HEX_REMOTE_DLL="hex.dll"
if [ -n "$HEX_DLL" ]; then
    HEX_REMOTE_DLL="hex-rw.dll"
    adb_cmd push "$HEX_DLL" "/data/local/tmp/triwizard/engines/$HEX_REMOTE_DLL" >/dev/null
    adb_cmd shell "chmod 755 /data/local/tmp/triwizard/engines/$(sh_quote "$HEX_REMOTE_DLL")"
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

cat <<'REMOTE' > "$TMP_REMOTE"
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
touch -t 202311142213.20 "$drive/rw/work/corpus.bin" 2>/dev/null || true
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

adb_cmd push "$TMP_REMOTE" /data/local/tmp/triwizard/bin/rw-run.sh >/dev/null
adb_cmd shell "chmod 755 /data/local/tmp/triwizard/bin/rw-run.sh && rm -rf /data/local/tmp/triwizard/runs/rw-*"
ICD_ARG="${VK_ICD:-none}"
Q_ICD=$(sh_quote "$ICD_ARG")
Q_DLL=$(sh_quote "$HEX_REMOTE_DLL")
Q_FRAMES=$(sh_quote "$FRAMES")
CORPUS_SHA=$(sha256sum "$CACHE_DIR/fixtures/corpus.bin" | awk '{print $1}')

echo "=== 1. 7-Zip 24.09 LZMA2 ST & MT Benchmark + Round-Trip Parity ==="
for eng in $ENGINES; do
    Q_ENG=$(sh_quote "$eng")
    echo "--- 7z [$eng] ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $Q_ENG 0 $Q_ICD $Q_DLL 'C:\\rw\\7z\\7z.exe' b -mmt1 -md18 1" \
        >"$OUT_DIR/7z-b-st-$eng.log" 2>&1 || true
    grep -E '(18:|Avr:|Tot:|\[HEX\])' "$OUT_DIR/7z-b-st-$eng.log" | tr -d '\r' | tail -n 6 || true
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $Q_ENG 0 $Q_ICD $Q_DLL 'C:\\rw\\7z\\7z.exe' b -mmt4 -md18 1" \
        >"$OUT_DIR/7z-b-mt-$eng.log" 2>&1 || true
    grep -E '(18:|Avr:|Tot:|\[HEX\])' "$OUT_DIR/7z-b-mt-$eng.log" | tr -d '\r' | tail -n 6 || true
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $Q_ENG 0 $Q_ICD $Q_DLL 'C:\\rw\\7z\\7z.exe' a -t7z -m0=lzma2 -mx=5 -md=1m -mmt=1 -mtm=off -mtc=off -mta=off -y 'C:\\rw\\work\\norm.7z' 'C:\\rw\\work\\corpus.bin' && /data/local/tmp/triwizard/bin/rw-run.sh $Q_ENG 0 $Q_ICD $Q_DLL 'C:\\rw\\7z\\7z.exe' x -y '-oC:\\rw\\work\\ext' 'C:\\rw\\work\\norm.7z'" \
        >"$OUT_DIR/7z-rt-$eng.log" 2>&1 || true
    EXT_SHA=$(adb_cmd shell "sha256sum /data/local/tmp/triwizard/runs/rw-$Q_ENG/prefix/drive_c/rw/work/ext/corpus.bin 2>/dev/null" | awk '{print $1}' | tr -d '\r' || true)
    ARC_SHA=$(adb_cmd shell "sha256sum /data/local/tmp/triwizard/runs/rw-$Q_ENG/prefix/drive_c/rw/work/norm.7z 2>/dev/null" | awk '{print $1}' | tr -d '\r' || true)
    echo "7ZIP_ROUNDTRIP [$eng] extract=$( [ "$EXT_SHA" = "$CORPUS_SHA" ] && echo EXACT || echo MISMATCH ) archive_sha256=${ARC_SHA:-missing}"
done

echo "=== 2. FFmpeg 9.1 Win64 Decode (H.264 / HEVC / VP9) + Exact Framehash Parity ==="
for eng in $ENGINES; do
    [ "$eng" = native ] && continue
    Q_ENG=$(sh_quote "$eng")
    for clip in h264 hevc vp9; do
        ext=mp4; [ "$clip" = vp9 ] && ext=webm
        echo "--- ffmpeg [$eng] $clip (sse4.2) ---"
        rc=0
        adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $Q_ENG 0 $Q_ICD $Q_DLL 'C:\\rw\\ffmpeg\\ffmpeg.exe' -hide_banner -loglevel error -cpuflags sse4.2 -threads 1 -i 'C:\\rw\\work\\clip_${clip}.${ext}' -f framehash -" \
            >"$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.out" 2>"$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.err" || rc=$?
        tr -d '\r' < "$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.out" | grep -v '^#' > "$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.frames" || true
        if [ -f "$CACHE_DIR/fixtures/ref_${clip}.frames" ] && diff -q "$CACHE_DIR/fixtures/ref_${clip}.frames" "$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.frames" >/dev/null 2>&1; then
            echo "FFMPEG_PARITY [$eng] $clip=EXACT (rc=$rc)"
        else
            echo "FFMPEG_PARITY [$eng] $clip=MISMATCH (rc=$rc, lines=$(wc -l < "$OUT_DIR/ffmpeg-${clip}-sse42-${eng}.frames"))"
        fi
    done
done

echo "=== 3. D3D11 + DXVK 3.2.1 3D Render-to-Texture + SMC Qualification ==="
for eng in $ENGINES; do
    Q_ENG=$(sh_quote "$eng")
    exe='C:\rw\qual\dxvk_d3d11_qual.exe'
    use_dxvk=1
    if [ "$eng" = native ]; then
        exe='C:\rw\qual\dxvk_d3d11_qual-arm64.exe'
        use_dxvk=0
    fi
    echo "--- dxvk_d3d11_qual [$eng] dxvk=$use_dxvk ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $Q_ENG $use_dxvk $Q_ICD $Q_DLL $(sh_quote "$exe") --frames $Q_FRAMES --smc-cycles 64" \
        >"$OUT_DIR/dxvk-${eng}.log" 2>&1 || echo "RC=$?" >>"$OUT_DIR/dxvk-${eng}.log"
    grep -E '^(DXVK_|RC=|\[HEX\])' "$OUT_DIR/dxvk-${eng}.log" | tr -d '\r' | tail -n 10 || true
done

echo "=== 4. Vulkan 1.0/1.1 Win64 Compute + ARM64EC Thunk Qualification ==="
for eng in $ENGINES; do
    Q_ENG=$(sh_quote "$eng")
    exe='C:\rw\qual\vulkan_win64_qual.exe'
    [ "$eng" = native ] && exe='C:\rw\qual\vulkan_win64_qual-arm64.exe'
    echo "--- vulkan_win64_qual [$eng] ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $Q_ENG 0 $Q_ICD $Q_DLL $(sh_quote "$exe") --frames $Q_FRAMES" \
        >"$OUT_DIR/vulkan-${eng}.log" 2>&1 || echo "RC=$?" >>"$OUT_DIR/vulkan-${eng}.log"
    grep -E '^(VK_|RC=|\[HEX\])' "$OUT_DIR/vulkan-${eng}.log" | tr -d '\r' | tail -n 10 || true
done

echo "=== 5. HEX Real-World Bug Reproducer Suite ==="
for eng in $ENGINES; do
    [ "$eng" = native ] && continue
    Q_ENG=$(sh_quote "$eng")
    echo "--- hex_realworld_repro [$eng] vex-alias ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/rw-run.sh $Q_ENG 0 $Q_ICD $Q_DLL 'C:\\rw\\qual\\hex_realworld_repro.exe' vex-alias" \
        >"$OUT_DIR/repro-${eng}.log" 2>&1 || echo "RC=$?" >>"$OUT_DIR/repro-${eng}.log"
    grep -E '^(REPRO|RC=|\[HEX\])' "$OUT_DIR/repro-${eng}.log" | tr -d '\r' | tail -n 10 || true
done

echo "=== DONE (Android silicon logs in $OUT_DIR) ==="
