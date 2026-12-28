#!/usr/bin/env bash
# Use a frozen DLL throughout. Labels are write-once. The Stage 2 and Stage
# 3A three-engine reference rows live in the original results archives.
set -euo pipefail
cd "$(dirname "$0")/.."
hex=${HEX_ROOT:-/home/mike/projects/hex}
dll=${HEX_DLL:-$hex/target/hex-dll/hex.dll}
prefix=${1:-rune-v2}
unset HEX_CHARM_CHAIN HEX_CHARM_IBC HEX_CHARM_REGPIN HEX_CHARM_TRACE HEX_CHARM_DEADFLAGS HEX_GRIMOIRE
export HEX_ENGINE=v2
sha256sum "$dll"
trial(){
    local name=$1 n=3
    export HEX_V2_CHAIN=$2 HEX_V2_INLINE_IBC=$3 HEX_V2_DEADFLAGS=$4 HEX_V2_TRACE=$5 HEX_CODE_CACHE_MB=$6 HEX_PROFILE=$7 HEX_V2_HOT=$8
    if ((HEX_PROFILE || HEX_V2_HOT)); then n=1; fi
    ./target/release/triwizard --hex-repo "$hex" --hex-dll "$dll" run --engines hex --suite micro,openttd \
      --iterations "$n" --micro-iterations "$n" --ticks-100-only --seed 12345 --label "$prefix-$name"
}
# Fixed, non-monotonic order. Only one process is timed at a time.
trial full      1 1 1 1 64 0 0
trial chain     1 0 0 0 64 0 0
trial bounded16 1 1 1 1 16 0 0
trial persist   0 0 0 0 64 0 0
trial deadflags 1 1 1 0 64 0 0
trial ibc       1 1 0 0 64 0 0
trial profile   1 1 1 1 64 1 0
trial hot       1 1 1 1 64 0 1
