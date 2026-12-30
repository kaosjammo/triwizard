#!/usr/bin/env bash
# Runs TRIWIZARD's supplementary cross-workload, realworld-3D, ISA, and API probes
# on an unrooted ARM64 Android handset previously prepared via `triwizard deploy`.
#
# Usage:
#   ./scripts/run-cross-workloads-android.sh [options]
#
# Options:
#   --serial <adb-serial>     ADB device serial (or set ADB_SERIAL; auto-selects if unambiguous)
#   --hex-dll <path>          Optional local hex.dll to test (pushed as engines/hex-cross.dll)
#   --engines "<list>"        Space-separated engines (default: "native hex-v2 fex-tso1 fex-tso0 box64ec")
#   --rounds <N>              Interleaved timing rounds (default: 3)
#   --out-dir <dir>           Output directory for logs (default: .cache/cross-workloads-out)
#   --profile                 Also run per-workload HEX_PROFILE=1 diagnostics
#   --rebuild                 Force rebuilding cross-workload binaries before pushing
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN_DIR="$ROOT/.cache/cross-workloads"
OUT_DIR="$ROOT/.cache/cross-workloads-out"
SERIAL="${ADB_SERIAL:-}"
HEX_DLL=""
ENGINES="native hex-v2 fex-tso1 fex-tso0 box64ec"
ROUNDS=3
DO_PROFILE=0
REBUILD=0

while [ $# -gt 0 ]; do
    case "$1" in
        --serial)   SERIAL="$2"; shift 2 ;;
        --hex-dll)  HEX_DLL="$2"; shift 2 ;;
        --engines)  ENGINES="$2"; shift 2 ;;
        --rounds)   ROUNDS="$2"; shift 2 ;;
        --out-dir)  OUT_DIR="$2"; shift 2 ;;
        --profile)  DO_PROFILE=1; shift ;;
        --rebuild)  REBUILD=1; shift ;;
        -h|--help)
            sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done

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

if [ "$REBUILD" -eq 1 ] || [ ! -f "$BIN_DIR/realworld_3d_suite.exe" ]; then
    "$ROOT/scripts/build-cross-workloads.sh" "$BIN_DIR"
fi

mkdir -p "$OUT_DIR"

HEX_REMOTE_DLL="hex.dll"
if [ -n "$HEX_DLL" ]; then
    if [ ! -f "$HEX_DLL" ]; then
        echo "error: --hex-dll not found: $HEX_DLL" >&2
        exit 1
    fi
    HEX_REMOTE_DLL="hex-cross.dll"
    adb_cmd push "$HEX_DLL" "/data/local/tmp/triwizard/engines/$HEX_REMOTE_DLL" >/dev/null
    adb_cmd shell "chmod 755 /data/local/tmp/triwizard/engines/$HEX_REMOTE_DLL"
fi

adb_cmd shell "mkdir -p /data/local/tmp/triwizard/work/cross"
for exe in "$BIN_DIR"/*.exe; do
    adb_cmd push "$exe" "/data/local/tmp/triwizard/work/cross/$(basename "$exe")" >/dev/null
done

cat <<'REMOTE' > "$OUT_DIR/remote_run.sh"
#!/system/bin/sh
set -eu
root=/data/local/tmp/triwizard
sys=$root/sys
bin=$root/bin
lib=$sys/usr/lib/aarch64-linux-gnu
ld=$lib/ld-linux-aarch64.so.1

engine=$1
exe_win=$2
trace=${3:-0}
hex_dll=${4:-hex.dll}
shift 4 || true

unset HODLL64 HEX_ENGINE HEX_PROFILE HEX_V2_HOT HEX_CACHE FEX_TSOENABLED FEX_VECTORTSOENABLED FEX_MEMCPYSETTSOENABLED
case "$engine" in
    native)
        lane=$root/runs/cross-native
        ;;
    hex-v2)
        lane=$root/runs/cross-hex-v2
        dll=$hex_dll
        export HODLL64=$dll
        ;;
    hex-v2-prof)
        lane=$root/runs/cross-hex-v2-prof
        dll=$hex_dll
        export HODLL64=$dll
        export HEX_PROFILE=1
        ;;
    fex-tso1)
        lane=$root/runs/cross-fex-tso1
        dll=libarm64ecfex.dll
        export HODLL64=$dll
        export FEX_TSOENABLED=1
        ;;
    fex-tso0)
        lane=$root/runs/cross-fex-tso0
        dll=libarm64ecfex.dll
        export HODLL64=$dll
        export FEX_TSOENABLED=0
        ;;
    box64ec)
        lane=$root/runs/cross-box64ec
        dll=libarm64ecbox64.dll
        export HODLL64=$dll
        ;;
    *) echo "unknown engine $engine" >&2; exit 64 ;;
esac

drive=$lane/prefix/drive_c
mkdir -p "$drive/windows/system32" "$drive/cross" "$lane/home" "$lane/tmp"
if [ "$engine" != native ]; then
    cp "$root/engines/$dll" "$drive/windows/system32/$dll"
fi
cp "$root/work/cross/"*.exe "$drive/cross/"

export HOME=$lane/home TMPDIR=$lane/tmp WINEPREFIX=$lane/prefix
export WINESERVER=$bin/wineserver WINELOADERNOEXEC=1 WINELOADER=$sys/usr/bin/wine
export TRIWIZARD_FAKE_EXE=$WINELOADER
export LANG=C TZ=UTC
if [ "$trace" = 1 ]; then export WINEDEBUG=+loaddll; else export WINEDEBUG=-all; fi
export WINEDLLOVERRIDES=mscoree,mshtml,winemenubuilder.exe,winedbg.exe=

cd "$drive"
exec "$ld" --preload "$bin/libtriwizard_android.so" --argv0 "$WINELOADER" \
    --library-path "$lib:$sys/usr/lib/wine/aarch64-unix" "$WINELOADER" "$exe_win" "$@"
REMOTE

adb_cmd push "$OUT_DIR/remote_run.sh" /data/local/tmp/triwizard/bin/cross-run.sh >/dev/null
adb_cmd shell "chmod 755 /data/local/tmp/triwizard/bin/cross-run.sh && rm -rf /data/local/tmp/triwizard/runs/cross-*"

echo "=== 1. Loader + Compat API Probe (+loaddll verified) ==="
for eng in $ENGINES; do
    exe='C:\cross\compat_api_probe.exe'
    [ "$eng" = native ] && exe='C:\cross\compat_api_probe-arm64.exe'
    echo "--- compat_api_probe [$eng] ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/cross-run.sh $eng '$exe' 1 '$HEX_REMOTE_DLL'" > "$OUT_DIR/compat-$eng.log" 2>&1 || true
    grep -E '^(CPUID_|WIN_PF|MXCSR_|GDI_PROBE|API_|\[HEX\])' "$OUT_DIR/compat-$eng.log" || true
    grep -iE 'loaddll.*(hex.*\.dll|libarm64ecfex\.dll|box64)' "$OUT_DIR/compat-$eng.log" | head -n 5 || true
done

echo "=== 2. 3D Graphics API & D3DCompiler Probe ==="
for eng in $ENGINES; do
    exe='C:\cross\gfx3d_api_probe.exe'
    [ "$eng" = native ] && exe='C:\cross\gfx3d_api_probe-arm64.exe'
    echo "--- gfx3d_api_probe [$eng] ---"
    adb_cmd shell "/data/local/tmp/triwizard/bin/cross-run.sh $eng '$exe' 0 '$HEX_REMOTE_DLL'" > "$OUT_DIR/gfx3d-$eng.log" 2>&1 || true
    grep -E '^(GFX3D_|D3D|GL_|VK_|\[HEX\])' "$OUT_DIR/gfx3d-$eng.log" || true
done

echo "=== 3. ISA Extension Probes (SSE4.2+BMI2 & AVX2+FMA3) ==="
for eng in $ENGINES; do
    [ "$eng" = native ] && continue
    for binname in isa_sse42_bmi2.exe isa_avx2_fma3.exe; do
        echo "--- $binname [$eng] ---"
        adb_cmd shell "/data/local/tmp/triwizard/bin/cross-run.sh $eng 'C:\\cross\\$binname' 0 '$HEX_REMOTE_DLL'" > "$OUT_DIR/isa-$binname-$eng.log" 2>&1 || echo "EXIT_NONZERO=$?" >> "$OUT_DIR/isa-$binname-$eng.log"
        grep -E '^(BENCH|\[HEX\]|EXIT_NONZERO|err:|wine:|hex:)' "$OUT_DIR/isa-$binname-$eng.log" | head -n 12 || true
    done
done

echo "=== 4. Cross-Workload Timed Suite ($ROUNDS interleaved rounds) ==="
for round in $(seq 1 "$ROUNDS"); do
    for eng in $ENGINES; do
        exe='C:\cross\cross_workload_suite.exe'
        [ "$eng" = native ] && exe='C:\cross\cross_workload_suite-arm64.exe'
        echo "--- cross_workload_suite round $round [$eng] ---"
        adb_cmd shell "/data/local/tmp/triwizard/bin/cross-run.sh $eng '$exe' 0 '$HEX_REMOTE_DLL'" > "$OUT_DIR/cross-r${round}-${eng}.log" 2>&1 || true
        grep -E '^(BENCH|\[HEX\])' "$OUT_DIR/cross-r${round}-${eng}.log" || true
    done
done

echo "=== 5. Realworld 3D Timed Suite ($ROUNDS interleaved rounds) ==="
for round in $(seq 1 "$ROUNDS"); do
    for eng in $ENGINES; do
        exe='C:\cross\realworld_3d_suite.exe'
        [ "$eng" = native ] && exe='C:\cross\realworld_3d_suite-arm64.exe'
        echo "--- realworld_3d_suite round $round [$eng] ---"
        adb_cmd shell "/data/local/tmp/triwizard/bin/cross-run.sh $eng '$exe' 0 '$HEX_REMOTE_DLL'" > "$OUT_DIR/rw3d-r${round}-${eng}.log" 2>&1 || true
        grep -E '^(BENCH|\[HEX\])' "$OUT_DIR/rw3d-r${round}-${eng}.log" || true
    done
done

if [ "$DO_PROFILE" -eq 1 ]; then
    echo "=== 6. Per-Workload HEX_PROFILE=1 Forensics ==="
    for wl in fp32_scalar_nbody fp64_scalar_matmul fp32_simd_raytrace int_simd_image mem_stream_unaligned mem_ptr_chase branch_vtable_vm int_crypto_hash x87_legacy_fp mt_parallel_compute mt_lock_contention jit_footprint; do
        echo "--- profile [$wl] ---"
        adb_cmd shell "/data/local/tmp/triwizard/bin/cross-run.sh hex-v2-prof 'C:\\cross\\cross_workload_suite.exe' 0 '$HEX_REMOTE_DLL' '$wl'" > "$OUT_DIR/prof-${wl}.log" 2>&1 || true
        grep -E '^(BENCH|\[HEX\])' "$OUT_DIR/prof-${wl}.log" || true
    done
fi

rm -f "$OUT_DIR/remote_run.sh"
echo "=== DONE (logs in $OUT_DIR) ==="
