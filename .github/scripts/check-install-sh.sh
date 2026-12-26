#!/usr/bin/env bash
# Runs assets/install/install.sh against a fake release packed from
# target/debug/ralphy and served on loopback (ADR-0056 §12). Run by release.yml
# on Linux and macOS. The workflow sets RALPHY_RELEASES_URL,
# RALPHY_DOWNLOAD_URL (port 8765) and RALPHY_INSTALL_DIR. The server runs in
# the same step as the script: a background process does not reliably outlive
# its step. Each refusal is checked by its message, so an unrelated failure
# does not pass for it.
set -eux
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=linux-x64 ;;
  Darwin-arm64) target=macos-arm64 ;;
  Darwin-x86_64) target=macos-x64 ;;
  *) echo "no release target for $(uname -s)-$(uname -m)"; exit 1 ;;
esac
python3 .github/scripts/install-fixture.py target/debug/ralphy "$target" "$RUNNER_TEMP/release"
python3 -m http.server 8765 --bind 127.0.0.1 --directory "$RUNNER_TEMP/release" >/dev/null 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null' EXIT
for _ in $(seq 1 50); do
  curl -fsS -o /dev/null "$RALPHY_RELEASES_URL" && break
  sleep 0.2
done
sh assets/install/install.sh >"$RUNNER_TEMP/install.out"
cat "$RUNNER_TEMP/install.out"
"$RALPHY_INSTALL_DIR/ralphy" --version
grep -q "Next steps:" "$RUNNER_TEMP/install.out"
if [ "$(uname -s)" = Linux ]; then
  # The workflow sets DISPLAY, so `tray install` sees a desktop session and
  # writes the menu entry; RALPHY_TRAY_START=0 keeps the tray from starting.
  test -f "${XDG_DATA_HOME:-$HOME/.local/share}/applications/ralphy.desktop"
  grep -q "added Ralphy to the menu" "$RUNNER_TEMP/install.out"
  # Ralphy starts at login, so no next step asks for it.
  autostart="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/ralphy-tray.desktop"
  test -f "$autostart"
  if grep -q "ralphy daemon install" "$RUNNER_TEMP/install.out"; then
    echo "install.sh asked for a start at login that it had set up"
    exit 1
  fi
  # RALPHY_TRAY_LOGIN=0 turns it off, and the next install keeps it off.
  RALPHY_TRAY_LOGIN=0 sh assets/install/install.sh
  test ! -e "$autostart"
  sh assets/install/install.sh
  test ! -e "$autostart"
  if grep -q "Started Ralphy" "$RUNNER_TEMP/install.out"; then
    echo "install.sh started the tray with RALPHY_TRAY_START=0"
    exit 1
  fi
fi
sh assets/install/install.sh   # a second run repairs the install
# The default folder, decided by the binary: a scratch home has no
# ~/.cargo/bin, so it is ~/.local/bin. Each ( ) group sets its own HOME
# on purpose, so the next one starts from the real one.
# shellcheck disable=SC2030,SC2031
( export HOME="$RUNNER_TEMP/home"; mkdir -p "$HOME"; unset RALPHY_INSTALL_DIR
  sh assets/install/install.sh
  "$HOME/.local/bin/ralphy" --version )
if [ "$(uname -s)" = Darwin ]; then
  # The daemon at sign-in: a launchd agent in a scratch home.
  # shellcheck disable=SC2030,SC2031
  ( export HOME="$RUNNER_TEMP/daemon-home"; mkdir -p "$HOME"
    RALPHY_DAEMON=1 sh assets/install/install.sh
    test -f "$HOME/Library/LaunchAgents/dev.ralphy.daemon.plist"
    "$RALPHY_INSTALL_DIR/ralphy" daemon uninstall )
fi
if [ "$(uname -s)" = Linux ]; then
  # The sudo of ubuntu-26.04 ignores `-E`, so the fake release is passed by name.
  as_root=(sudo env "RALPHY_RELEASES_URL=$RALPHY_RELEASES_URL"
    "RALPHY_DOWNLOAD_URL=$RALPHY_DOWNLOAD_URL" RALPHY_TRAY_START=0)
  # As root with no terminal, it stops unless root is allowed.
  if "${as_root[@]}" setsid -w sh assets/install/install.sh </dev/null 2>"$RUNNER_TEMP/root.err"; then
    echo "install.sh ran as root with no terminal and no RALPHY_ALLOW_ROOT"
    exit 1
  fi
  grep -q "no terminal to ask in" "$RUNNER_TEMP/root.err"
  "${as_root[@]}" RALPHY_ALLOW_ROOT=1 RALPHY_INSTALL_DIR="$RUNNER_TEMP/rootbin" \
    setsid -w sh assets/install/install.sh </dev/null
  # The binary of this commit, not one from a real release.
  cmp target/debug/ralphy "$RUNNER_TEMP/rootbin/ralphy"
  # A server set up by cloud-init: a new account with no login session and no
  # lingering. The script starts its systemd manager before the daemon.
  sudo useradd --create-home --shell /bin/bash ralphy-server
  sudo install -m 755 assets/install/install.sh /usr/local/bin/ralphy-install.sh
  sudo runuser -l ralphy-server -c "RALPHY_RELEASES_URL=$RALPHY_RELEASES_URL \
    RALPHY_DOWNLOAD_URL=$RALPHY_DOWNLOAD_URL RALPHY_DAEMON=1 \
    RALPHY_ALLOWED_HOST=ralphy.example.com sh /usr/local/bin/ralphy-install.sh" </dev/null
  test -e /var/lib/systemd/linger/ralphy-server
  sudo runuser -l ralphy-server -c "XDG_RUNTIME_DIR=/run/user/\$(id -u) \
    systemctl --user is-active ralphy-daemon.service"
  # The public name needs a login, so the domain gets no data without the code.
  sudo runuser -l ralphy-server -c ".local/bin/ralphy daemon status" |
    grep -q "https://ralphy.example.com/#setup="
  port="$(sudo sed -n 's/^port = //p' ~ralphy-server/.ralphy/daemon.toml)"
  test "$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: ralphy.example.com' \
    "http://127.0.0.1:$port/api/repos")" = 401
fi
# A release older than the tray: install.sh comes from main, so it skips the
# tray and shows no error of the binary.
cat >"$RUNNER_TEMP/old-ralphy" <<'EOF'
#!/bin/sh
case "$1 ${2:-}" in
  "install --print-path") printf '%s\n' "$RALPHY_INSTALL_DIR/ralphy" ;;
  "install "*) mkdir -p "$RALPHY_INSTALL_DIR"; cp "$0" "$RALPHY_INSTALL_DIR/ralphy" ;;
  "doctor ") ;;
  *) echo "error: unrecognized subcommand '$1'" >&2; exit 2 ;;
esac
EOF
python3 .github/scripts/install-fixture.py "$RUNNER_TEMP/old-ralphy" "$target" "$RUNNER_TEMP/release/old"
RALPHY_RELEASES_URL="${RALPHY_RELEASES_URL%/releases}/old/releases" \
  RALPHY_DOWNLOAD_URL="${RALPHY_DOWNLOAD_URL%/download}/old/download" \
  RALPHY_INSTALL_DIR="$RUNNER_TEMP/oldbin" \
  sh assets/install/install.sh >"$RUNNER_TEMP/old.out" 2>&1
grep -q "Next steps:" "$RUNNER_TEMP/old.out"
if grep -qi "tray" "$RUNNER_TEMP/old.out"; then
  cat "$RUNNER_TEMP/old.out"
  echo "install.sh asked a release with no tray for its tray"
  exit 1
fi
# A wrong checksum installs nothing.
sum="$RUNNER_TEMP/release/download/v0.0.0-fixture/ralphy-v0.0.0-fixture-$target.tar.gz.sha256"
echo "0000  x" > "$sum"
if RALPHY_INSTALL_DIR="$RUNNER_TEMP/badbin" sh assets/install/install.sh 2>"$RUNNER_TEMP/sum.err"; then
  echo "install.sh accepted a wrong checksum"
  exit 1
fi
grep -q "SHA-256 of" "$RUNNER_TEMP/sum.err"
test ! -e "$RUNNER_TEMP/badbin/ralphy"
