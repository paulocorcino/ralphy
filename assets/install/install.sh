#!/bin/sh
# Install Ralphy for this user on Linux or macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.sh | sh
#
# It downloads the newest release for this computer, checks its SHA-256,
# runs `ralphy install`, adds Ralphy to the menu, starts it, and ends
# with `ralphy doctor`. Nothing needs root.
#
# Settings, all optional:
#   RALPHY_VERSION=v0.1.0-rc.40   install this release instead of the newest
#   RALPHY_DAEMON=1               also start the daemon at sign-in
#   RALPHY_ALLOWED_HOST=<name>    with RALPHY_DAEMON=1: the domain of a proxy on this
#                                 computer that serves the ADE; the login is required
#   RALPHY_ALLOW_ROOT=1           install as root with no question
#   RALPHY_INSTALL_DIR=<folder>   put ralphy in this folder (`ralphy install --dir`)
#   RALPHY_TRAY_START=0           add Ralphy to the menu, but do not start it
#   RALPHY_TRAY_LOGIN=0           do not start Ralphy when you log in
#   RALPHY_RELEASES_URL           where the release list is read (for tests)
#   RALPHY_DOWNLOAD_URL           where the archives are read (for tests)

set -eu

REPO="paulocorcino/ralphy"
RELEASES_URL="${RALPHY_RELEASES_URL:-https://api.github.com/repos/$REPO/releases}"
DOWNLOAD_URL="${RALPHY_DOWNLOAD_URL:-https://github.com/$REPO/releases/download}"
# HTTPS only, except when a test points the script at a local fixture.
PROTO="=https"
if [ -n "${RALPHY_RELEASES_URL:-}${RALPHY_DOWNLOAD_URL:-}" ]; then
    PROTO="=https,http"
fi

say() {
    printf '%s\n' "$*"
}

fail() {
    printf 'ralphy install: %s\n' "$*" >&2
    exit 1
}

# Write the body of $1 to $2, with curl or wget.
fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --proto "$PROTO" --proto-redir "$PROTO" -o "$2" "$1"
    elif command -v wget >/dev/null 2>&1; then
        if [ "$PROTO" = "=https" ]; then
            wget -q --https-only -O "$2" "$1"
        else
            wget -q -O "$2" "$1"
        fi
    else
        fail "this needs curl or wget to download Ralphy"
    fi
}

# Root is allowed, never wanted: everything Ralphy writes belongs to one user.
check_root() {
    [ "$(id -u)" = 0 ] || return 0
    say "warning: this runs as root. Ralphy does not need root: it installs for one user,"
    say "and everything it writes would belong to root."
    [ "${RALPHY_ALLOW_ROOT:-}" = 1 ] && return 0
    if ! (: </dev/tty) 2>/dev/null; then
        fail "there is no terminal to ask in. Run it as a normal user, or set RALPHY_ALLOW_ROOT=1"
    fi
    printf 'Continue anyway? [y/N] ' >/dev/tty
    read -r answer </dev/tty || answer=""
    case "$answer" in
        y | Y | yes) ;;
        *) fail "stopped. Run it again as a normal user" ;;
    esac
}

detect_target() {
    case "$(uname -s)" in
        Linux) os=linux ;;
        Darwin) os=macos ;;
        *) fail "there is no Ralphy build for $(uname -s). On Windows, use install.ps1" ;;
    esac
    case "$(uname -m)" in
        x86_64 | amd64) arch=x64 ;;
        aarch64 | arm64) arch=arm64 ;;
        *) arch="$(uname -m)" ;;
    esac
    case "$os-$arch" in
        linux-x64 | linux-arm64 | macos-x64 | macos-arm64) printf '%s' "$os-$arch" ;;
        *) fail "there is no Ralphy build for $os-$arch: build it with cargo (see docs/BUILDING.md)" ;;
    esac
}

# The newest release on the rc channel, which admits every release. The list
# comes newest first, and a draft is not visible without a token. A limit: the
# list is in the order the releases were made, not in version order as
# `ralphy update` reads it; the two differ only for a release made out of turn.
pick_tag() {
    if [ -n "${RALPHY_VERSION:-}" ]; then
        printf '%s' "$RALPHY_VERSION"
        return
    fi
    fetch "$RELEASES_URL?per_page=10" "$tmp/releases.json" ||
        fail "could not read the release list from $RELEASES_URL"
    tag="$(grep -o '"tag_name"[[:space:]]*:[[:space:]]*"[^"]*"' "$tmp/releases.json" |
        head -n 1 | sed 's/.*"\([^"]*\)"$/\1/')"
    [ -n "$tag" ] || fail "the release list from $RELEASES_URL names no release"
    printf '%s' "$tag"
}

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

# Where `ralphy install` puts the binary. The binary answers, so the default
# folder is decided in one place.
installed_binary() {
    if [ -n "${RALPHY_INSTALL_DIR:-}" ]; then
        "$1" install --print-path --dir "$RALPHY_INSTALL_DIR"
    else
        "$1" install --print-path
    fi
}

# Lingering keeps the daemon running with no one signed in. A desktop session
# does not need it. The user is named: with no login session (cloud-init),
# there is no session to read it from.
enable_linger() {
    if loginctl enable-linger "$(id -un)" 2>/dev/null; then
        say "Lingering is on: the daemon runs with no one signed in."
    else
        say "Could not turn on lingering. Run: sudo loginctl enable-linger $(id -un)"
        return 1
    fi
}

# `ralphy daemon install` talks to the systemd manager of this user. Without a
# login session, lingering starts that manager in the background, and nothing
# sets the variable that says where it listens.
wait_for_user_manager() {
    XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
    export XDG_RUNTIME_DIR
    tries=30
    until systemctl --user show-environment >/dev/null 2>&1; do
        tries=$((tries - 1))
        [ "$tries" -gt 0 ] || fail "systemd did not start for $(id -un), so the daemon was not set up"
        sleep 1
    done
}

prepare_service() {
    [ "$(uname -s)" = Linux ] || return 0
    [ -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] || return 0
    if enable_linger; then
        wait_for_user_manager
    fi
}

# Add Ralphy to the applications menu, then start the tray once. Exit code 2
# means no desktop session: `tray install` printed why, and there is no tray to
# start. Another failure is a warning: ralphy works without the menu entry.
# A tray started as root would start its daemon as root and own the store.
# This script comes from main, so it can be newer than the release it installs.
# A release with no tray is skipped: its refusal would also exit with 2.
# A release with no `--no-login` does not start the tray at login by itself.
install_tray() {
    tray_help="$("$1" tray install --help 2>/dev/null)" || return 0
    tray_status=0
    case "$tray_help" in
        *--no-login*)
            if [ "${RALPHY_TRAY_LOGIN:-}" = 0 ]; then
                "$1" tray install --no-login || tray_status=$?
            else
                "$1" tray install || tray_status=$?
            fi
            [ "$tray_status" != 0 ] || login_settled=1
            ;;
        *) "$1" tray install || tray_status=$? ;;
    esac
    [ "$tray_status" != 2 ] || return 0
    if [ "$tray_status" != 0 ]; then
        say "warning: ralphy tray install failed (exit $tray_status), so Ralphy is not in the menu."
        say "Run it again: ralphy tray install"
        return 0
    fi
    [ "${RALPHY_TRAY_START:-}" != 0 ] || return 0
    if [ "$(id -u)" = 0 ]; then
        say "Ralphy was not started as root. Install it as a normal user to open it."
        return 0
    fi
    store="${RALPHY_DAEMON_DIR:-$HOME/.ralphy}"
    mkdir -p "$store"
    # Its own session, so the tray outlives this script and its terminal.
    if command -v setsid >/dev/null 2>&1; then
        setsid -f "$1" tray >>"$store/tray.log" 2>&1 </dev/null
    else
        nohup "$1" tray >>"$store/tray.log" 2>&1 </dev/null &
    fi
    say "Started Ralphy. Its icon is in the system tray."
}

# The last lines of the output are what the person reads, so they list what is
# left to do, in order. $1: the install folder, $2: the doctor exit code.
next_steps() {
    n=0
    say ""
    say "Next steps:"
    case ":$PATH:" in
        *":$1:"*) ;;
        *)
            n=$((n + 1))
            say "  $n. Open a new terminal, or run this in this one: export PATH=\"$1:\$PATH\""
            ;;
    esac
    if [ "$2" = 1 ]; then
        n=$((n + 1))
        say "  $n. Install each tool marked [miss] above, then run: ralphy doctor"
    fi
    if [ "${RALPHY_DAEMON:-}" != 1 ] && [ "$login_settled" = 0 ]; then
        n=$((n + 1))
        say "  $n. Start Ralphy at sign-in: ralphy daemon install"
    fi
    [ "$n" -gt 0 ] || say "  None. Ralphy is ready."
}

# Start the daemon at sign-in, with no tray when RALPHY_TRAY_LOGIN=0.
install_daemon() {
    daemon_help="$("$1" daemon install --help)"
    set -- "$1" daemon install
    case "${RALPHY_TRAY_LOGIN:-}$daemon_help" in
        0*--no-tray*) set -- "$@" --no-tray ;;
    esac
    if [ -n "${RALPHY_ALLOWED_HOST:-}" ]; then
        case "$daemon_help" in
            *--allowed-host*) set -- "$@" --allowed-host "$RALPHY_ALLOWED_HOST" ;;
            *) fail "this release cannot keep a public name: install a newer one" ;;
        esac
    fi
    "$@"
}

# 1 when `tray install` said what starts at login, so no next step repeats it.
login_settled=0

main() {
    [ -z "${RALPHY_ALLOWED_HOST:-}" ] || [ "${RALPHY_DAEMON:-}" = 1 ] ||
        fail "RALPHY_ALLOWED_HOST needs RALPHY_DAEMON=1"
    check_root
    target="$(detect_target)"
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    trap 'rm -rf "$tmp"; exit 1' INT TERM
    tag="$(pick_tag)"
    name="ralphy-$tag-$target"
    archive="$name.tar.gz"

    say "Downloading Ralphy $tag for $target..."
    fetch "$DOWNLOAD_URL/$tag/$archive" "$tmp/$archive" ||
        fail "could not download $archive"
    fetch "$DOWNLOAD_URL/$tag/$archive.sha256" "$tmp/$archive.sha256" ||
        fail "could not download $archive.sha256"
    want="$(cut -d ' ' -f 1 <"$tmp/$archive.sha256")"
    got="$(sha256_of "$tmp/$archive")"
    [ "$want" = "$got" ] || fail "the SHA-256 of $archive is wrong, so nothing was installed"

    tar -xzf "$tmp/$archive" -C "$tmp"
    unpacked="$tmp/$name/ralphy"
    ralphy="$(installed_binary "$unpacked")" ||
        fail "cannot run programs from $tmp (is it mounted noexec?): set TMPDIR to another folder"
    # A copy, not a link: the download folder is removed when this script ends.
    # `--force` lets a second run repair an install.
    "$unpacked" install --copy --force --dir "$(dirname "$ralphy")"

    if [ "${RALPHY_DAEMON:-}" = 1 ]; then
        prepare_service
        install_daemon "$ralphy"
    fi
    install_tray "$ralphy"

    say ""
    # `doctor` exits 1 when a tool is missing; that never stops the install.
    # Any other code means the installed binary did not run.
    status=0
    "$ralphy" doctor || status=$?
    [ "$status" -le 1 ] || fail "could not run $ralphy (exit $status)"
    next_steps "$(dirname "$ralphy")" "$status"
}

main "$@"
