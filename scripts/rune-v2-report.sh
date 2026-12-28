#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
prefix=${1:-rune-v2}
./target/release/triwizard report --format html --input stage2-baseline stage3-trace \
    "$prefix"-{persist,chain,ibc,deadflags,full,bounded16,profile,hot} \
    --output "${2:-reports/$prefix-ablation.html}"
