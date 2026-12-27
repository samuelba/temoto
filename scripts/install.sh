#!/bin/sh
# Installs or updates Temoto for the current user, without sudo:
#
#   curl -fsSL https://github.com/samuelba/temoto/releases/latest/download/install.sh | sh
#
# Running it again updates to the latest release. Options (after `sh -s --` when piped):
#   --force        install again even if this version is installed already
#   --uninstall    remove Temoto; your deck and paired phones stay
#   --from DIR     install a folder that scripts/package.sh built, instead of a release
# Environment: TEMOTO_VERSION chooses a release (e.g. 0.2.0). TEMOTO_FORCE=1, TEMOTO_UNINSTALL=1
# and TEMOTO_FROM=DIR do the same as the options. TEMOTO_SHA256 is the checksum of the archive,
# which Temoto passes when it updates itself, after it checked the release's signature.
#
# With minisign or rsign installed, the download is checked against the release's signature.
# Without them, only against its checksums.
#
# Files: ~/.local/bin/temoto, and the desktop entry, icons and metainfo under ~/.local/share.
set -eu

repo="https://github.com/samuelba/temoto"
app_id="dev.samuelba.Temoto"
# The same as in packaging/minisign.pub.
public_key="RWQ7casNJPIgREgg/fKE+wJ9/nCtxx8zeOnf/aJZoMqC/Jc2MfXoEEoS"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}"
binary="$bin_dir/temoto"
marker="$data_dir/temoto/install-method"
autostart="$config_dir/autostart/$app_id.desktop"
usb_rule="/etc/udev/rules.d/70-temoto.rules"
# Releases up to 0.3.0 do not have this one.
tray_icon="scalable/apps/$app_id-tray.svg"
icon_files="scalable/apps/$app_id.svg symbolic/apps/$app_id-symbolic.svg $tray_icon"

force="${TEMOTO_FORCE:-0}"
uninstall="${TEMOTO_UNINSTALL:-0}"
from="${TEMOTO_FROM:-}"
wanted="${TEMOTO_VERSION:-}"
checked_sha256="${TEMOTO_SHA256:-}"
# The service that starts anew must not hand these on to what it starts.
unset TEMOTO_FORCE TEMOTO_UNINSTALL TEMOTO_FROM TEMOTO_VERSION TEMOTO_SHA256
tmp=""
new=""

say() { printf '%s\n' "$*"; }
die() {
    printf 'temoto install: %s\n' "$*" >&2
    exit 1
}
has() { command -v "$1" >/dev/null 2>&1; }
clean_up() {
    [ -z "$tmp" ] || rm -rf -- "$tmp"
    [ -z "$new" ] || rm -f -- "$new"
}

read_options() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --force) force=1 ;;
            --uninstall) uninstall=1 ;;
            --from)
                [ $# -ge 2 ] || die "--from needs a folder"
                from="$2"
                shift
                ;;
            --from=*) from="${1#--from=}" ;;
            -h | --help)
                say "Usage: install.sh [--force] [--uninstall] [--from DIR]"
                say "Set TEMOTO_VERSION to install a certain release."
                exit 0
                ;;
            *) die "unknown option $1" ;;
        esac
        shift
    done
}

fetch() { # URL FILE
    if has curl; then
        curl -fsSL --proto '=https' --tlsv1.2 --connect-timeout 30 --speed-limit 1000 --speed-time 60 \
            -o "$2" "$1"
    elif has wget; then
        wget -q --https-only --timeout=60 --tries=2 -O "$2" "$1"
    else
        die "needs curl or wget"
    fi
}

# Read from where the page of the latest release leads.
latest_version() {
    if has curl; then
        url="$(curl -fsSLI --proto '=https' --max-time 60 -o /dev/null -w '%{url_effective}' "$repo/releases/latest")" || true
    elif has wget; then
        # Without -q, because wget2 then hides the headers too.
        url="$(wget --https-only --timeout=60 --tries=2 -S --spider --max-redirect=0 "$repo/releases/latest" 2>&1 |
            tr -d '\r' | sed -n 's/^ *[Ll]ocation: *\([^ ]*\).*/\1/p' | tail -n 1)" || true
    else
        die "needs curl or wget"
    fi
    case "$url" in
        "$repo"/releases/tag/v*) printf '%s\n' "${url##*/tag/v}" ;;
        *) die "cannot find the latest release at $repo/releases" ;;
    esac
}

installed_version() {
    [ -x "$binary" ] || return 0
    "$binary" --version 2>/dev/null | awk '{ print $2 }'
}

sha256() {
    if has sha256sum; then
        sha256sum "$1" | awk '{ print $1 }'
    elif has shasum; then
        shasum -a 256 "$1" | awk '{ print $1 }'
    else
        die "needs sha256sum or shasum to check the download"
    fi
}

# Checks that the release key signed the checksums, for this very version.
check_signature() { # DIR
    if has minisign; then
        minisign -V -q -P "$public_key" -m "$1/SHA256SUMS" -x "$1/SHA256SUMS.minisig" >/dev/null
    else
        rsign verify -q -P "$public_key" -x "$1/SHA256SUMS.minisig" "$1/SHA256SUMS" >/dev/null
    fi || die "the checksums of Temoto $version are not signed by its release key. Nothing was installed."
    comment="$(sed -n 's/^trusted comment: //p' "$1/SHA256SUMS.minisig")"
    [ "$comment" = "temoto $version" ] ||
        die "the checksums are signed for \"$comment\", not \"temoto $version\". Nothing was installed."
}

expected_sha256() { # DIR ARCHIVE
    if [ -n "$checked_sha256" ]; then
        printf '%s\n' "$checked_sha256"
        return 0
    fi
    fetch "$repo/releases/download/v$version/SHA256SUMS" "$1/SHA256SUMS" ||
        die "cannot download the checksums. Nothing was installed."
    if has minisign || has rsign; then
        fetch "$repo/releases/download/v$version/SHA256SUMS.minisig" "$1/SHA256SUMS.minisig" ||
            die "cannot download the signature. Nothing was installed."
        check_signature "$1"
        say "The signature is right." >&2
    else
        say "Only the checksum is checked. Install minisign to also check the signature." >&2
    fi
    awk -v name="$2" '$2 == name || $2 == "*" name { print $1 }' "$1/SHA256SUMS"
}

# Leaves the unpacked release in $from.
download() {
    case "$(uname -m)" in
        x86_64 | amd64) arch=x86_64 ;;
        aarch64 | arm64) arch=aarch64 ;;
        *) die "there is no Temoto for $(uname -m), only for x86_64 and aarch64" ;;
    esac
    tmp="$(mktemp -d)"
    bundle="temoto-$version-$arch-linux"
    say "Downloading Temoto $version"
    fetch "$repo/releases/download/v$version/$bundle.tar.gz" "$tmp/$bundle.tar.gz" ||
        die "cannot download Temoto $version for $arch. Nothing was installed."
    expected="$(expected_sha256 "$tmp" "$bundle.tar.gz")"
    [ -n "$expected" ] || die "$bundle.tar.gz is missing from the checksums. Nothing was installed."
    [ "$(sha256 "$tmp/$bundle.tar.gz")" = "$expected" ] ||
        die "the download does not match its checksum. Nothing was installed."
    tar -xzf "$tmp/$bundle.tar.gz" -C "$tmp"
    from="$tmp/$bundle"
}

# The Exec key of a desktop entry. Paths with characters that need escaping are refused.
desktop_exec() {
    case "$1" in
        *[\"\`\$\\%\&\|]*) die "cannot write a desktop entry for $1 (it contains \", \`, \$, \\, %, & or |)" ;;
        *[!A-Za-z0-9/._+-]*) printf '"%s"' "$1" ;;
        *) printf '%s' "$1" ;;
    esac
}

# Other installers may have left an icon cache here, which hides icons it does not list.
refresh_icon_cache() {
    icon_dir="$data_dir/icons/hicolor"
    [ -f "$icon_dir/icon-theme.cache" ] || return 0
    for tool in gtk-update-icon-cache gtk4-update-icon-cache; do
        if has "$tool"; then
            "$tool" -q -f -t "$icon_dir" 2>/dev/null && return 0
        fi
    done
    rm -f -- "$icon_dir/icon-theme.cache"
}

refresh_desktop_entries() {
    if has update-desktop-database; then
        update-desktop-database -q "$data_dir/applications" 2>/dev/null || true
    fi
}

do_uninstall() {
    [ -e "$binary" ] || [ -e "$marker" ] || die "Temoto is not installed in $bin_dir"
    "$binary" quit >/dev/null 2>&1 || true
    rm -f -- "$binary" "$marker" "$autostart" \
        "$data_dir/applications/$app_id.desktop" \
        "$data_dir/metainfo/$app_id.metainfo.xml"
    for icon in $icon_files; do
        rm -f -- "$data_dir/icons/hicolor/$icon"
    done
    refresh_icon_cache
    refresh_desktop_entries
    say "Removed Temoto. Close its window if it is still open. Your deck and paired phones stay in $config_dir/temoto and $data_dir/temoto."
    if [ -e "$usb_rule" ]; then
        say "The USB rule stays too. Remove it with: sudo rm $usb_rule"
    fi
}

# Puts the folder $from in place.
install_folder() {
    [ -x "$from/temoto" ] || die "$from has no temoto binary. Nothing was installed."
    version="$("$from/temoto" --version 2>/dev/null | awk '{ print $2 }')" || true
    [ -n "$version" ] || die "$from/temoto does not run on this system. Nothing was installed."
    for file in "$app_id.desktop" "$app_id.metainfo.xml"; do
        [ -r "$from/packaging/$file" ] || die "$from has no packaging/$file. Nothing was installed."
    done
    for icon in $icon_files; do
        [ -r "$from/packaging/icons/hicolor/$icon" ] || [ "$icon" = "$tray_icon" ] ||
            die "$from has no icon $icon. Nothing was installed."
    done
    exec_path="$(desktop_exec "$binary")"

    mkdir -p "$bin_dir" "${marker%/*}"
    new="$(mktemp "$bin_dir/.temoto.XXXXXX")"
    cp "$from/temoto" "$new"
    chmod 755 "$new"

    # The desktop entry names the binary by full path, so it starts even when $bin_dir is not on
    # the session's PATH.
    mkdir -p "$data_dir/applications" "$data_dir/metainfo"
    sed "s|^Exec=temoto|Exec=$exec_path|" "$from/packaging/$app_id.desktop" \
        >"$data_dir/applications/.$app_id.new"
    mv -f "$data_dir/applications/.$app_id.new" "$data_dir/applications/$app_id.desktop"
    cp "$from/packaging/$app_id.metainfo.xml" "$data_dir/metainfo/"
    for icon in $icon_files; do
        [ -r "$from/packaging/icons/hicolor/$icon" ] || continue
        mkdir -p "$data_dir/icons/hicolor/${icon%/*}"
        cp "$from/packaging/icons/hicolor/$icon" "$data_dir/icons/hicolor/$icon"
    done
    refresh_icon_cache
    refresh_desktop_entries

    # Renamed over the old binary, so that a running Temoto keeps working, and only once the rest
    # is in place.
    mv -f "$new" "$binary"
    new=""
    printf 'method=script\nversion=%s\n' "$version" >"$marker"

    # Both may still belong to a build that ran from elsewhere.
    if [ -e "$autostart" ] && ! grep -q '^Hidden *= *true' "$autostart"; then
        "$binary" autostart on || say "Turn starting with the desktop off and on again in Temoto."
    fi
    "$binary" restart --if-running ||
        say "Temoto did not restart in the background. Open it from your apps to start it."
}

main() {
    read_options "$@"
    trap clean_up EXIT
    trap 'exit 130' INT TERM
    [ "$(uname -s)" = Linux ] || die "Temoto runs on Linux only"
    if [ "$uninstall" = 1 ]; then
        do_uninstall
        return 0
    fi
    [ ! -e /usr/bin/temoto ] ||
        die "Temoto is installed as a package already (/usr/bin/temoto). Update it with your package manager, or remove it first."

    previous="$(installed_version)" || true
    if [ -z "$from" ]; then
        version="$wanted"
        [ -n "$version" ] || version="$(latest_version)"
        version="${version#v}"
        case "$version" in
            "" | *[!0-9A-Za-z.+-]*) die "\"$version\" is not a version such as 0.2.0" ;;
        esac
        if [ "$previous" = "$version" ] && [ "$force" != 1 ]; then
            say "Temoto $version is installed already. Use --force to install it again."
            return 0
        fi
        download
    fi
    install_folder

    if [ -n "$previous" ]; then
        say "Updated Temoto to $version. If its window is open, close it and open it again."
        return 0
    fi
    say "Installed Temoto $version to $binary."
    say "Open Temoto from your apps, and pair your phone there."
    case ":$PATH:" in
        *":$bin_dir:"*) ;;
        *) say "Add $bin_dir to your PATH to run \`temoto\` from a shell." ;;
    esac
}

# Last, so that a download of this script that broke off does nothing.
main "$@"
