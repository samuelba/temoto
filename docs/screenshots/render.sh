#!/usr/bin/env bash
# Draws the pictures of the README. Needs ImageMagick, and what building Temoto needs.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$root/docs/screenshots"
decks="$root/android/feature/deck/build/screenshots"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

(cd "$root/android" && ./gradlew --console=plain --quiet :feature:deck:testDebugUnitTest --tests '*StoreScreensTest')
(cd "$root" && TEMOTO_PREVIEW="$tmp" cargo test --locked --quiet -p temoto --lib -- \
  preview::shots preview::the_window_draws_in_both_schemes)

save() {
  magick "$1" -resize "$2" -strip -quality 88 -define webp:method=6 "$out/$3.webp"
}

for name in home system; do
  save "$decks/store_$name.png" 720x "$name"
done
for name in sideways coding; do
  save "$decks/store_$name.png" 1480x "$name"
done
save "$tmp"/page-dark-*.png 2560x editor
save "$tmp"/docs-sideways-*.png 2560x editor-sideways
save "$tmp"/docs-steps-*.png 2560x editor-steps

echo "Wrote the pictures to ${out#"$root"/}"
