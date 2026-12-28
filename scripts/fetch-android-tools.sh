#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
sys=$(realpath "${1:-/home/mike/projects/hex/.toolchain/arm64-sysroot}")
mkdir -p .cache/android-tools
cd .cache/android-tools
export TMPDIR=$PWD
fetch() {
    local file=${1##*/}
    if [[ ! -f "$file" ]]; then
        curl -fLsS --retry 2 "https://packages.termux.dev/apt/termux-main/$1" -o "$file.part"
        mv "$file.part" "$file"
    fi
    echo "$2  $file" | sha256sum -c -
    bsdtar -xOf "$file" 'data.tar.*' | bsdtar -xf -
}
fetch pool/main/p/proot/proot_5.1.107.106_aarch64.deb 0ac16044ed235e085e9f18ad834ae96220ef46d60a81449b60a65aa18de7c5fa
fetch pool/main/libt/libtalloc/libtalloc_2.6.0_aarch64.deb 9e1a28ccd53d96cf3f45ee51275f006f642cada4ee551dc38a1a96d4978d753d
fetch pool/main/liba/libandroid-shmem/libandroid-shmem_0.7_aarch64.deb 0da3a24d558b93c92bcf8d611e0826a99ff96e396b148e6cdf33b47c47c57ff6
src=data/data/com.termux/files/usr
mkdir -p bin
cp -L "$src/bin/proot" "$src/lib/libtalloc.so.2" "$src/lib/libandroid-shmem.so" "$src/libexec/proot/loader" bin/
clang -O2 -Wall -Werror -fuse-ld=lld --target=aarch64-linux-gnu --sysroot="$sys" -static ../../scripts/android-supervisor.c -o bin/supervise
clang -O2 -Wall -Wextra -Werror -shared -fPIC -fuse-ld=lld --target=aarch64-linux-gnu --sysroot="$sys" \
    -nostdlib -Wl,-z,defs ../../workloads/android_direct_shim.c -lc -ldl -lgcc_s -o bin/libtriwizard_android.so
readelf -h bin/libtriwizard_android.so | grep 'Machine:.*AArch64'
for dep in $(readelf -d bin/libtriwizard_android.so | sed -n 's/.*NEEDED.*\[\(.*\)\]/\1/p'); do
    test -f "$sys/usr/lib/aarch64-linux-gnu/$dep"
done
for file in bin/{proot,loader,libtalloc.so.2,libandroid-shmem.so,supervise}; do
    readelf -h "$file" | grep 'Machine:.*AArch64'
    for dep in $(readelf -d "$file" | sed -n 's/.*NEEDED.*\[\(.*\)\]/\1/p'); do
        case "$dep" in libc.so|liblog.so) ;; *) test -f "bin/$dep" ;; esac
    done
done
