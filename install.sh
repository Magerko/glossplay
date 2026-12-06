#!/bin/sh
# Builds Glossplay from source and installs it for the current user. It never uses sudo.
#
#   curl -fsSL https://raw.githubusercontent.com/Magerko/glossplay/main/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/Magerko/glossplay/main/install.sh | sh -s -- --uninstall
#
# Options:
#   --prefix DIR    install the program into DIR/bin (default: ~/.local)
#   --ref REF       build this branch or tag instead of the default branch
#   --no-desktop    do not add Glossplay to the application menu (Linux)
#   --uninstall     remove what this script installed
#   -h, --help      show this text
#
# Run from a checkout of the repository, it builds that checkout instead of cloning.
# GLOSSPLAY_REPO overrides the address the source is cloned from.
#
# Everything is inside main(), which is called on the last line: a download that breaks
# off half way runs nothing.

set -eu

REPO=${GLOSSPLAY_REPO:-https://github.com/Magerko/glossplay}
MIN_RUST_MAJOR=1
MIN_RUST_MINOR=95

say() { printf '%s\n' "$*"; }
warn() { printf 'warning: %s\n' "$*" >&2; }
die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}
have() { command -v "$1" >/dev/null 2>&1; }

usage() {
    cat <<'TEXT'
Builds Glossplay from source and installs it for the current user (no sudo).

  install.sh [--prefix DIR] [--ref REF] [--no-desktop]
  install.sh --uninstall [--prefix DIR]

  --prefix DIR    install the program into DIR/bin (default: ~/.local)
  --ref REF       build this branch or tag instead of the default branch
  --no-desktop    do not add Glossplay to the application menu (Linux)
  --uninstall     remove what this script installed
  -h, --help      show this text
TEXT
}

# The package manager's name for the system, from /etc/os-release or uname.
system_kind() {
    if [ "$(uname -s)" = "Darwin" ]; then
        echo macos
        return
    fi
    ids=$( (
        # shellcheck disable=SC1091
        . /etc/os-release 2>/dev/null
        echo "${ID:-} ${ID_LIKE:-}"
    ) 2>/dev/null || true)
    case " $ids " in
        *" arch "* | *" manjaro "*) echo arch ;;
        *" debian "* | *" ubuntu "*) echo debian ;;
        *) echo other ;;
    esac
}

# What to install to build the program.
build_hint() {
    case $(system_kind) in
        arch) echo "sudo pacman -S base-devel pkgconf zstd sqlite" ;;
        debian) echo "sudo apt install build-essential pkg-config libzstd-dev libsqlite3-dev" ;;
        macos) echo "brew install pkg-config zstd" ;;
        *) echo "a C compiler, pkg-config and the development files of zstd and SQLite" ;;
    esac
}

# What to install to run it.
run_hint() {
    case $(system_kind) in
        arch) echo "sudo pacman -S mpv ffmpeg" ;;
        debian) echo "sudo apt install libmpv2 ffmpeg" ;;
        macos) echo "brew install mpv ffmpeg" ;;
        *) echo "mpv's library (libmpv) and FFmpeg, with your package manager" ;;
    esac
}

rust_is_new_enough() {
    version=$(rustc --version 2>/dev/null | sed -n 's/^rustc \([0-9][0-9]*\)\.\([0-9][0-9]*\).*/\1 \2/p')
    [ -n "$version" ] || return 1
    major=${version% *}
    minor=${version#* }
    [ "$major" -gt "$MIN_RUST_MAJOR" ] ||
        { [ "$major" -eq "$MIN_RUST_MAJOR" ] && [ "$minor" -ge "$MIN_RUST_MINOR" ]; }
}

check_build_tools() {
    have git || die "git is needed to download the source."
    if ! have cargo || ! have rustc; then
        die "Rust is needed to build Glossplay: https://rustup.rs (version $MIN_RUST_MAJOR.$MIN_RUST_MINOR or newer)."
    fi
    rust_is_new_enough ||
        die "Rust $MIN_RUST_MAJOR.$MIN_RUST_MINOR or newer is needed, this is $(rustc --version). Update it with: rustup update"
    if ! have cc && ! have gcc && ! have clang; then
        die "A C compiler is needed. Install: $(build_hint)"
    fi
    if ! have pkg-config; then
        die "pkg-config is needed. Install: $(build_hint)"
    fi
    pkg-config --exists libzstd sqlite3 ||
        die "The development files of zstd and SQLite are needed. Install: $(build_hint)"
}

# The player needs these to run, not to build, so a miss is a warning.
check_run_tools() {
    if [ "$(uname -s)" = "Darwin" ]; then
        [ -e /opt/homebrew/lib/libmpv.dylib ] || [ -e /usr/local/lib/libmpv.dylib ] ||
            warn "mpv's library was not found. Before the first start install: $(run_hint)"
    else
        # ldconfig is often not on a user's PATH, but is in /sbin.
        ldconfig=$(command -v ldconfig || true)
        for candidate in /sbin/ldconfig /usr/sbin/ldconfig; do
            if [ -z "$ldconfig" ] && [ -x "$candidate" ]; then
                ldconfig=$candidate
            fi
        done
        if [ -n "$ldconfig" ] && ! "$ldconfig" -p 2>/dev/null | grep -q 'libmpv\.so'; then
            warn "mpv's library was not found. Before the first start install: $(run_hint)"
        fi
    fi
    have ffmpeg || warn "FFmpeg was not found. Before the first start install: $(run_hint)"
}

uninstall() {
    prefix=$1
    data=${XDG_DATA_HOME:-$HOME/.local/share}
    rm -f "$prefix/bin/glossplay" \
        "$data/applications/glossplay.desktop" \
        "$data/icons/hicolor/scalable/apps/glossplay.svg"
    # Not every desktop needs its caches refreshed; none of it is an error if missing.
    if have update-desktop-database; then
        update-desktop-database "$data/applications" >/dev/null 2>&1 || true
    fi
    if have gtk-update-icon-cache && [ -d "$data/icons/hicolor" ]; then
        gtk-update-icon-cache -q -t "$data/icons/hicolor" >/dev/null 2>&1 || true
    fi
    say "Removed $prefix/bin/glossplay and the menu entry. Your settings and words are kept."
}

main() {
    prefix=$HOME/.local
    ref=
    desktop=1
    remove=0
    while [ $# -gt 0 ]; do
        case $1 in
            --prefix)
                [ $# -ge 2 ] || die "--prefix needs a folder."
                prefix=$2
                shift
                ;;
            --ref)
                [ $# -ge 2 ] || die "--ref needs a branch or tag."
                ref=$2
                shift
                ;;
            --no-desktop) desktop=0 ;;
            --uninstall) remove=1 ;;
            -h | --help)
                usage
                exit 0
                ;;
            *) die "unknown option: $1 (try --help)" ;;
        esac
        shift
    done

    if [ "$remove" = 1 ]; then
        uninstall "$prefix"
        exit 0
    fi

    check_build_tools
    check_run_tools

    # A real file named $0 means the script was run from a checkout, not piped from curl.
    src=
    if [ -f "$0" ]; then
        here=$(cd "$(dirname "$0")" && pwd)
        if [ -f "$here/crates/glossplay/Cargo.toml" ]; then
            src=$here
        fi
    fi
    if [ -z "$src" ]; then
        tmp=$(mktemp -d "${TMPDIR:-/tmp}/glossplay-install.XXXXXX")
        trap 'rm -rf "$tmp"' EXIT INT TERM
        say "Downloading the source…"
        if [ -n "$ref" ]; then
            git clone --quiet --depth 1 --branch "$ref" "$REPO" "$tmp/src"
        else
            git clone --quiet --depth 1 "$REPO" "$tmp/src"
        fi
        src=$tmp/src
    fi

    say "Building Glossplay. This takes a few minutes the first time…"
    (cd "$src" && cargo build --release --locked -p glossplay)
    exe=${CARGO_TARGET_DIR:-$src/target}/release/glossplay
    [ -x "$exe" ] || die "the build did not produce $exe"

    mkdir -p "$prefix/bin"
    # Copied under another name and moved over, so a copy that is running can be replaced.
    cp "$exe" "$prefix/bin/glossplay.new"
    chmod 755 "$prefix/bin/glossplay.new"
    mv -f "$prefix/bin/glossplay.new" "$prefix/bin/glossplay"
    say "Installed $prefix/bin/glossplay"

    if [ "$desktop" = 1 ] && [ "$(uname -s)" = "Linux" ]; then
        sh "$src/scripts/install-desktop.sh" "$prefix/bin/glossplay"
    fi

    case ":$PATH:" in
        *":$prefix/bin:"*) ;;
        *) say "Add $prefix/bin to your PATH to start it from a terminal." ;;
    esac
    say "Done. Start it with: glossplay"
}

main "$@"
