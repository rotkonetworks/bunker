#!/bin/sh
# Renders brand/preview.html to brand/preview.png with headless Chromium.
# Usage: brand/tools/render-preview.sh   (from anywhere)
set -e
BRAND=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
CHROME=$(command -v chromium || command -v google-chrome-stable || command -v google-chrome)
"$CHROME" --headless=new --disable-gpu --hide-scrollbars --user-data-dir="$TMP/profile" \
  --window-size=1280,7000 --screenshot="$TMP/full.png" "file://$BRAND/preview.html" 2>/dev/null
# Cut the empty page bottom, keep the full width.
H=$(magick "$TMP/full.png" -fuzz 1% -trim -format '%[fx:page.y+h]' info:)
magick "$TMP/full.png" -crop "1280x$((H + 32))+0+0" +repage "$BRAND/preview.png"
magick identify "$BRAND/preview.png"
