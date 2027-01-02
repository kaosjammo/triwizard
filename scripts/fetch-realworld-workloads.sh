#!/usr/bin/env bash
# Fetches, SHA-256 verifies, and extracts pinned real-world Win64 qualification workloads
# (7-Zip 24.09 x64/ARM64, FFmpeg 9.1 x64, DXVK 3.2.1 x64) and generates deterministic fixtures.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MANIFEST="${MANIFEST:-$ROOT/workloads/realworld-manifest.json}"
OUT_DIR="${1:-$ROOT/.cache/realworld}"
DL_DIR="$OUT_DIR/downloads"
FIX_DIR="$OUT_DIR/fixtures"

mkdir -p "$DL_DIR" "$FIX_DIR" "$OUT_DIR/7z-x64" "$OUT_DIR/7z-arm64" "$OUT_DIR/ffmpeg" "$OUT_DIR/dxvk"
ACTIVE_PART=""
trap 'rm -f "${ACTIVE_PART:-}"' EXIT

fetch_verified() {
    local key="$1"
    local url expected size dest
    read -r url expected size < <(python3 - "$MANIFEST" "$key" <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))["artifacts"][sys.argv[2]]
print(m["url"], m["sha256"], m["size_bytes"])
PY
    )
    dest="$DL_DIR/$(basename "$url")"
    if [ ! -f "$dest" ] || ! printf '%s  %s\n' "$expected" "$dest" | sha256sum -c - >/dev/null 2>&1; then
        echo "Downloading $key ($(basename "$url")) ..."
        local part
        part=$(mktemp "$DL_DIR/.part.XXXXXX")
        ACTIVE_PART="$part"
        curl -fsSL --retry 4 --connect-timeout 15 --max-time 240 -o "$part" "$url"
        printf '%s  %s\n' "$expected" "$part" | sha256sum -c - >/dev/null
        local actual_size
        actual_size=$(wc -c < "$part" | tr -d ' ')
        if [ "$actual_size" != "$size" ]; then
            echo "error: size mismatch for $key (got $actual_size expected $size)" >&2
            exit 1
        fi
        mv -f "$part" "$dest"
        ACTIVE_PART=""
    else
        echo "Verified cached $key: $expected"
    fi
}

fetch_verified 7zip_2409_x64
fetch_verified 7zip_2409_arm64
fetch_verified ffmpeg_9_1_win64
fetch_verified dxvk_3_2_1

bsdtar -xf "$DL_DIR/7z2409-x64.exe" -C "$OUT_DIR/7z-x64" 7z.exe 7z.dll License.txt
bsdtar -xf "$DL_DIR/7z2409-arm64.exe" -C "$OUT_DIR/7z-arm64" 7z.exe 7z.dll License.txt
bsdtar -xf "$DL_DIR/ffmpeg-9.1-essentials_build.7z" -C "$OUT_DIR/ffmpeg" \
    --include='*/bin/ffmpeg.exe' --include='*/LICENSE'
tar -xzf "$DL_DIR/dxvk-3.2.1.tar.gz" -C "$OUT_DIR/dxvk" \
    dxvk-3.2.1/x64/d3d11.dll dxvk-3.2.1/x64/dxgi.dll

# Generate deterministic 2 MiB mixed-entropy corpus for 7-Zip LZMA2 parity checks.
python3 - "$FIX_DIR/corpus.bin" <<'PY'
import hashlib, sys
out = bytearray()
block = b"HEX-REALWORLD-QUAL-CORPUS-0123456789ABCDEF\n"
for i in range(4096):
    h = hashlib.sha256(f"blk-{i}".encode()).digest()
    if i % 3 == 0:
        out.extend(block * 8)
    elif i % 3 == 1:
        out.extend(h * 16)
    else:
        out.extend(f'{{"seq":{i},"hash":"{h.hex()}","status":"ok"}}\n'.encode() * 4)
data = bytes(out[:2 * 1024 * 1024])
open(sys.argv[1], "wb").write(data)
print(f"corpus.bin sha256={hashlib.sha256(data).hexdigest()} bytes={len(data)}")
PY
touch -d "@1700000000" "$FIX_DIR/corpus.bin"

# Generate deterministic H.264, HEVC, and VP9 video clips + native framehash oracles.
if command -v ffmpeg >/dev/null 2>&1; then
    ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc2=size=320x240:rate=24:duration=1" \
        -pix_fmt yuv420p -c:v libx264 -preset fast -crf 22 -x264-params "threads=1:keyint=12" \
        "$FIX_DIR/clip_h264.mp4"
    ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc2=size=320x240:rate=24:duration=1" \
        -pix_fmt yuv420p -c:v libx265 -preset fast -crf 24 -x265-params "log-level=error:pools=none:frame-threads=1" \
        "$FIX_DIR/clip_hevc.mp4"
    ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc2=size=320x240:rate=24:duration=1" \
        -pix_fmt yuv420p -c:v libvpx-vp9 -b:v 400k -speed 4 -threads 1 \
        "$FIX_DIR/clip_vp9.webm"
    for clip in h264 hevc vp9; do
        ext=mp4; [ "$clip" = vp9 ] && ext=webm
        ffmpeg -hide_banner -loglevel error -threads 1 -i "$FIX_DIR/clip_${clip}.${ext}" \
            -f framehash - | grep -v '^#' > "$FIX_DIR/ref_${clip}.frames"
    done
    echo "Generated H.264, HEVC, and VP9 fixtures with native framehash oracles."
else
    echo "warning: host ffmpeg not found; skipped generating reference video clips" >&2
fi

echo "Real-world workloads prepared in $OUT_DIR"
