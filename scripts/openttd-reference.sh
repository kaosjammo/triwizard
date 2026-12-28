#!/usr/bin/env bash
# Use the official Linux 16.0 binary to independently replay the Win64 input.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $# == 2 && ( $1 == generate || $1 =~ ^[0-9]+$ ) ]]
[[ $(uname -sm) == 'Linux x86_64' ]]
mkdir -p .cache/reference-games
export TMPDIR=$PWD/.cache/reference-games
archive=$TMPDIR/openttd-16.0-linux-generic-amd64.tar.xz
if [[ ! -f "$archive" ]]; then
    curl -fsSL --retry 2 "https://cdn.openttd.org/openttd-releases/16.0/${archive##*/}" -o "$archive.$$.part"
    mv "$archive.$$.part" "$archive"
fi
echo "a9d5e76a4fd202b1674640cba185dc42cb4032865e8c21da5d1ec931bc629edb  $archive" | sha256sum -c -
ot=$(mktemp -d)
trap 'rm -rf "$ot"' EXIT
export HOME=$ot
tar --strip-components=1 -xf "$archive" -C "$ot"
gfx=$2/.cache/openttd/baseset/opengfx-8.0.tar
echo "9389bcb0807058c80bd95121e978f05d9ef86b4b1bc3ac2da8da8bb02456043c  $gfx" | sha256sum -c -
cp "$gfx" "$ot/baseset/"
cp -R fixtures/openttd/idle "$ot/ai/"
play() {
    local n=$1
    shift
    "$ot/openttd" -c "$ot/openttd.cfg" -x -v "null:ticks=$n" -s null -m null -b 32bpp-simple "$@"
}
input=$PWD/fixtures/openttd/busy-network.sav
n=$1
if [[ $1 == generate ]]; then
    cp -R fixtures/openttd/generator "$ot/game/"
    echo 'startai Dispatch' > "$ot/scripts/game_start.scr"
    cp fixtures/openttd/generate.cfg "$ot/openttd.cfg"
    play 8000 -G 12345 -g
    input=$ot/built.sav
    mv "$ot/save/autosave/exit.sav" "$input"
    rm -rf "$ot/game/generator" "$ot/scripts/game_start.scr"
    n=1000
fi
cp workloads/openttd.cfg "$ot/"
play "$n" -g "$input"
mv "$ot/save/autosave/exit.sav" "$TMPDIR/$1.sav"
sha256sum "$TMPDIR/$1.sav"
