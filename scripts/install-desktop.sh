#!/bin/sh
# Adds Glossplay to the application menu and to "Open with" for video and audio files,
# for the current user only (under ~/.local/share). It does not make Glossplay the default
# player for anything.
#
#   scripts/install-desktop.sh [PATH_TO_GLOSSPLAY]
#   scripts/install-desktop.sh --uninstall
#
# Without a path it uses the `glossplay` on PATH (where `cargo install` puts it), or else
# target/release/glossplay of this checkout.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
entry=$data/applications/glossplay.desktop
icon=$data/icons/hicolor/scalable/apps/glossplay.svg

refresh() {
    # Not every desktop needs these; none of them is an error if missing.
    command -v update-desktop-database >/dev/null 2>&1 &&
        update-desktop-database "$data/applications" >/dev/null 2>&1 || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 &&
        gtk-update-icon-cache -q -t "$data/icons/hicolor" >/dev/null 2>&1 || true
}

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$entry" "$icon"
    refresh
    echo "Removed $entry and $icon"
    exit 0
fi

if [ -n "${1:-}" ]; then
    exe=$1
elif command -v glossplay >/dev/null 2>&1; then
    exe=$(command -v glossplay)
elif [ -x "$root/target/release/glossplay" ]; then
    exe=$root/target/release/glossplay
else
    echo "glossplay was not found. Build it (cargo build --release) or install it" >&2
    echo "(cargo install --path crates/glossplay), or pass its path as an argument." >&2
    exit 1
fi
if [ ! -f "$exe" ] || [ ! -x "$exe" ]; then
    echo "$exe is not an executable file" >&2
    exit 1
fi
# The desktop does not always have the same PATH as a terminal, so write the full path.
exe=$(cd "$(dirname "$exe")" && pwd)/$(basename "$exe")

# An Exec line needs a path with spaces or other special characters in double quotes, and
# cannot hold a few characters at all.
# shellcheck disable=SC1003  # `'\'` is a backslash in a case pattern.
case $exe in
    *'"'* | *'`'* | *'$'* | *'\'* | *'|'* | *'&'*)
        echo "$exe has a character that cannot go into a menu entry" >&2
        exit 1
        ;;
    *[!A-Za-z0-9/._+-]*) exe="\"$exe\"" ;;
esac

mkdir -p "$(dirname "$entry")" "$(dirname "$icon")"
sed "s|^Exec=glossplay |Exec=$exe |" "$root/packaging/glossplay.desktop" > "$entry"
install -m 644 "$root/assets/icon.svg" "$icon"
refresh
echo "Installed $entry (runs $exe)"
