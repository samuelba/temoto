#!/usr/bin/env bash
# Renders the Play Store icon, feature graphic and phone screenshots into the fastlane metadata.
# Needs Google Chrome and ImageMagick, and the screen renders of ./gradlew testDebugUnitTest.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
here="$root/docs/play-store"
out="$root/android/fastlane/metadata/android/en-US/images"
chrome="${CHROME:-google-chrome}"
shot_count=6

for screen in deck/{store_home,store_buttons,store_system,store_sideways,store_sideways_dark} pairing/digits; do
  file="android/feature/${screen%/*}/build/screenshots/${screen#*/}.png"
  [ -f "$root/$file" ] || {
    echo "Missing $file: run ./gradlew testDebugUnitTest in android/ first." >&2
    exit 1
  }
done

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

render() {
  local url="$1" width="$2" height="$3" target="$4"
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --allow-file-access-from-files \
    --force-device-scale-factor=1 --virtual-time-budget=5000 --window-size="$width,$height" \
    --screenshot="$tmp/render.png" "$url" > /dev/null 2>&1
  magick "$tmp/render.png" -crop "${width}x${height}+0+0" +repage -alpha off -strip "PNG24:$target"
}

mkdir -p "$out/phoneScreenshots"
rm -f "$out"/phoneScreenshots/*.png

# Play cuts the corners itself, so it gets the square without rounded corners and shadow.
sed 's/width="128" height="128" viewBox="0 0 128 128"/width="512" height="512" viewBox="8 8 112 112"/
  /opacity="0.18"/d; s/ rx="26"//' "$root/docs/temoto-logo.svg" > "$tmp/icon.svg"
render "file://$tmp/icon.svg" 512 512 "$out/icon.png"

render "file://$here/artwork.html?view=feature" 1024 500 "$out/featureGraphic.png"

for ((i = 0; i < shot_count; i++)); do
  render "file://$here/artwork.html?shot=$i" 1080 1920 "$out/phoneScreenshots/$((i + 1)).png"
done

echo "Wrote the artwork to ${out#"$root"/}"
