# The tray starts the daemon and opens the ADE

Status: accepted
Kind: structural
Protects: operability

Amended 2026-12-20 (the user opens Ralphy, not a daemon) and 2026-12-28 (a
cancelled shutdown of Windows): see the amendments at the end.

## Context

A user who does not use a terminal has no way into Ralphy: the daemon starts
from `ralphy daemon` or from `ralphy daemon install`, and the ADE opens
from an address that the user must type. We want a desktop icon that starts
the daemon, shows in the system tray that it runs, and opens the ADE in
a window. It must work on Windows, Linux and macOS.

Facts that limit the design:

- The release binary is 36 MB on Windows and 33 MB on Linux (2026-12-09,
  `target/release`). The tray must add as little as possible.
- On macOS a tray icon must run on the main thread of its process (AppKit).
  The daemon's main thread runs its runtime and listener.
- The default backend of the `tray-icon` crate links GTK and libappindicator
  on Linux when the binary loads, so a binary that uses it does not start on a
  headless server. Its `ksni` backend (0.28) talks StatusNotifierItem over
  D-Bus in pure Rust and links no C library.
- The spike of 2026-12-09 (#1229, Windows 11 and Linux; no Mac was available)
  measured the facts below: the sizes in D11, the browser behavior in D7, the
  hidden icon in D17, and that `restart::stop` sends SIGKILL, which systemd
  answers with a restart (D14).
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

**D2.** The tray uses `tray-icon` on the three systems, with its `ksni`
backend on Linux. No dependency of `ralphy-tray` links a GUI library at load
time on Linux. That backend assumes a StatusNotifierWatcher exists, so the
tray asks D-Bus for `org.kde.StatusNotifierWatcher` itself (D9). On macOS the
tray serves AppKit's events on its main thread itself, with no `tao` or
`winit`.

**D3.** When no daemon answers, `ralphy tray` starts one as a detached
process, the same way `daemon restart` starts it. One tray runs per user,
held by a lock file in the global store. A second `ralphy tray` asks the
first one to open the window and exits.

**D4.** The tray learns the daemon state from the `daemon status` probe every
5 seconds. It never computes the state another way. It shows three states:
on (color icon; Open, Quit), starting (grey; Quit), off (grey; Start, Quit).

**D5.** The tray never restarts a daemon on its own. A daemon that stops is
shown as off, with a Start item.

**D6.** Quit stops the daemon, closes the ADE window the tray opened (the
browser process it started for the dedicated profile), and closes the tray. It stops the daemon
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
owner-only redirect page to the store and passes its path instead. The
browser also gets `--disable-sync --disable-extensions`: a new Edge profile
signs in to the Windows account, syncs, and installs that account's
extensions, which open their own tabs. The ADE page carries `translate="no"`
and `<meta name="google" content="notranslate">`, because both browsers offer
to translate it and no flag stops that. The first start of the tray opens the
window on its own. On Windows and Linux a left click on the icon is Open and a
right click shows the menu; on macOS a click shows the menu. Open brings to
the front the window of the browser process the tray started, the one whose
title starts with "Ralphy" (that process can own other windows); with no such
window, it opens one.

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

**D11.** The tray adds at most 2 MB to the release binary on Windows and
macOS, and at most 3.5 MB on Linux, where D-Bus is the cost: the spike
measured +0.24 MiB on Windows and +3.05 MiB on Linux, most of it `zbus`,
`zvariant` and `ksni`. macOS is measured on the first Mac build.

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
script stops the tray. A tray that starts again after an update opens no
window.

**D17.** On Windows the icon shows on the taskbar, not in the hidden-icons
menu where Windows 11 puts a new icon. The shell keeps one entry per icon
under `HKCU\Control Panel\NotifyIconSettings`, found by its
`ExecutablePath`. When that entry has no `IsPromoted` value, the tray writes
`IsPromoted = 1`, the value the shell writes when a user drags the icon to the
taskbar. A value that exists is the user's choice and the tray leaves it. The
entry is keyed by the installed path, so the choice survives an update.

## Consequences

- `daemon install` acts in two ways, chosen by the desktop session test
  (D12), and its login entries differ by system (D14). On Windows only one
  of the tray and the daemon starts at login.
- The dedicated browser profile uses about 30 to 60 MB on disk.
- Focusing the open window is measured on Windows only; on Linux and macOS
  Open twice opens a second window until each has its own code.
- `IsPromoted` (D17) is not documented by Microsoft. A Windows update can
  change it; then the icon falls back to the hidden-icons menu, which is
  where it starts today.
- macOS runs code no one has run yet: the AppKit event pump, the launchd
  stop and the size are checked on the first Mac.
- The Edge profile stays signed in to the Windows account (D7 turns off only
  sync and extensions).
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
- D17: not checked by code: manual, checked on a Windows 11 account with no
  entry for the installed path.
- D18, D22, D23, D24: not checked by code: manual, reviewed in the PR.
- D19, D20, D21: not checked by code: unit tests pin what each one does, and no
  check sees a new way to start Ralphy.

## Amendment 2026-12-20 — the user opens Ralphy, not a daemon

This changes D10 (`--login`), D12 (the recorded choice) and D15 (start at
login), and adds D18 to D24. The other rules stay.

On a Windows desktop, a daemon ran for three days with no icon
(2026-12-17 to 2026-12-20). Nothing had installed or started the tray, and
`scripts/update-ralphy.ps1` restarted only the daemon. The person read the
missing icon as a fault. The rules above give the icon only to a person who
used the installer, `ralphy tray` or `ralphy daemon install`, and no message
names the difference.

**D18.** In a desktop session, the user has one thing to open: **Ralphy**. It
is the menu entry, or `ralphy open` in a terminal. `ralphy daemon` is the
form for a server, SSH and WSL: it shows no icon and never starts the tray.
UI text, messages and the install guide say "open Ralphy" and "quit Ralphy";
they name the daemon and the tray only where the reader must tell them apart.
In the ADE, ADR-0065 decides: a sentence there can name the daemon that acts.

**D19.** `ralphy open` does what the menu entry does, and gives the terminal
back. It starts `ralphy tray` as a detached process, waits until the daemon
answers, prints the ADE address and exits with code 0. With a tray already
running, that tray opens the window (D3), and first starts the daemon when it
does not run: a person asked for it, so D5 still holds. When the daemon does not answer in
time, it exits with code 1 and names the log. It prints no setup link, because
the tray opens it (ADR-0102 D4). With no desktop session it fails as D9 says.
In an administrator terminal on Windows it starts nothing and says to open
Ralphy from the Start menu, because the daemon would run as administrator.

**D20.** The tray starts at login by default, on the three systems.
`ralphy tray install` writes the login entry too, and `--no-login` leaves it
out. The installers do the same; `RALPHY_TRAY_LOGIN=0` passes `--no-login`.
The user's choice is recorded in the global store, and an install with no
flag follows it: an update never turns on a start at login that the user
turned off. `ralphy daemon install --no-tray` records a choice too: with it,
`tray install` with no flag does not replace the daemon's login entry.

**D21.** The tray menu has a "Start at login" item with a check mark. It
writes or removes the tray's login entry and records the choice (D20). When
it is turned off on Windows, the daemon's Startup entry does not come back:
nothing starts at login. On Linux and macOS it changes only the tray's entry;
the service manager keeps the daemon's (D14).

**D22.** A tray started by the login entry opens no window. The login entry
passes the option that D16 uses after an update; the menu entry does not.

**D23.** `scripts/update-ralphy.ps1` ends with the tray running. After the new
daemon answers, when no tray runs, it runs `ralphy tray install` and starts
the tray with no window. It skips this with no desktop session, as
administrator, and when the user chose `--no-tray`. A tray that runs already
follows the update by itself (D16). A failure here is a warning: the update
itself succeeded. In a desktop session with no tray, `ralphy daemon` in a
terminal prints one line that names `ralphy open`, and `ralphy daemon status`
says whether the tray runs. That fact comes from the tray's lock (D3).

**D24.** `ralphy uninstall` ends the running tray before it stops the daemon.
It leaves a request file in the store, as a second tray does (D3), and waits
up to 10 seconds for the lock to be free. The tray closes its window and
exits; it asks nothing and leaves the daemon to `uninstall`. When the tray
does not exit in time, `uninstall` warns and goes on.

Consequences:

- A person who installs Ralphy gets a program that starts at login without a
  question. The install output says so and names how to turn it off.
- Windows can also turn a Startup entry off, in Task Manager. Ralphy does not
  read or write that setting, so the check mark of D21 can be on while
  Windows starts nothing.
- The update script runs in a process that WMI starts. A tray started from such
  a process shows its icon on the user's desktop (measured 2026-12-20, Windows
  11 build 26300).

Considered options:

- **`ralphy daemon` starts the tray in a desktop session.** The icon would
  then show each time the daemon runs. It makes the form for servers behave in
  two ways, and a command in a terminal would change the desktop. The one
  line of D23 tells the user instead.
- **The login start stays a choice at install time.** A person who does not
  use a terminal never sees that choice. The menu item of D21 is where they
  can find it.

## Amendment 2026-12-28 — a cancelled shutdown of Windows

Changes D5. The rules not named here stay. Issue #1589.

**Context.** When a program blocks a shutdown and the user cancels it, Windows
has already ended the daemon. The measurements are in ADR-0083, amendment
2026-12-28 (3).

**D5, changed. One exception.** On Windows, the tray starts the daemon again when
it is gone and its store has the mark of a shutdown (ADR-0083 D6). While the
shutdown is open, Windows refuses each start, so the tray tries again until one
works. A daemon that stops for any other reason is shown as off, as before.

**D5, added. The tray has a low shutdown level**, set with
`SetProcessShutdownParameters`. In the measurement, a process at the level 0x100
outlived the cancel, and six windows at the normal level did not.

**Compliance, added.**

- D5, 2026-12-28: not checked by code: the level needs a person who cancels a
  shutdown. The rule of the mark is behavior, pinned by the tests of the
  controller.

## Amendment 2027-01-01 — a Mac that another computer set up gets the tray

This changes D10 and D12 on macOS, and adds D25. The other rules stay.

**Context.** D12 takes an SSH session as the sign of a server. Since ADR-0067
the ADE adds another computer over SSH, so a Mac with a desktop got the daemon
and no tray. On one Mac, a development build of 2026-12-20 had also written a
login entry with no app behind it. No update repaired it, because an update
does not run `daemon install` when the daemon already starts at login. The
person had to run `ralphy tray install` on the Mac.

**D25. On macOS, an install adds the tray with or without a desktop session.**

- `daemon install` and `tray install` write the app bundle and the tray's login
  entry over SSH too. The icon shows at the next login: nothing starts it from
  the SSH session.
- At the end of an update that worked, the new binary runs `tray install` on a
  Mac whose daemon starts at login. This adds a missing login entry or a
  missing app. A failure is a warning in `update.log`: the update itself
  succeeded.
- The recorded choice decides (D20). An update adds nothing after "Start at
  login" was turned off, after `--no-tray`, or after `tray uninstall`. A
  `daemon install` over SSH does not turn the start at login on again.
- Linux and Windows keep the test of D9: over SSH they can be a server, and
  WSL has no tray.

**Consequences.** A Mac used as a server, with no person at its screen, has a
login entry that starts at its next login. `--no-tray` removes it.

**Compliance.** D25: not checked by code: unit tests pin the plan of the login
entries and the rule of the update. The icon after a login needs a person at a
Mac.
