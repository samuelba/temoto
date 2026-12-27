#!/bin/sh
# Installs or updates Temoto for the current user, without sudo, from a folder that
# scripts/package.sh built:
#
#   scripts/install.sh --from dist/temoto-0.1.0-x86_64-linux
#
#   --from DIR     the folder to install from
#   --uninstall    remove Temoto; your deck and paired phones stay
#
# Files: ~/.local/bin/temoto, and the desktop entry, icons and metainfo under ~/.local/share.
set -eu

app_id="dev.samuelba.Temoto"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}"
binary="$bin_dir/temoto"
autostart="$config_dir/autostart/$app_id.desktop"
usb_rule="/etc/udev/rules.d/70-temoto.rules"
icon_files="scalable/apps/$app_id.svg symbolic/apps/$app_id-symbolic.svg"

say() { printf '%s\n' "$*"; }
die() {
    printf 'temoto install: %s\n' "$*" >&2
    exit 1
}
has() { command -v "$1" >/dev/null 2>&1; }
usage() { say "Usage: install.sh --from DIR | --uninstall"; }

from=""
uninstall=0
while [ $# -gt 0 ]; do
    case "$1" in
        --uninstall) uninstall=1 ;;
        --from)
            [ $# -ge 2 ] || die "--from needs a folder"
            from="$2"
            shift
            ;;
        --from=*) from="${1#--from=}" ;;
        -h | --help)
            usage
            exit 0
            ;;
        *) die "unknown option $1" ;;
    esac
    shift
done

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
    [ -e "$binary" ] || die "Temoto is not installed in $bin_dir"
    "$binary" quit >/dev/null 2>&1 || true
    rm -f -- "$binary" "$autostart" \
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

[ "$(uname -s)" = Linux ] || die "Temoto runs on Linux only"

if [ "$uninstall" = 1 ]; then
    do_uninstall
    exit 0
fi
if [ -z "$from" ]; then
    usage >&2
    exit 2
fi

[ -x "$from/temoto" ] || die "$from has no temoto binary. Nothing was installed."
version="$("$from/temoto" --version 2>/dev/null | awk '{ print $2 }')" || true
[ -n "$version" ] || die "$from/temoto does not run on this system. Nothing was installed."
for file in "$app_id.desktop" "$app_id.metainfo.xml"; do
    [ -r "$from/packaging/$file" ] || die "$from has no packaging/$file. Nothing was installed."
done
for icon in $icon_files; do
    [ -r "$from/packaging/icons/hicolor/$icon" ] || die "$from has no icon $icon. Nothing was installed."
done
exec_path="$(desktop_exec "$binary")"
is_update=0
[ ! -e "$binary" ] || is_update=1

# Written next to the old binary and renamed over it, so a running Temoto keeps working.
mkdir -p "$bin_dir"
cp "$from/temoto" "$bin_dir/.temoto.new"
chmod 755 "$bin_dir/.temoto.new"
mv -f "$bin_dir/.temoto.new" "$binary"

# The desktop entry names the binary by full path, so it starts even when $bin_dir is not on
# the session's PATH.
mkdir -p "$data_dir/applications" "$data_dir/metainfo"
sed "s|^Exec=temoto|Exec=$exec_path|" "$from/packaging/$app_id.desktop" \
    >"$data_dir/applications/.$app_id.new"
mv -f "$data_dir/applications/.$app_id.new" "$data_dir/applications/$app_id.desktop"
cp "$from/packaging/$app_id.metainfo.xml" "$data_dir/metainfo/"
for icon in $icon_files; do
    mkdir -p "$data_dir/icons/hicolor/${icon%/*}"
    cp "$from/packaging/icons/hicolor/$icon" "$data_dir/icons/hicolor/$icon"
done
refresh_icon_cache
refresh_desktop_entries

# Both may still belong to a build that ran from elsewhere.
if [ -e "$autostart" ] && ! grep -q '^Hidden *= *true' "$autostart"; then
    "$binary" autostart on || say "Turn starting with the desktop off and on again in Temoto."
fi
"$binary" restart --if-running ||
    say "Temoto did not restart in the background. Open it from your apps to start it."

if [ "$is_update" = 1 ]; then
    say "Updated Temoto to $version. If its window is open, close it and open it again."
    exit 0
fi

say "Installed Temoto $version to $binary."
say "Open Temoto from your apps, and pair your phone there."
case ":$PATH:" in
    *":$bin_dir:"*) ;;
    *) say "Add $bin_dir to your PATH to run \`temoto\` from a shell." ;;
esac
