#!/usr/bin/env bash
# Only the executable differs. All lanes share the Win64 data tree and OpenGFX.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .cache/workloads/openttd-arm64
cd .cache/workloads
zip=openttd-16.0-windows-arm64.zip
# https://cdn.openttd.org/openttd-releases/16.0/manifest.yaml
sha=3bbb4403dd9d610cd30f1942cb20c79d296dd45e2a7e9f482fbd714246bcdd0c
if [[ ! -f "$zip" ]]; then
    curl -fsSL --retry 2 "https://cdn.openttd.org/openttd-releases/16.0/$zip" -o "$zip.part"
    echo "$sha  $zip.part" | sha256sum -c -
    mv "$zip.part" "$zip"
fi
echo "$sha  $zip" | sha256sum -c -
exe=openttd-arm64/openttd.exe
unzip -p "$zip" "${zip%.zip}/openttd.exe" > "$exe.part"
echo "65a9ca9aeb01d00dbffdc98ff96d19a87652cd3be188a9487b188a13de86c812  $exe.part" | sha256sum -c -
mv "$exe.part" "$exe"
