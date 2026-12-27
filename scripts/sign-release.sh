#!/bin/sh
# Signs a draft release with the release keys, which stay on this machine, and publishes it:
#
#   scripts/sign-release.sh v0.1.0
#
# CI builds the files and attaches them to the draft. This script downloads them, checks that the
# tag is on main, that every file is there and that install.sh is the one of the tag, and signs the
# Android app. It then writes SHA256SUMS over all files, signs it as SHA256SUMS.minisig (trusted
# comment "temoto <version>"), uploads them and publishes the release. Temoto only updates itself
# to releases signed this way.
#
# Needs gh (logged in), git, sha256sum, minisign and the Android build tools. The keys are read
# from $TEMOTO_SIGNING_KEY, or else ~/.minisign/temoto.key, and from $TEMOTO_KEYSTORE, or else
# keystores/temoto.jks next to the repository. Both ask for their password.
set -eu

repo="samuelba/temoto"
app_id="dev.samuelba.apps.temoto"
root="$(cd "$(dirname "$0")/.." && pwd)"
public_key="$root/packaging/minisign.pub"
key="${TEMOTO_SIGNING_KEY:-$HOME/.minisign/temoto.key}"
keystore="${TEMOTO_KEYSTORE:-$root/../keystores/temoto.jks}"
certificate="$(cat "$root/packaging/android-cert.sha256")"

die() {
    printf 'sign-release: %s\n' "$*" >&2
    exit 1
}
has() { command -v "$1" >/dev/null 2>&1; }

[ $# -eq 1 ] || die "usage: sign-release.sh <tag>, e.g. v0.1.0"
version="${1#v}"
tag="v$version"
[ -f "$key" ] || die "no secret key at $key"
[ -f "$keystore" ] || die "no keystore at $keystore"
sed -n 2p "$public_key" | grep -q '^RW' ||
    die "packaging/minisign.pub is not an Ed25519 key, which older minisign and rsign need (minisign -G -E)"
for tool in gh git sha256sum minisign; do
    has "$tool" || die "needs $tool"
done
sdk="${ANDROID_HOME:-$HOME/Android/Sdk}"
tools="$(find "$sdk/build-tools" -mindepth 1 -maxdepth 1 2>/dev/null | sort -V | tail -n 1)"
[ -x "$tools/apksigner" ] && [ -x "$tools/aapt2" ] || die "no Android build tools in $sdk"

[ "$(gh release view "$tag" --repo "$repo" --json isDraft --jq .isDraft)" = true ] ||
    die "$tag is not a draft release"

git -C "$root" fetch --quiet origin main "refs/tags/$tag:refs/tags/$tag"
git -C "$root" merge-base --is-ancestor "$tag" FETCH_HEAD ||
    die "$tag is not on origin/main"

work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
trap 'exit 130' INT TERM

gh release download "$tag" --repo "$repo" --dir "$work"
unsigned="temoto-$version-unsigned.apk"
apk="temoto-$version.apk"
# An earlier run that stopped halfway leaves its files, and maybe the app already signed.
rm -f -- "$work/SHA256SUMS" "$work/SHA256SUMS.minisig"
app="$apk"
if [ -f "$work/$unsigned" ]; then
    rm -f -- "$work/$apk"
    app="$unsigned"
fi
expected="$(printf '%s\n' "$app" install.sh "temoto-$version-aarch64-linux.tar.gz" "temoto-$version-x86_64-linux.tar.gz" | sort)"
found="$(find "$work" -mindepth 1 -printf '%P\n' | sort)"
[ "$found" = "$expected" ] ||
    die "the draft must hold the installer, the two tarballs and the app, but has: $(echo "$found" | tr '\n' ' '). Has the release workflow finished?"

git -C "$root" show "$tag:scripts/install.sh" | cmp -s - "$work/install.sh" ||
    die "install.sh is not the one of $tag"
"$tools/aapt2" dump badging "$work/$app" | head -n 1 |
    grep -q "^package: name='$app_id' .*versionName='$version'" ||
    die "$app is not $app_id $version"

(cd "$work" && sha256sum -- *)
printf 'Sign and publish %s with these files? [y/N] ' "$tag"
read -r answer
[ "$answer" = y ] || die "nothing was signed"

if [ "$app" = "$unsigned" ]; then
    "$tools/apksigner" sign --ks "$keystore" --ks-key-alias temoto --v4-signing-enabled false \
        --out "$work/$apk" "$work/$unsigned"
fi
signers="$("$tools/apksigner" verify --print-certs "$work/$apk" |
    sed -n 's/^Signer .*certificate SHA-256 digest: //p')"
[ "$signers" = "$certificate" ] ||
    die "the app is signed by $signers, not by the key in packaging/android-cert.sha256"
rm -f -- "$work/$unsigned"

(cd "$work" && sha256sum -- * >SHA256SUMS)
signature="$work/SHA256SUMS.minisig"
minisign -S -s "$key" -m "$work/SHA256SUMS" -x "$signature" -t "temoto $version"
minisign -V -p "$public_key" -m "$work/SHA256SUMS" -x "$signature"

gh release upload "$tag" "$work/$apk" "$work/SHA256SUMS" "$signature" --clobber --repo "$repo"
if [ "$app" = "$unsigned" ]; then
    gh release delete-asset "$tag" "$unsigned" --yes --repo "$repo"
fi
gh release edit "$tag" --draft=false --latest --repo "$repo"
printf 'Published %s.\n' "$tag"
