#!/usr/bin/env bash
# Render the flat app icon (anjarai.svg) to PNGs and a macOS .icns, and the
# detailed illustrated variant to a single 1024px PNG.
# Needs: python3, Google Chrome (headless SVG renderer), macOS `sips` + `iconutil`.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"

python3 "$here/make_svg.py"
python3 "$here/make_detailed_svg.py"

# 1024px master with a transparent background.
"$chrome" --headless=new --disable-gpu --hide-scrollbars \
  --default-background-color=00000000 --window-size=1024,1024 \
  --screenshot="$here/anjarai-1024.png" "file://$here/anjarai.svg" 2>/dev/null
"$chrome" --headless=new --disable-gpu --hide-scrollbars \
  --default-background-color=00000000 --window-size=1024,1024 \
  --screenshot="$here/anjarai-detailed-1024.png" "file://$here/anjarai-detailed.svg" 2>/dev/null

# Iconset for macOS (.icns) — standard sizes incl. @2x.
set_dir="$here/Anjarai.iconset"
rm -rf "$set_dir" && mkdir -p "$set_dir"
for size in 16 32 128 256 512; do
  sips -z $size $size "$here/anjarai-1024.png" --out "$set_dir/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double "$here/anjarai-1024.png" --out "$set_dir/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "$here/Anjarai.icns"

# Handy single PNGs (README, website favicon, Linux).
for size in 512 256 128 64 32; do
  sips -z $size $size "$here/anjarai-1024.png" --out "$here/anjarai-$size.png" >/dev/null
done
rm -rf "$set_dir"

# Keep the website's copies in sync.
site="$here/../../website/assets"
if [ -d "$site" ]; then
  cp "$here/anjarai.svg" "$here/anjarai-mono.svg" "$site/"
  cp "$here/anjarai-detailed-1024.png" "$site/anjarai-detailed.png"
fi
echo "built: anjarai.svg, anjarai-mono.svg, anjarai-{1024,512,256,128,64,32}.png, Anjarai.icns, anjarai-detailed.svg/-1024.png"
