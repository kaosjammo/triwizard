#!/usr/bin/env bash
# QEMU-hosted diagnostic. Run sequentially in clean, separate Wine prefixes.
set -euo pipefail
cd "$(dirname "$0")/.."
hex=${HEX_ROOT:-/home/mike/projects/hex}
prefix=${1:-stage3}
tw=./target/release/triwizard
dll=${HEX_DLL:-$hex/target/hex-dll/hex.dll}
pack=$hex/.cache/grimoires/openttd.hexpack
test -s "$pack"
sha256sum "$dll" "$pack"
run() {
    local label=$1 profile=$2
    export HEX_CHARM_CHAIN=$3 HEX_CHARM_IBC=$4 HEX_CHARM_DEADFLAGS=$5 HEX_CHARM_REGPIN=$6 HEX_CHARM_TRACE=$7 HEX_CODE_CACHE_MB=$8 HEX_PROFILE=$profile
    unset HEX_GRIMOIRE
    if [[ $label == magic || $label == profile ]]; then export HEX_GRIMOIRE="$pack"; fi
    local micro=10 worlds=3
    if ((profile)); then micro=1; worlds=1; fi
    "$tw" --hex-repo "$hex" --hex-dll "$dll" run --engines hex --suite micro,openttd \
        --iterations "$worlds" --micro-iterations "$micro" --ticks-100-only --seed 12345 --label "$prefix-$label"
}
# name, profiling, chain, IBC, dead flags, pinning, trace, MiB
run chain     0 1 0 0 0 0 64
run ibc       0 0 1 0 0 0 64
run deadflags 0 0 0 1 0 0 64
run regpin    0 0 0 0 1 0 64
run core      0 1 1 1 1 0 64
run trace     0 1 1 1 1 1 64
run bounded   0 1 1 1 1 1 16
run magic     0 1 1 1 1 1 16
run profile   1 1 1 1 1 1 16
