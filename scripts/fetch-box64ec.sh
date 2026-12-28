#!/usr/bin/env bash
# Official upstream main CI, not the WoW64 translator in Hangover's tar.
set -euo pipefail
cd "$(dirname "$0")/.."
dir=.cache/engines/box64ec
mkdir -p "$dir"
cd "$dir"
archive=30a2f77da2438e129740a87b188cc3988945a8c4389063dd8dbea1a1512537d4
dll=16efb02c7c16982541886158e2de7e0990500788fd46da0338e12aab2a51594b
if [[ ! -f box64ec.zip ]]; then
  tmp=$(mktemp ./box64ec.XXXXXX)
  trap 'rm -f "$tmp"' EXIT
  GH_NO_UPDATE_NOTIFIER=1 gh api repos/ptitSeb/box64/actions/artifacts/17970707089/zip > "$tmp"
  echo "$archive  $tmp" | sha256sum --check
  mv "$tmp" box64ec.zip
fi
echo "$archive  box64ec.zip" | sha256sum --check
tmp=$(mktemp ./box64ec.XXXXXX)
trap 'rm -f "$tmp"' EXIT
unzip -p box64ec.zip box64ec.dll > "$tmp"
echo "$dll  $tmp" | sha256sum --check
mv "$tmp" box64ec.dll
