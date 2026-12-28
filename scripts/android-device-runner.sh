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
    for p in /sys/devices/system/cpu/cpufreq/policy*; do
        if read -r cpus 2>/dev/null <"$p/related_cpus" &&
            read -r cur 2>/dev/null <"$p/scaling_cur_freq" &&
            read -r max 2>/dev/null <"$p/scaling_max_freq"; then
            echo "FREQ ${p##*/} $cur $max $cpus"
        fi
    done
}

memory() {
    # $1 is the subreaper, which also adopts detached wineservers.
    (ps -A -o PID,PPID 2>/dev/null || ps -A -o pid,ppid 2>/dev/null) | awk -v root="$1" '
        NR>1 { parent[$1]=$2 }
        END { for (pid in parent) {
            p=pid
            while (p>1 && p!=root && p in parent && p!=parent[p]) p=parent[p]
            if (p==root && pid!=root) print pid
        }}' | while read -r pid; do
        echo "PID $pid"
        grep -E '^(Pss|Rss|Private_Dirty):' "/proc/$pid/smaps_rollup" 2>/dev/null || :
    done
}

case "${1:-}" in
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
unset HODLL64
suffix=
game=ttd/openttd.exe
unset HEX_ENGINE HEX_PROFILE HEX_V2_HOT HEX_V2_DIAG_UNSAFE_NO_BARRIERS
unset FEX_TSOENABLED FEX_VECTORTSOENABLED FEX_MEMCPYSETTSOENABLED
case "$cache" in cold|warm) ;; *) exit 64 ;; esac
case "$engine" in
    native) suffix=-arm64; game=openttd-arm64/openttd.exe ;;
    hex-stage2) dll=hex.dll; source=stage2/hex.dll ;;
    hex-stage3a) dll=hex.dll; source=hex.dll; export HEX_ENGINE=stage3a ;;
    hex|hex-v2|hex-v2-diag-nobarrier|hex-v2-profile|hex-v2-hot)
        dll=hex.dll; source=hex.dll
        export HEX_ENGINE=v2 HEX_V2_DIAG_UNSAFE_NO_BARRIERS=0
        case "$engine" in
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
rm -f "$lane/receipt"
sense >"$lane/trace"
LD_LIBRARY_PATH="$bin" "$bin/supervise" "$lane/receipt" "$limit" "$@" >"$lane/out" 2>"$lane/log" &
pid=$!
(
    while kill -0 "$pid" 2>/dev/null; do
        sense
        memory "$pid"
        sleep 0.65
    done
) >>"$lane/trace" &
sampler=$!
wait "$pid"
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
