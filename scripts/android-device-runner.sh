#!/system/bin/sh
# All writable paths (including the glibc home, Wine prefix and PRoot
# scratch space) belong to the dedicated shell-owned directory.
set -eu
umask 077
root=/data/local/tmp/triwizard
sys=$root/sys
bin=$root/bin
lib=$sys/usr/lib/aarch64-linux-gnu
ld=$lib/ld-linux-aarch64.so.1

sense() {
    read -r up rest </proc/uptime
    echo "UP $up"
    dumpsys battery 2>/dev/null || :
    for name in status temp voltage_now current_now charge_counter; do
        if read -r val 2>/dev/null <"/sys/class/power_supply/battery/$name"; then
            echo "$name: $val"
        fi
    done
    for z in /sys/class/thermal/thermal_zone*; do
        if read -r kind 2>/dev/null <"$z/type" && read -r temp 2>/dev/null <"$z/temp"; then
            echo "ZONE ${z##*/} $kind $temp"
        fi
    done
    # Android 17+ blocks UID 2000 from /sys/class/thermal/thermal_zone*; capture live
    # AIDL ThermalHAL readings from dumpsys thermalservice as a first-class fallback.
    dumpsys thermalservice 2>/dev/null | awk '
        /^Thermal Status:/ { print "THERM_STATUS " $3 }
        /Current temperatures from HAL:/ { live=1; next }
        /Temperature\{mValue=/ {
            val=""; name="";
            if (match($0, /mValue=[^,}]+/)) val=substr($0, RSTART+7, RLENGTH-7);
            if (match($0, /mName=[^,}]+/)) {
                name=substr($0, RSTART+6, RLENGTH-6);
                gsub(/[[:space:]]+/, "_", name);
            }
            if (val != "" && name != "") {
                if (live || !(name in seen)) { vals[name]=val; seen[name]=1; }
            }
        }
        END { for (n in vals) print "THERM " n " " vals[n] }
    ' || :
    for p in /sys/devices/system/cpu/cpufreq/policy*; do
        if read -r cpus 2>/dev/null <"$p/related_cpus" &&
            read -r cur 2>/dev/null <"$p/scaling_cur_freq" &&
            read -r max 2>/dev/null <"$p/scaling_max_freq"; then
            echo "FREQ ${p##*/} $cur $max $cpus"
        fi
        if [ -r "$p/stats/time_in_state" ]; then
            awk -v pol="${p##*/}" '
                NF==2 && $2+0 > 0 { out = out " " $1 ":" $2 }
                END { if (out != "") print "TSTATE " pol out }
            ' "$p/stats/time_in_state" 2>/dev/null || :
        fi
    done
}

descendants() {
    # $1 is the subreaper, which also adopts detached wineservers.
    (ps -A -o PID,PPID 2>/dev/null || ps -A -o pid,ppid 2>/dev/null) | awk -v root="$1" '
        NR>1 { parent[$1]=$2 }
        END { for (pid in parent) {
            p=pid
            while (p>1 && p!=root && p in parent && p!=parent[p]) p=parent[p]
            if (p==root && pid!=root) print pid
        }}'
}
memory() {
    descendants "$1" | while read -r child; do
        echo "PID $child"
        grep -E '^(Pss|Rss|Private_Dirty):' "/proc/$child/smaps_rollup" 2>/dev/null || :
    done
}

# simpleperf on Android can change security.perf_harden on startup.
# Preserve the shell's original setting across each diagnostic invocation.
perf_setup() {
    harden=$(getprop security.perf_harden)
    trap 'if [ "$(getprop security.perf_harden)" != "$harden" ]; then setprop security.perf_harden "$harden"; fi' EXIT
}
probe_perf() {
    printf 'perf_event_paranoid '
    cat /proc/sys/kernel/perf_event_paranoid 2>&1 || :
    command -v simpleperf || { echo 'simpleperf missing from shell PATH'; return; }
    perf_setup
    simpleperf --version 2>&1 || :
    for event in "$@"; do
        echo "TW-EVENT $event"
        if simpleperf stat -e "$event" /system/bin/true 2>&1; then
            echo TW-OK
        else
            echo "TW-EVENT $event:u"
            if simpleperf stat -e "$event:u" /system/bin/true 2>&1; then echo TW-OK; fi
        fi
    done
}
capture_tree() {
    pids=$(descendants "$pid" | sort -n)
    [ -n "$pids" ] || return 1
    echo "TW-SNAPSHOT $1"
    for child in $pids; do
        dir=/proc/$child
        read -r comm <"$dir/comm" || return 1
        # Direct Wine uses ld-linux as its ELF interpreter and sometimes comm.
        if grep -qE '/wineserver( |$)' "$dir/maps"; then comm=wineserver; fi
        echo "TW-PID $child $comm"
        awk '/^[[:xdigit:]]+-[[:xdigit:]]+ |^(Size|Rss|Pss|Shared_Clean|Shared_Dirty|Private_Clean|Private_Dirty|Anonymous):/' "$dir/smaps" || return 1
        echo TW-ROLLUP
        grep -E '^(Rss|Pss|Shared_Clean|Shared_Dirty|Private_Clean|Private_Dirty|Anonymous):' "$dir/smaps_rollup" || return 1
        echo TW-END
    done
    [ "$pids" = "$(descendants "$pid" | sort -n)" ] && [ ! -s "$lane/receipt" ]
}
snapshot() {
    # Retain the last complete live snapshot if the shim hook is unavailable
    # (e.g. PRoot). Reject partial reads and trees changing during capture.
    while kill -0 "$pid" 2>/dev/null && [ ! -s "$lane/receipt" ]; do
        trigger=live
        if [ -f "$lane/tmp/tw-freeze" ]; then trigger=exit-save; fi
        if capture_tree "$trigger" >"$lane/next" 2>"$lane/snapshot-error"; then
            mv "$lane/next" "$lane/data"
            if [ "$trigger" = exit-save ]; then rm -f "$lane/tmp/tw-freeze"; break; fi
        fi
        sleep 0.12
    done
}

case "${1:-}" in
    perf-probe) shift; probe_perf "$@"; exit 0 ;;
    sense) sense; exit 0 ;;
    info)
        for k in ro.product.model ro.product.manufacturer ro.product.cpu.abi ro.soc.model ro.board.platform ro.hardware ro.build.version.release; do
            echo "$k=$(getprop "$k")"
        done
        echo "kernel=$(uname -r)"
        echo "machine=$(uname -m)"
        echo "free_kib=$(df -k /data/local/tmp | awk 'END {print $4}')"
        grep '^Features' /proc/cpuinfo || :
        if [ ! -L "$root" ] && [ -f "$root/manifest" ] && [ ! -L "$root/manifest" ]; then
            echo "manifest=$(sha256sum "$root/manifest" | cut -d' ' -f1)"
        fi
        sense; exit 0 ;;
    run) shift ;;
    *) exit 64 ;;
esac
engine=$1 cache=$2 mode=$3 action=$4 ticks=$5 limit=$6 trace=$7
pass=${8:-normal}
events=${9:-}
unset HODLL64 TW_SNAPSHOT TW_RECORD
suffix=
game=ttd/openttd.exe
unset HEX_ENGINE HEX_PROFILE HEX_V2_HOT HEX_V2_DIAG_UNSAFE_NO_BARRIERS HEX_JIT_MAP
unset HEX_INDIRECT_PIC HEX_LOOP_ALIGN HEX_CACHE HEX_CODE_CACHE_MB HEX_CRT_INTRINSICS
unset HEX_SINGLE_THREAD HEX_STRICT_TSO HEX_STRICT_NAN HEX_V2_CHAIN HEX_V2_INLINE_IBC HEX_V2_DEADFLAGS HEX_V2_TRACE
unset FEX_TSOENABLED FEX_VECTORTSOENABLED FEX_MEMCPYSETTSOENABLED
apply_hex_env() {
    [ -n "${TRIWIZARD_HEX_ENV:-}" ] || return 0
    old_ifs=$IFS
    set -f
    IFS=,
    for kv in $TRIWIZARD_HEX_ENV; do
        IFS=$old_ifs
        case "$kv" in
            HEX_*=*)
                k=${kv%%=*}
                v=${kv#*=}
                case "$k" in
                    HEX_|HEX_ENGINE|HEX_PROFILE|HEX_V2_HOT|HEX_JIT_MAP) set +f; exit 64 ;;
                    *[!A-Z0-9_]*) set +f; exit 64 ;;
                esac
                case "$v" in
                    ""|*[!A-Za-z0-9._-]*) set +f; exit 64 ;;
                esac
                export "$k=$v" ;;
            *) set +f; exit 64 ;;
        esac
    done
    IFS=$old_ifs
    set +f
}
case "$cache" in cold|warm) ;; *) exit 64 ;; esac
case "$engine" in
    native) suffix=-arm64; game=openttd-arm64/openttd.exe ;;
    hex-stage2) dll=hex.dll; source=stage2/hex.dll ;;
    hex-stage3a) dll=hex.dll; source=hex.dll; export HEX_ENGINE=stage3a ;;
    hex|hex-v2|hex-v2-diag-nobarrier|hex-v2-profile|hex-v2-hot)
        dll=hex.dll; source=hex.dll
        export HEX_ENGINE=v2 HEX_V2_DIAG_UNSAFE_NO_BARRIERS=0
        case "$engine" in
            hex|hex-v2) apply_hex_env ;;
            hex-v2-diag-nobarrier) export HEX_V2_DIAG_UNSAFE_NO_BARRIERS=1 ;;
            hex-v2-profile) export HEX_PROFILE=1 ;;
            hex-v2-hot) export HEX_V2_HOT=1 ;;
        esac ;;
    fex|fex-tso0)
        dll=libarm64ecfex.dll; source=$dll
        export FEX_TSOENABLED=1
        if [ "$engine" = fex-tso0 ]; then export FEX_TSOENABLED=0; fi ;;
    box64ec) dll=box64ec.dll; source=libarm64ecbox64.dll ;;
    *) exit 64 ;;
esac
unset TRIWIZARD_HEX_ENV
lane=$root/runs/$engine-$cache
drive=$lane/prefix/drive_c
if [ "$engine" != native ]; then
    installed=$drive/windows/system32/$dll
    export HODLL64=$dll
fi
check_engine() {
    if [ "$engine" != native ]; then cmp "$installed" "$root/engines/$source"; fi
}
cd "$root"
[ ! -L runs ] && [ ! -L "$lane" ] || exit 65
if [ "$action" = probe ] || [ "$cache" = cold ]; then
    rm -rf "$lane"
    mkdir -p "$drive/windows/system32" "$lane/home" "$lane/tmp"
    if [ "$engine" != native ]; then cp "$root/engines/$source" "$installed"; fi
    for exe in microbench bench_suite; do
        cp "$root/work/$exe$suffix.exe" "$drive/$exe.exe"
    done
    cp -R "$root/work/ttd" "$drive/ttd"
    if [ "$engine" = native ]; then cp "$root/work/$game" "$drive/ttd/openttd.exe"; fi
fi
cd "$drive"
check_engine
export LANG=C TZ=UTC WINEDEBUG=-all
if [ "$trace" = 1 ]; then export WINEDEBUG=+loaddll; fi
export WINEDLLOVERRIDES=mscoree,mshtml,winemenubuilder.exe,winedbg.exe=
case "$action" in
    probe|micro) cmp microbench.exe "$root/work/microbench$suffix.exe"
        set -- 'C:\microbench.exe'
        ;;
    cpu) cmp bench_suite.exe "$root/work/bench_suite$suffix.exe"; set -- 'C:\bench_suite.exe' ;;
    openttd-startup|openttd-gameplay|openttd-sustained)
        cmp ttd/openttd.exe "$root/work/$game"
        for f in busy-network.sav openttd.cfg; do cmp "ttd/$f" "$root/work/ttd/$f"; done
        rm -f ttd/save/autosave/exit.sav
        set -- 'C:\ttd\openttd.exe' -c 'C:\ttd\openttd.cfg' -x -v "null:ticks=$ticks" -s null -m null -b 32bpp-simple -g 'C:\ttd\busy-network.sav' ;;
    *) exit 64 ;;
esac
case "$mode" in
    android-direct)
        export HOME=$lane/home TMPDIR=$lane/tmp WINEPREFIX=$lane/prefix
        export WINESERVER=$bin/wineserver WINELOADERNOEXEC=1 WINELOADER=$sys/usr/bin/wine
        export TRIWIZARD_FAKE_EXE=$WINELOADER
        set -- "$ld" --preload "$bin/libtriwizard_android.so" --argv0 "$WINELOADER" \
            --library-path "$lib:$sys/usr/lib/wine/aarch64-unix" "$WINELOADER" "$@" ;;
    android-proot)
        export HOME=/work/home TMPDIR=/tmp WINEPREFIX=/work/prefix
        export PROOT_TMP_DIR=$lane/tmp PROOT_LOADER=$bin/loader PROOT_NO_SECCOMP=1
        export PROOT_DONT_POLLUTE_ROOTFS=1 PROOT_DONT_SHARE_LIBANDROID_SHMEM=1
        set -- "$bin/proot" -r "$sys" -b "$sys/usr/lib:/lib" -b /dev -b /proc -b "$lane:/work" -b "$lane/tmp:/tmp" \
            -w /work/prefix/drive_c /usr/bin/wine "$@" ;;
    *) exit 64 ;;
esac
rm -f "$lane/receipt" "$lane/data" "$lane/tmp/tw-freeze" "$lane/perf.data" "$lane/jit.map"
set -- "$bin/supervise" "$lane/receipt" "$limit" "$@"
case "$pass" in
    normal) ;;
    profile) [ "$engine" = hex-v2 ] || exit 64; export HEX_PROFILE=1 ;;
    smaps) export TW_SNAPSHOT=1 ;;
    stat|record)
        perf_setup
        # By default stat and record inherit forks. Wrap the subreaper so
        # detached Wine helpers stay covered and rusage excludes simpleperf.
        if [ "$pass" = stat ]; then
            set -- simpleperf stat -e "$events" -o "$lane/data" "$@"
        else
            export TW_RECORD=1
            : >"$lane/pc-maps"
            case "$engine" in
                hex|hex-*)
                    if [ "$mode" = android-proot ]; then
                        export HEX_JIT_MAP=/work/jit.map
                    else
                        export HEX_JIT_MAP="$lane/jit.map"
                    fi ;;
            esac
            set -- simpleperf record -e "$events" -f 1000 -o "$lane/perf.data" "$@"
        fi ;;
    *) exit 64 ;;
esac
sense >"$lane/trace"
LD_LIBRARY_PATH="$bin" "$@" >"$lane/out" 2>"$lane/log" &
pid=$!
(
    if [ "$pass" = smaps ]; then snapshot; exit 0; fi
    while kill -0 "$pid" 2>/dev/null; do
        sense
        memory "$pid"
        if [ "$pass" = record ]; then
            for child in $(descendants "$pid"); do
                awk -v p="$child" '$2 ~ /^rwx/ || /tw-pe:/ || tolower($0) ~ /\.(exe|dll)$/ { print p,$1,$2,$6 }' \
                    "/proc/$child/maps" 2>/dev/null >>"$lane/pc-maps" || :
            done
        fi
        sleep 0.65
    done
) >>"$lane/trace" &
sampler=$!
if ! wait "$pid"; then wait "$sampler" || :; cat "$lane/log" >&2; exit 75; fi
sense >"$lane/end"
wait "$sampler"
cat "$lane/end" >>"$lane/trace"
check_engine
cat "$lane/receipt"
cat "$lane/trace"
echo TW-OUTPUT
cat "$lane/out"
echo TW-LOG
cat "$lane/log"
if [ "$pass" = stat ] && [ -f "$lane/data" ]; then
    pmu_meta=$(grep -iE 'multiplex|time_enabled|time_running|running_percentage' "$lane/log" 2>/dev/null || :)
    if [ -n "$pmu_meta" ]; then
        printf '\nTW-PMU-META\n%s\n' "$pmu_meta" >>"$lane/data"
    fi
fi
if [ "$pass" = record ]; then
    simpleperf report -i "$lane/perf.data" --sort dso,symbol --raw-period >"$lane/data" ||
        simpleperf report -i "$lane/perf.data" --sort dso,symbol >"$lane/data"
    # Android can label all anonymous mappings [unknown]. Supplement the
    # DSO report with raw PCs, witnessed mappings, and optional HEX_JIT_MAP.
    if grep -Fq '[unknown]' "$lane/data" || [ -s "$lane/jit.map" ]; then
        echo TW-MAPS >>"$lane/data"
        sort -u "$lane/pc-maps" >>"$lane/data"
        echo TW-PCS >>"$lane/data"
        simpleperf dump -i "$lane/perf.data" 2>>"$lane/log" | awk '
            $1=="ip" {ip=$2; pid=""}
            $1=="pid" && ip {pid=$2; sub(/,$/,"",pid)}
            $1=="period" && ip && pid {print pid,ip,$2; ip=""}
        ' >>"$lane/data"
        if [ -s "$lane/jit.map" ]; then
            echo TW-JIT-MAP >>"$lane/data"
            cat "$lane/jit.map" >>"$lane/data"
        fi
    fi
    rm -f "$lane/perf.data" "$lane/pc-maps" "$lane/jit.map"
fi
case "$pass" in
    stat|record|smaps)
        printf '\nTW-DATA\n'
        if [ -f "$lane/data" ]; then cat "$lane/data"; else cat "$lane/snapshot-error" >&2; exit 76; fi ;;
esac
