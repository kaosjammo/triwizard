#!/usr/bin/env bash
# Read-only ADB preflight. No deployment, measurement or mode override.
set -euo pipefail
: "${ANDROID_SERIAL:?Select the physical device via ANDROID_SERIAL}"
adb -s "$ANDROID_SERIAL" get-state
adb -s "$ANDROID_SERIAL" shell 'getprop ro.product.model; getprop ro.soc.model; getprop ro.product.cpu.abi; uname -m; getconf PAGE_SIZE'
echo 'For the full read-only inventory run ./target/release/triwizard devices --json.'
