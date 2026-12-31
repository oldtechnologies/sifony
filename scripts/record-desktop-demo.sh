#!/usr/bin/env bash
# Record a clean desktop demo of Sifony and export MP4 + GIF to assets/.
# Usage:
#   ./scripts/record-desktop-demo.sh                  # record live for 14s
#   ./scripts/record-desktop-demo.sh path/to/in.mov   # convert existing recording
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RAW="${1:-/tmp/sifony-demo-raw.mov}"
OUT_MP4="$ROOT/assets/demo-desktop-light.mp4"
OUT_GIF="$ROOT/assets/demo-desktop-light.gif"
WEB_MP4="$ROOT/crates/sifony-web/public/assets/demo-desktop-light.mp4"
PALETTE="/tmp/sifony-demo-palette.png"

command -v ffmpeg >/dev/null 2>&1 || { echo "ffmpeg not found (brew install ffmpeg)"; exit 1; }

if [ $# -eq 0 ]; then
  BIN="$ROOT/crates/sifony-desktop/target/release/sifony-desktop"
  [ -x "$BIN" ] || { echo "Build first: cargo build --release --manifest-path crates/sifony-desktop/Cargo.toml"; exit 1; }

  echo "Recording Sifony desktop window for 14s -> $RAW"
  echo "Tip: ensure Terminal/host has Screen Recording permission in System Settings."
  open -a "$BIN" 2>/dev/null || (nohup "$BIN" >/dev/null 2>&1 &)
  sleep 2

  # Start capture in background; use Cmd+K / arrows / Esc to showcase flows.
  screencapture -v -T 0 -V 14 "$RAW" &
  CAP_PID=$!

  sleep 2
  osascript <<'EOF' 2>/dev/null || true
tell application "System Events"
  tell process "sifony-desktop"
    set frontmost to true
    delay 1.0
    keystroke "k" using command down
    delay 1.2
    key code 125
    delay 0.7
    key code 125
    delay 0.7
    key code 53
    delay 1.0
    keystroke "k" using command down
    delay 0.5
    keystroke "settings"
    delay 1.0
    key code 36
    delay 2.0
    keystroke "k" using command down
    delay 0.5
    keystroke "agents"
    delay 1.0
    key code 36
    delay 2.0
  end tell
end tell
EOF
  wait "$CAP_PID"
fi

[ -s "$RAW" ] || { echo "Recording file missing or empty: $RAW"; exit 1; }

echo "Encoding MP4 -> $OUT_MP4"
ffmpeg -y -i "$RAW" \
  -vf "scale='min(1280,iw)':-2:flags=lanczos" \
  -c:v libx264 -preset slow -crf 24 -pix_fmt yuv420p -movflags +faststart \
  -an "$OUT_MP4"

echo "Encoding GIF (2-pass palette) -> $OUT_GIF"
ffmpeg -y -i "$RAW" \
  -vf "fps=12,scale='min(880,iw)':-2:flags=lanczos,palettegen=max_colors=128:stats_mode=diff" \
  "$PALETTE"
ffmpeg -y -i "$RAW" -i "$PALETTE" \
  -lavfi "fps=12,scale='min(880,iw)':-2:flags=lanczos[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=3" \
  "$OUT_GIF"
rm -f "$PALETTE"

mkdir -p "$(dirname "$WEB_MP4")"
cp "$OUT_MP4" "$WEB_MP4"

echo "Done:"
ls -lh "$OUT_MP4" "$OUT_GIF" "$WEB_MP4"
