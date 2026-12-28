#!/system/bin/sh
set -eu
root=/data/local/tmp/triwizard
sys=$root/sys
lib=$sys/usr/lib/aarch64-linux-gnu
export TRIWIZARD_FAKE_EXE=$sys/usr/bin/wineserver
exec "$lib/ld-linux-aarch64.so.1" --preload "$root/bin/libtriwizard_android.so" \
    --argv0 "$TRIWIZARD_FAKE_EXE" --library-path "$lib:$sys/usr/lib/wine/aarch64-unix" \
    "$TRIWIZARD_FAKE_EXE" "$@"
