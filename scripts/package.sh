#!/usr/bin/env bash
# Builds what there is to install into dist/: the desktop app as a folder and a tarball, and the
# Android app. `--desktop` or `--android` builds only one of them. `--android-unsigned` builds the
# app and its bundle for Google Play, for scripts/sign-release.sh to sign.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
bundle="temoto-$version-$(uname -m)-linux"

desktop() {
    cargo build --release --locked -p temoto
    mkdir -p "dist/$bundle/packaging"
    cp "${CARGO_TARGET_DIR:-target}/release/temoto" README.md LICENSE "dist/$bundle/"
    cp -R packaging/. "dist/$bundle/packaging/"
    tar -C dist -czf "dist/$bundle.tar.gz" "$bundle"
}

android() {
    (cd android && ./gradlew --console=plain -q :app:assembleRelease)
    mkdir -p dist
    cp android/app/build/outputs/apk/release/app-release.apk "dist/temoto-$version.apk"
}

android_unsigned() {
    (cd android && ./gradlew --console=plain -q :app:assembleRelease :app:bundleRelease -Punsigned)
    mkdir -p dist
    cp android/app/build/outputs/apk/release/app-release-unsigned.apk "dist/temoto-$version-unsigned.apk"
    cp android/app/build/outputs/bundle/release/app-release.aab "dist/temoto-$version-unsigned.aab"
}

case "${1:-}" in
    --desktop) desktop ;;
    --android) android ;;
    --android-unsigned) android_unsigned ;;
    "")
        android &
        android=$!
        desktop &
        desktop=$!
        trap 'kill $android $desktop 2>/dev/null || true' EXIT
        wait $desktop
        wait $android
        ;;
    *)
        echo "Usage: package.sh [--desktop | --android | --android-unsigned]" >&2
        exit 2
        ;;
esac
ls -lh dist
