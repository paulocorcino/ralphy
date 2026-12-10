# The tray starts the daemon and opens the ADE

Status: proposed
Kind: structural
Protects: operability

## Context

A user who does not use a terminal has no way into Ralphy: the daemon starts
from `ralphy daemon` or from `ralphy daemon install`, and the ADE opens
from an address that the user must type. We want a desktop icon that starts
the daemon, shows in the system tray that it runs, and opens the ADE in
a window. It must work on Windows, Linux and macOS.

Facts that limit the design:

- The release `ralphy.exe` is 50 MB (2026-11-27, `target/release`). The tray
  must add as little as possible.
- On macOS a tray icon must run on the main thread of its process (AppKit).
  The daemon's main thread runs its runtime and listener.
- The `tray-icon` crate links GTK and libappindicator on Linux when the binary
  loads, so a binary that uses it does not start on a headless server. The
  `ksni` crate talks StatusNotifierItem over D-Bus in pure Rust and links no C
  library.
- `daemon restart` and `scripts/update-ralphy.ps1` restart the daemon. A tray
  inside the daemon process would go away on each restart.
- The owner of "the daemon runs" is the probe of `ralphy daemon status`
  (`crates/ralphy-cli/src/daemon/describe.rs`). The owner of "stop the
  daemon" is `restart::stop` (`crates/ralphy-cli/src/daemon/restart.rs`), which
  proves the pid is the daemon before it kills it, and the console check in
  `crates/ralphy-cli/src/daemon/confirm.rs`.
- The browser window track (2026-10-20) already chose the installed
  Chrome/Edge over a bundled engine.

## Decision

**D1.** The tray is the `ralphy tray` subcommand of the one `ralphy` binary.
It runs in its own process, never inside the daemon. Its code lives in a new
crate, `ralphy-tray`; `ralphy-cli` only wires the subcommand.

**D2.** The tray uses `tray-icon` on Windows and macOS and `ksni` on Linux.
No dependency of `ralphy-tray` links a GUI library at load time on Linux.

**D3.** When no daemon answers, `ralphy tray` starts one as a detached
process, the same way `daemon restart` starts it. One tray runs per user,
held by a lock file in the global store. A second `ralphy tray` asks the
first one to open the window and exits.

**D4.** The tray learns the daemon state from the `daemon status` probe every
5 seconds. It never computes the state another way. It shows three states:
on (color icon; Open, Quit), starting (grey; Quit), off (grey; Start, Quit).

**D5.** The tray never restarts a daemon on its own. A daemon that stops is
shown as off, with a Start item.

**D6.** Quit stops the daemon and closes the tray. It stops the daemon
through `ralphy daemon stop`, a new subcommand over `restart::stop`. When
consoles are open, Quit asks first in a native dialog (Windows `MessageBoxW`,
macOS `NSAlert`, Linux `zenity` or `kdialog`). On Linux with no dialog
program, Quit is disabled while consoles are open. With no open console, Quit
does not ask.

**D7.** Open launches Edge, then Chrome, then Chromium, with `--app=<url>`
and `--user-data-dir=<global store>/app-window`. When none is found, it opens
the default browser. The URL comes from the `daemon status` owner. The tray
ships no web engine. A URL that holds a secret, such as the setup link
(ADR-0102 D4), never goes on the browser's command line, which other
accounts can read (`/proc/<pid>/cmdline` on Linux): the tray writes an
owner-only redirect page to the store and passes its path instead. The first start of the tray opens the window on its own. On Windows and
Linux a left click on the icon is Open and a right click shows the menu; on
macOS a click shows the menu.

**D8.** The tray shows no count, badge or notification. Every fact about runs
and consoles stays in the ADE.

**D9.** `ralphy tray` refuses to start, with exit code 1 and a message that
names `ralphy daemon`, when there is no desktop session (no `DISPLAY` or
`WAYLAND_DISPLAY` on Linux, an SSH session) and inside WSL. On Linux with a
desktop session but no StatusNotifierWatcher on D-Bus, it starts the daemon
and opens the window with no icon, logs that `ralphy daemon stop` closes
it, and sends one desktop notification (`org.freedesktop.Notifications`, over
the same D-Bus connection) that says Ralphy runs and that this desktop needs
the AppIndicator extension to show the icon. This notice is about the icon,
not about runs, so D8 still holds.

**D10.** `ralphy tray install` creates a desktop and menu entry that runs
`ralphy tray`: a `.lnk` on Windows, a `.desktop` file on Linux, and a small
`Ralphy.app` bundle with `LSUIElement` in `~/Applications` on macOS. With
`--login`, the tray starts at login, with the daemon entry as D14 says.
`ralphy tray uninstall` removes what install created. On Windows each entry
opens `ralphyw.exe --log <file> tray`, the launcher the daemon's Startup
entry already uses, so no console window shows.

**D11.** The tray adds at most 2 MB to the release binary. A spike that has
only the icon, Open and Quit on the three systems measures it with
`cargo bloat` before any production code. The spike also measures
whether Open can bring the window that is already open to the front (the
browser process of the dedicated profile); if that is cheap, Open focuses
it instead of opening a second window. Over 2 MB, the libraries are
chosen again before this ADR is accepted.

**D12.** In a desktop session, `ralphy daemon install` also installs the
tray at login: the user does nothing to get the icon. The desktop session is
the test of D9. `--no-tray` skips the tray. With no desktop session (a
server, WSL, SSH), `daemon install` stays as it is.

**D13.** The tray shows and stops only the daemon of its own account on its
own system. A peer, such as the daemon in WSL, belongs to its own service
manager (a nudge does not own the daemon it wakes, ADR-0052): Quit leaves it
running, and its state stays in the ADE.

**D14.** The service manager stays the owner of the daemon where one exists.
On Linux (systemd user unit, `Restart=on-failure`) and macOS (launchd agent,
`KeepAlive`), `daemon install` keeps the daemon's entry and adds the tray's
entry next to it. On Windows, where the Startup folder entry restarts
nothing, the tray's entry replaces the daemon's, and a daemon entry that
already exists moves to the tray on the next `daemon install`. The tray
starts a detached daemon (D3) only when no service manager owns one. Quit
(D6) stops a managed daemon through its manager (`systemctl --user stop`,
`launchctl bootout`), never by killing its pid, which the manager would
start again, and Start starts it through its manager too.

**D15.** In a desktop session, `install.ps1` and `install.sh` always run
`ralphy tray install`, so the menu entry exists after the install, and then
start the tray once: it starts the daemon and opens the setup link
(ADR-0102 D4). Start at login stays a choice: `-Daemon` (or
`RALPHY_DAEMON=1`) adds it through `daemon install` (D12).

**D16.** The tray follows an update by itself. An update parks the running
binary as `ralphy.old` (or `ralphy.exe.old`) and puts the new one at the
installed path. When the file at the installed path is no longer the file
the tray runs, the tray starts itself again from the installed path and
exits. The tray starts a daemon (D3, Start) from the installed path, never
from its own executable, so it never starts a parked binary. No update
script stops the tray.

## Consequences

- `daemon install` acts in two ways, chosen by the desktop session test
  (D12), and its login entries differ by system (D14). On Windows only one
  of the tray and the daemon starts at login.
- The dedicated browser profile uses about 30 to 60 MB on disk.
- Until the spike shows that focusing is cheap (D11), Open twice opens a
  second window.
- macOS needs an app bundle, the one artifact of this decision that is not
  the binary.

## Considered options

- **A native webview (`wry`).** It adds a few MB, and on Linux it links
  `libwebkit2gtk` at load time, so the binary would not start on a headless
  server or in WSL.
- **A separate `ralphy-tray` binary.** It keeps the main binary unchanged, but
  it adds a second artifact to the release, the installer and autostart on
  three systems. D2 already keeps the one binary safe on headless Linux.
- **The tray inside the daemon process.** It breaks the macOS main-thread
  rule and goes away on each restart.
- **Quit closes only the tray.** A user who started Ralphy from the icon
  could not tell whether it still runs.

## Compliance

- D1: not checked by code: manual, reviewed in the PR (a check that
  `ralphy-daemon` does not depend on `ralphy-tray` can follow with the crate).
- D2: not checked by code: needs a Linux build with no GTK installed; the
  release workflow's Linux job is where it shows.
- D4: not checked by code: manual, reviewed in the PR.
- D5: not checked by code: manual, reviewed in the PR.
- D6: not checked by code: manual, reviewed in the PR.
- D8: not checked by code: manual, reviewed in the PR.
- D11: not checked by code: measured by the spike; a size ratchet can follow.
- D12, D14: not checked by code: the login entries per system are reviewed
  in the PR; tests of `daemon install` can pin them with the crate.
- D13: not checked by code: manual, reviewed in the PR.
- D15: not checked by code: the `windows-install`, `linux-install` and
  `macos-install` jobs can check the menu entry when the tray exists.
- D16: not checked by code: manual, checked after an update on Windows.
