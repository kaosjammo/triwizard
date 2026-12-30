#!/usr/bin/env bash
# Portable sustained thermal, frequency-residency energy-proxy, and throughput stability harness.
# Runs Native ARM64, HEX v2 (default + isolated HEX_CRT_INTRINSICS=0), FEX-TSO1, and Box64EC
# over multi-round sustained real-world workloads on an Android device via ADB, recording:
#   - Early vs late round throughput (thermal degradation %)
#   - Live AIDL ThermalHAL temperatures (BIG, MID, LITTLE, VIRTUAL-SKIN, battery) & Thermal Status
#   - cpufreq/stats/time_in_state deltas (frequency-integrated GHz*s policy-residency proxy & mean MHz)
#   - Battery status, temperature, voltage (mV), and Charge counter via dumpsys battery
#
# Usage:
#   ADB_SERIAL=<serial> ROUNDS=5 ./scripts/run-sustained-thermal.sh <output-dir>
set -euo pipefail

OUT_DIR="${1:?usage: $0 <output-dir>}"
ROUNDS="${ROUNDS:-5}"
COOLDOWN_S="${COOLDOWN_S:-20}"
ENGINES="${ENGINES:-native hex-v2 hex-v2-nocrt fex-tso1 box64ec}"
HEX_DLL_NAME="${HEX_DLL_NAME:-hex.dll}"

case "$ROUNDS" in
    ''|*[!0-9]*|0) echo "invalid ROUNDS: $ROUNDS" >&2; exit 2 ;;
esac
case "$COOLDOWN_S" in
    ''|*[!0-9]*) echo "invalid COOLDOWN_S: $COOLDOWN_S" >&2; exit 2 ;;
esac
if [[ ! "$HEX_DLL_NAME" =~ ^[A-Za-z0-9._+-]+$ ]]; then
    echo "invalid HEX_DLL_NAME: $HEX_DLL_NAME" >&2
    exit 2
fi

ADB=(adb)
if [ -n "${ADB_SERIAL:-}" ]; then
    ADB=(adb -s "$ADB_SERIAL")
fi

mkdir -p "$OUT_DIR"

device_sense() {
    "${ADB[@]}" shell '
        read -r up _ </proc/uptime
        echo "UP $up"
        dumpsys battery 2>/dev/null | grep -E "powered|status|temperature|voltage|Charge counter" || :
        dumpsys thermalservice 2>/dev/null | awk "
            /^Thermal Status:/ { print \"THERM_STATUS \" \$3 }
            /Current temperatures from HAL:/ { live=1; next }
            /Temperature\{mValue=/ {
                val=\"\"; name=\"\";
                if (match(\$0, /mValue=[^,}]+/)) val=substr(\$0, RSTART+7, RLENGTH-7);
                if (match(\$0, /mName=[^,}]+/)) {
                    name=substr(\$0, RSTART+6, RLENGTH-6);
                    gsub(/[[:space:]]+/, \"_\", name);
                }
                if (val != \"\" && name != \"\" && (live || !(name in seen))) { vals[name]=val; seen[name]=1; }
            }
            END { for (n in vals) print \"THERM \" n \" \" vals[n] }
        " || :
        for p in /sys/devices/system/cpu/cpufreq/policy*; do
            if [ -r "$p/stats/time_in_state" ]; then
                awk -v pol="${p##*/}" "NF==2 && \$2+0>0 { out=out \" \" \$1 \":\" \$2 } END { if (out!=\"\") print \"TSTATE \" pol out }" "$p/stats/time_in_state" 2>/dev/null || :
            fi
        done
    '
}

for eng in $ENGINES; do
    case "$eng" in
        native|hex-v2|hex-v2-nocrt|fex-tso1|box64ec) ;;
        *) echo "unknown engine: $eng" >&2; exit 2 ;;
    esac
    log="$OUT_DIR/${eng}.log"
    : >"$log"
    echo "=== Engine: $eng (rounds=$ROUNDS, cooldown=${COOLDOWN_S}s) ===" | tee -a "$log"
    echo "--- SENSE_BEFORE ---" >>"$log"
    device_sense >>"$log"

    "${ADB[@]}" shell sh -s -- "$eng" "$HEX_DLL_NAME" "$ROUNDS" <<'REMOTE_EOF' >>"$log"
set -eu
eng=$1
hex_dll=$2
rounds=$3
root=/data/local/tmp/triwizard
sys=$root/sys
bin=$root/bin
lib=$sys/usr/lib/aarch64-linux-gnu
ld=$lib/ld-linux-aarch64.so.1
export LANG=C TZ=UTC
export WINESERVER=$bin/wineserver WINELOADERNOEXEC=1 WINELOADER=$sys/usr/bin/wine
export TRIWIZARD_FAKE_EXE=$WINELOADER WINEDEBUG=-all
export WINEDLLOVERRIDES=mscoree,mshtml,winemenubuilder.exe,winedbg.exe=
unset HODLL64 HEX_ENGINE HEX_CRT_INTRINSICS FEX_TSOENABLED

case "$eng" in
    native)
        lane=$root/runs/cross-native
        cw='C:\cross\cross_workload_suite-arm64.exe'
        rw='C:\cross\realworld_3d_suite-arm64.exe'
        ;;
    hex-v2)
        lane=$root/runs/cross-hex-v2
        dll_src="$root/engines/$hex_dll"
        dll_dst="$hex_dll"
        export HODLL64="$hex_dll" HEX_ENGINE=v2 HEX_CRT_INTRINSICS=1
        cw='C:\cross\cross_workload_suite.exe'
        rw='C:\cross\realworld_3d_suite.exe'
        ;;
    hex-v2-nocrt)
        lane=$root/runs/cross-hex-v2-nocrt
        dll_src="$root/engines/$hex_dll"
        dll_dst="$hex_dll"
        export HODLL64="$hex_dll" HEX_ENGINE=v2 HEX_CRT_INTRINSICS=0
        cw='C:\cross\cross_workload_suite.exe'
        rw='C:\cross\realworld_3d_suite.exe'
        ;;
    fex-tso1)
        lane=$root/runs/cross-fex-tso1
        dll_src="$root/engines/libarm64ecfex.dll"
        dll_dst="libarm64ecfex.dll"
        export HODLL64="libarm64ecfex.dll" FEX_TSOENABLED=1
        cw='C:\cross\cross_workload_suite.exe'
        rw='C:\cross\realworld_3d_suite.exe'
        ;;
    box64ec)
        lane=$root/runs/cross-box64ec
        dll_src="$root/engines/libarm64ecbox64.dll"
        dll_dst="box64ec.dll"
        export HODLL64="box64ec.dll"
        cw='C:\cross\cross_workload_suite.exe'
        rw='C:\cross\realworld_3d_suite.exe'
        ;;
    *) echo "unknown engine: $eng" >&2; exit 2 ;;
esac

mkdir -p "$lane/prefix/drive_c/windows/system32" "$lane/prefix/drive_c/cross" "$lane/home" "$lane/tmp"
if [ -d "$root/work/cross" ]; then
    for exe in "$root/work/cross"/*.exe; do
        [ -f "$exe" ] && cp "$exe" "$lane/prefix/drive_c/cross/"
    done
fi
if [ "$eng" != native ]; then
    cp "$dll_src" "$lane/prefix/drive_c/windows/system32/$dll_dst"
fi

export HOME=$lane/home TMPDIR=$lane/tmp WINEPREFIX=$lane/prefix
cd "$lane/prefix/drive_c"

run_bench() {
    exe=$1
    tmp_out="$lane/tmp/bench.out"
    if ! "$ld" --preload "$bin/libtriwizard_android.so" --argv0 "$WINELOADER" \
        --library-path "$lib:$sys/usr/lib/wine/aarch64-unix" "$WINELOADER" "$exe" >"$tmp_out" 2>&1; then
        echo "BENCH_FAIL exe=$exe" >&2
        cat "$tmp_out" >&2
        exit 1
    fi
    grep '^BENCH' "$tmp_out" || {
        echo "BENCH_EMPTY exe=$exe" >&2
        cat "$tmp_out" >&2
        exit 1
    }
}

r=1
while [ "$r" -le "$rounds" ]; do
    echo "ROUND $r"
    run_bench "$rw"
    run_bench "$cw"
    dumpsys thermalservice 2>/dev/null | awk '
        /^Thermal Status:/ { ts=$3 }
        /Current temperatures from HAL:/ { live=1; next }
        /Temperature\{mValue=/ {
            val=""; name="";
            if (match($0, /mValue=[^,}]+/)) val=substr($0, RSTART+7, RLENGTH-7);
            if (match($0, /mName=[^,}]+/)) {
                name=substr($0, RSTART+6, RLENGTH-6);
                gsub(/[[:space:]]+/, "_", name);
            }
            if (val != "" && name != "" && (live || !(name in seen))) { vals[name]=val; seen[name]=1; }
        }
        END { printf "ROUND_THERM status=%s big=%s mid=%s little=%s skin=%s bat=%s\n", ts, vals["BIG"], vals["MID"], vals["LITTLE"], vals["VIRTUAL-SKIN"], vals["battery"] }
    ' || true
    r=$((r + 1))
done
REMOTE_EOF

    echo "--- SENSE_AFTER ---" >>"$log"
    device_sense >>"$log"
    if [ "$COOLDOWN_S" -gt 0 ]; then
        sleep "$COOLDOWN_S"
    fi
done
echo "Done. Logs written to $OUT_DIR"
