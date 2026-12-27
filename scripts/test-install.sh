#!/usr/bin/env bash
# Tests scripts/install.sh with made-up releases, a key made for the test, and a home of its own.
# Nothing is downloaded or installed for real. Needs minisign.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
releases="$work/releases"
home="$work/home"
arch="$(uname -m)"
tray_icon="scalable/apps/dev.samuelba.Temoto-tray.svg"

fail() {
    printf 'FAILED: %s\n%s\n' "$1" "$(cat "$work/said" 2>/dev/null)" >&2
    exit 1
}

# A release whose program only tells its version, and notes what else it is asked to do.
release() { # VERSION
    local bundle="temoto-$1-$arch-linux" folder="$releases/v$1"
    mkdir -p "$folder/$bundle"
    cp -R "$root/packaging" "$folder/$bundle/packaging"
    # Like the releases from before the tray had an icon of its own.
    [ "$1" != 0.1.0 ] || rm -- "$folder/$bundle/packaging/icons/hicolor/$tray_icon"
    cat >"$folder/$bundle/temoto" <<EOF
#!/bin/sh
[ "\$1" = --version ] && echo "temoto $1" && exit 0
echo "$1 \$* \${TEMOTO_VERSION-}\${TEMOTO_SHA256-}" >>"\$HOME/asked"
EOF
    chmod +x "$folder/$bundle/temoto"
    tar -C "$folder" -czf "$folder/$bundle.tar.gz" "$bundle"
    rm -r -- "${folder:?}/$bundle"
    (cd "$folder" && sha256sum -- *.tar.gz >SHA256SUMS)
    sign "$1" "temoto $1"
}

# Older versions of minisign only make this kind of key, and do not know -E.
new_key() { # NAME
    minisign -G -E -W -p "$work/$1.pub" -s "$work/$1" >/dev/null 2>&1 ||
        minisign -G -W -p "$work/$1.pub" -s "$work/$1" >/dev/null
}

sign() { # VERSION COMMENT
    minisign -S -s "$work/key" -m "$releases/v$1/SHA256SUMS" -t "$2" >/dev/null
}

# Only what the installer may use. `curl` serves the made-up releases.
tools() { # FOLDER TOOL...
    local folder="$1" tool
    shift
    mkdir -p "$folder"
    for tool in sh awk cat chmod cp grep gzip mkdir mktemp mv rm sed sha256sum tar uname "$@"; do
        ln -s "$(command -v "$tool")" "$folder/$tool"
    done
    cat >"$folder/curl" <<EOF
#!/bin/sh
for last; do url="\$last"; done
while [ \$# -gt 0 ]; do [ "\$1" = -o ] && out="\$2"; shift; done
case "\$url" in
    https://github.com/samuelba/temoto/releases/latest) printf '%s' "\${url%latest}tag/v\$(cat "$work/latest")" ;;
    https://github.com/samuelba/temoto/releases/download/*) cp "$releases/\${url#*/download/}" "\$out" 2>/dev/null ;;
    *) exit 22 ;;
esac
EOF
    chmod +x "$folder/curl"
}

path="$work/signed"
install() { # [VARIABLE=VALUE...] [-- OPTION...]
    local variables=()
    while [ $# -gt 0 ] && [ "$1" != -- ]; do
        variables+=("$1")
        shift
    done
    [ $# -eq 0 ] || shift
    env -i HOME="$home" PATH="$path" "${variables[@]}" sh -s -- "$@" <"$work/install.sh" >"$work/said" 2>&1
}

installed() {
    [ ! -e "$home/.local/bin/temoto" ] || "$home/.local/bin/temoto" --version
}

expect() { # WHAT VERSION TEXT
    [ "$(installed)" = "${2:+temoto $2}" ] || fail "$1: installed is \"$(installed)\""
    grep -qF -- "$3" "$work/said" || fail "$1: it does not say \"$3\""
}

new_key key
sed "s|^public_key=.*|public_key=\"$(sed -n 2p "$work/key.pub")\"|" "$root/scripts/install.sh" >"$work/install.sh"
tools "$work/signed" minisign
tools "$work/plain"
mkdir -p "$home"
release 0.1.0
release 0.2.0
release 0.3.0

echo 0.1.0 >"$work/latest"
install || fail "a first install"
expect "a first install" 0.1.0 "Installed Temoto 0.1.0"
expect "a first install" 0.1.0 "The signature is right."
data="$home/.local/share"
grep -qx "Exec=$home/.local/bin/temoto.*" "$data/applications/dev.samuelba.Temoto.desktop" ||
    fail "the desktop entry does not name the program"
[ "$(cat "$data/temoto/install-method")" = "$(printf 'method=script\nversion=0.1.0')" ] || fail "the marker"

install || fail "the same version"
expect "the same version" 0.1.0 "installed already"

echo 0.2.0 >"$work/latest"
install || fail "an update"
expect "an update" 0.2.0 "Updated Temoto to 0.2.0"
[ -r "$data/icons/hicolor/$tray_icon" ] || fail "the tray has no icon"
grep -qx "0.2.0 restart --if-running " "$home/asked" || fail "the service is not restarted"

head -c "$(($(wc -c <"$work/install.sh") - 20))" "$work/install.sh" >"$work/half"
env -i HOME="$home" PATH="$path" TEMOTO_VERSION=0.3.0 sh <"$work/half" >"$work/said" 2>&1 || true
[ "$(installed)" = "temoto 0.2.0" ] && [ ! -s "$work/said" ] || fail "half a script does something"

refused() { # WHAT TEXT [VARIABLE=VALUE...]
    local what="$1" text="$2"
    shift 2
    ! install "$@" || fail "$what was installed"
    expect "$what" 0.2.0 "$text"
}
sign 0.3.0 "temoto 0.2.0"
refused "a signature for another version" 'signed for "temoto 0.2.0"' TEMOTO_VERSION=0.3.0
new_key other
minisign -S -s "$work/other" -m "$releases/v0.3.0/SHA256SUMS" -t "temoto 0.3.0" >/dev/null
refused "a foreign signature" "not signed by its release key" TEMOTO_VERSION=0.3.0
sign 0.3.0 "temoto 0.3.0"
refused "a wrong checksum" "does not match its checksum" TEMOTO_VERSION=0.3.0 TEMOTO_SHA256=abc
mv "$releases/v0.3.0/SHA256SUMS.minisig" "$work/aside"
refused "a missing signature" "cannot download the signature" TEMOTO_VERSION=0.3.0
mv "$work/aside" "$releases/v0.3.0/SHA256SUMS.minisig"
refused "a missing release" "cannot download Temoto 9.9.9" TEMOTO_VERSION=9.9.9
refused "an odd version" "is not a version" TEMOTO_VERSION=../0.3.0

chmod a-w "$data/applications"
if [ ! -w "$data/applications" ]; then
    refused "an install that cannot finish" "ermission denied" TEMOTO_VERSION=0.3.0
fi
chmod u+w "$data/applications"
[ -z "$(find "$home/.local/bin" -name '.temoto.*')" ] || fail "a failed install leaves files"
sum="$(cut -d ' ' -f 1 "$releases/v0.2.0/SHA256SUMS")"
install TEMOTO_VERSION=0.2.0 TEMOTO_SHA256="$sum" -- --force || fail "the updater's way"
[ "$(tail -n 1 "$home/asked")" = "0.2.0 restart --if-running " ] || fail "the service hears of the installer's variables"

path="$work/plain"
echo "changed" >>"$releases/v0.3.0/temoto-0.3.0-$arch-linux.tar.gz"
refused "a changed archive" "does not match its checksum" TEMOTO_VERSION=0.3.0
install TEMOTO_VERSION=v0.1.0 || fail "an older version without minisign"
expect "an older version without minisign" 0.1.0 "Only the checksum is checked."

install -- --uninstall || fail "uninstalling"
expect "uninstalling" "" "Removed Temoto."
[ -z "$(find "$home/.local" -type f)" ] || fail "uninstalling leaves $(find "$home/.local" -type f)"
echo "The installer works."
