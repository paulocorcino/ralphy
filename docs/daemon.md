# The ralphy daemon

Ralphy's resident daemon (docs/adr/0032): a foreground HTTP+WebSocket
listener serving the embedded ADE UI, `ralphy daemon` run in the
foreground until Ctrl+C.

## Setup and status

The first time the daemon starts, it gives itself a name and waits for its
first-run setup. `ralphy daemon install` prints the setup link and opens it in
your browser, through a page in the daemon store that only you can read, so the
setup code never appears on a command line. The page asks for a name and an
avatar. `ralphy daemon status` shows the setup state, and its link while the
setup is pending.

With no browser (a server, or a shell over ssh), run the setup in the console:

```sh
ralphy daemon setup    # pick a name, an avatar, mint an access token; ends the setup
ralphy daemon status   # identity, access token state, listener, autostart
```

`ralphy daemon setup --name <name> --avatar <number>` only renames the daemon:
it does not end a pending setup.

On its default loopback bind the daemon trusts every process that can reach
`127.0.0.1:7257` — and an ADE console is the operator's shell. That is the
single-user default; **enable "Require login" (account menu → Security, after
enrolling 2FA) on any machine that is not single-user**, including a Windows
host whose WSL side reaches loopback under mirrored networking. The listener
speaks plain HTTP: anything beyond loopback belongs behind a front that
encrypts — a dev tunnel, ngrok, or the tailnet (docs/adr/0032 §4).

## The port and the address

The daemon listens on `127.0.0.1` and on the port that `ralphy daemon install`
stored: 7257, or another free one. Both are the `bind` and `port` keys of
`daemon.toml` in the daemon store (`~/.ralphy`). On a computer that several
people use, `install` stores the address `0.0.0.0` and requires a login. The
ADE Settings do not have these keys. To change them, edit the file on that
computer and restart the daemon:

```toml
bind = "127.0.0.1"
port = 7300
```

```sh
ralphy daemon restart
```

A flag wins over the file for one start: `ralphy daemon --bind 127.0.0.1 --port 7300`.
A restart keeps the flags of the daemon that runs, so stop that daemon and start
it without them to use the file again. An address other than loopback opens the
daemon to the network, and needs an access token.

## Restart

```sh
ralphy daemon restart   # end the running daemon, start this binary in its place
ralphy daemon stop      # end the running daemon (through systemd or launchd when they run it)
```

The daemon records its pid **and its invocation** in `<store>/daemon.pid` at
startup, so a restart brings back *the same* daemon: one started with
`--port 8080` comes back on 8080, not on the default. `ralphy update` calls this
for you after it replaces the binary — without it the resident daemon would keep
serving the image it was replaced from.

The restarted daemon appends its log to `<store>/daemon.log`, the same file the
logon task writes to, so a restart never leaves it logging nowhere. A restart
ends every console: a session is process state. Session ids are never reused
across restarts, so a browser that still holds an old console's id is refused
(`404`) rather than attached to a different session.

## The tray

On a computer with a desktop you open Ralphy, not the daemon: from the menu, or
with `ralphy open`. The icon that shows then is the tray.

`ralphy tray` puts an icon in the notification area (Windows), the menu bar
(macOS) or the system tray (Linux) for this account's daemon. It starts the
daemon when it is not running, and it opens the ADE in its own browser window.
From a terminal, `ralphy open` does the same as the menu entry and gives the
terminal back: it shows the icon, starts the daemon when it is not running, and
opens the ADE. `ralphy daemon` alone shows no icon, and `ralphy daemon status`
says whether the tray runs, or is turned off by `--no-tray`. The icon has three states:

- **On** (colour): the daemon answers. Open and Quit are enabled; Start is not.
- **Starting** (colour with a hollow centre): the tray asked for a start and
  waits for an answer. Only Quit is enabled.
- **Off** (grey): the daemon does not answer. Start and Quit are enabled; Open
  is not.

The menu:

- **Open** opens the ADE, or brings its window to the front. On Windows and
  Linux a left click on the icon does the same. On macOS a click on the icon
  shows the menu.
- **Start** starts the daemon with the arguments it was last started with.
  When systemd or launchd runs the daemon, Start uses the arguments of their
  entry.
- **Start at login** has a check mark when the tray starts at login, with no
  window. Choose it to turn this on or off; a later install keeps your choice.
  On Windows, off means that nothing of Ralphy starts at login.
- **Quit** stops the daemon, closes the ADE window and removes the icon. While
  a console is open, Quit asks first, because stopping the daemon closes the
  consoles. On Linux with neither `zenity` nor `kdialog`, Quit is off while a
  console is open: close the consoles, or run `ralphy daemon stop`.

On Linux the icon uses the AppIndicator protocol over D-Bus, and the tray links
no GUI library. GNOME shows no tray icons without the AppIndicator extension:
when no tray host runs, the tray shows one notice that says so and how to stop
Ralphy (`ralphy daemon stop`), and the daemon keeps running.

When `ralphy daemon install` set up autostart, the tray starts the daemon
through systemd (Linux) or launchd (macOS).

The menu and login entries:

- `ralphy tray install` adds Ralphy to the Start menu (Windows) or the
  applications menu (Linux and macOS), and starts the tray when you log in. At
  login the tray opens no window. `--no-login` turns the start at login off, and
  `--login` turns it on again. The choice is kept in `~/.ralphy/tray-login`, and
  an install with no option follows it. On Windows and Linux, with no desktop
  session, it writes nothing and exits with code 2.
- `ralphy daemon install` in a desktop session also starts the tray at login. On
  macOS it does this over SSH too, so a Mac that you add in **Hosts** has the
  icon after its next login. An update adds a missing tray to a Mac, unless you
  turned it off or removed it.
  On Windows the tray's Startup entry replaces the daemon's, because the tray
  starts the daemon. `--no-tray` starts only the daemon at login, and removes a
  tray login entry an earlier install left. A later `daemon install` keeps that
  choice; `ralphy tray install --login` ends it. `daemon install` adds no menu
  entry, except on macOS, where the login entry opens the app bundle.
- `ralphy tray uninstall` removes the menu entry and the tray's login entry. On
  Windows the daemon's own Startup entry comes back when the tray's was there.
  `ralphy uninstall` removes them too, and closes the icon that runs.

A second `ralphy tray` for the same account does not start a second icon, and
it exits. On Windows it first brings the window of the first tray forward. On
Linux and macOS it opens a second ADE window. When the daemon does not run, the
first tray starts it, then opens the window.

The tray does not run in these places, and `ralphy tray` exits with an error
there:

- An SSH session, WSL, or a session without a display.

The tray shows no count of runs and acts only on the daemon of its own
account. It reads whether the daemon runs the same way `ralphy daemon status`
does, every 5 seconds, and every 500 ms while it starts the daemon.

## Agent state

A console whose vendor has hooks tells the ADE what its agent is doing
(ADR-0059): a dot before the console's title, on the project row, on the
picker's worktree rows and on the Go-to list — green while it works, yellow
when it is waiting for you (with what it asks in the tooltip), grey once the
turn ended, hollow when a green went quiet for longer than 45 minutes. The
daemon launches the console with a settings file registering the vendor's
hooks under `<store>/sessions/<id>.settings.json` (your own settings and
hooks keep their say — the file is merged over them) and tails
`<store>/sessions/<id>.agent-status.jsonl`, which each hook appends to
through `ralphy hook status`; both files go with the session, and nothing is
read off the terminal. The yellow clears as soon as the tool you answered
returns. An interrupt (Esc, Ctrl-C) fires no hook, so a green dot after one
stays green until it ages hollow or you send the next prompt. Consoles of a
vendor without hooks show no dot.

A **Grok Build** console loads the hooks from
`<store>/grok-console-plugin`, one folder for every console, which stays when a
console ends. Two cases have no state, and the console says why:

- **You did not trust the folder.** Grok Build runs no hook there. It asks for
  the trust only when you have hooks of your own, for example in
  `~/.claude/settings.json`. In the other case, run `grok --trust` in the folder
  one time. Know what it does: the hooks and the MCP servers of that repository
  can run too. So Ralphy never does it for you.
- **The conversation began outside Ralphy** and you opened it with `/resume`. It
  keeps the hooks it began with. A new conversation (`/new`) shows its state.

## Release watch

The daemon asks GitHub what has been published, every six hours and once at
startup, and answers `GET /api/release` with where this build stands: `behind`
(with the whole gap, newest first), `level`, `ahead` (a development build, never
offered an update), or `unknown`.

It is one unauthenticated GET. Its entire outbound content is the page size and a
static `User-Agent: ralphy` that GitHub refuses the request without — **no body,
no credential, and nothing that distinguishes one installation from another**.
The result is TTL-cached to
`<store>/releases.json`, and a failed fetch is silent: the ADE shows what
was last known. Turn it off by creating the marker file, and on by removing it:

```text
touch ~/.ralphy/daemon-release-watch-off
```

How loudly the ADE says it comes from the *kinds* the releases carry
(`### New`, `### Fixed`, `### Breaking`, `### Security` in the release body), not
from the version delta — while the project ships candidates there is no
minor-versus-patch signal to read. See
[ADR-0056](adr/0056-release-communication-and-the-update-watch.md).

## Worktrees

A worktree is a console's workspace
([ADR-0063](adr/0063-a-worktree-is-a-console-workspace.md)): a second working
tree of a project on its own branch that the ADE creates, opens consoles
in and removes, so two agents on one project never share a tree while a
scheduled `ralphy run` keeps the primary tree.

**The console is the subject.** An agent console is born in the primary
tree — `New console` never asks which — and its own title bar is where it
moves: the segment after the agent's name (`<agent> · primary ▾`) is a switcher
on every agentic console, listing `primary` and each worktree (its branch, a
dot when dirty, the agent's state dot) and ending with `new worktree…`. Pick
another tree and the console restarts there, after asking, since its
scrollback goes with the session; pick `new worktree…` and a small prompt
takes a name and the branch to cut from (the primary's, by default), creates
the worktree, and restarts the console inside it — one dialog. A console
keeps the worktree it was born into or moved to: its title reads
`<agent> · <name>`, and a restart — its own button, or the desk relaunching
it after the daemon came back — lands it in the same worktree. If that
worktree is gone by then, the box says so and offers to relaunch in the
primary; it never lands there unasked.

**Which tree the panels show** is a chip on the Files bar, `⌂ primary ▾`,
present once the project has a worktree: the same menu, and picking a row
is what the Files tree, the viewer, Find, Changes, the diff and the branch
chip follow. Each worktree row there carries the remove action. That
selection is desk state (a reload and a second browser agree) and never
decides where a console opens; picking `primary` restores today exactly.
The branch chip beside it is only ever about branches.

A worktree lives at the fixed location `<repo>/.ralphy/worktrees/<name>`,
inside the registered path and gitignored, never a second project. `<name>` is
directory and branch at once, cut from the branch you are on
(`--base <ref>` picks another). Worktrees made by hand elsewhere are not
listed and are never removed.

**gitignored files come along only when you say so.** A fresh worktree has
no `.env` and no `node_modules/`; two lists in `.ralphy/settings.json` name
what a new worktree gets from the primary tree, both relative to the
repository root and both warn-only — an entry that is missing, not
gitignored or of the wrong kind is reported under the list and
skipped, and the worktree is created regardless:

```json
{ "worktree": { "copy": [".env", ".vscode/"], "share": ["node_modules", "target"] } }
```

`worktree.copy` lists gitignored paths to **copy** (a file, or a directory
recursively) — copied, never linked, so the agent's edits cannot leak back
into the primary. `worktree.share` lists gitignored **directories** to
**link** — a junction on Windows (no privilege needed), a symlink elsewhere —
which is the mode for `node_modules`: a copy would be slow, duplicate disk
and, nested under `.ralphy/worktrees/<name>`, cross `MAX_PATH` without
`core.longpaths`. A share that cannot be linked is skipped, never copied.
On Linux and macOS the link is also written to the repository's
`info/exclude` when the worktree would not otherwise ignore it (git ignores
`node_modules/` for a directory, not for a symlink), so the new tree stays
clean. Settings → Worktrees changes both lists, and so does
`ralphy config set worktree.copy ".env,.vscode/"`. A name that has a comma is
edited in the file.

A share is a link to the primary's directory, and what is done **through**
it is done to the primary: `ralphy worktree remove` unlinks every share
before git touches the tree (git itself would follow a junction into the
primary's `node_modules` and delete it — measured), but a `rm -rf
node_modules` typed inside the worktree deletes the primary's. Treat a shared
directory as the primary's, because it is.

```sh
ralphy worktree list [--format json] [--repo <path>]
ralphy worktree add <name> [--base <ref>] [--repo <path>]
ralphy worktree remove <name> [--repo <path>]
```

`list` shows the primary and the worktrees the ADE made, then each other
worktree of the repo with its path, its branch, and if an agent made it.

Removal is gated; each gate answers in these words (the picker shows the same
line):

- `worktree '<name>' has a live console: close it first` — a console is open
  in it; the daemon's own gate, before anything runs.
- `refusing to worktree remove: a run holds this repo's lock (pid …, since
  …) — wait for it to finish or stop it` — a run holds the primary tree's
  `run.lock`; `add` is refused the same way.
- `worktree '<name>' is locked: unlock it first` — you locked it with
  `worktree lock`.
- `worktree '<name>' has uncommitted changes: commit or discard them first`
- `removed worktree '<name>'; branch '<name>' kept: it has commits not on <base>`
  — the directory is gone; the branch is deleted only when git agrees
  it is fully merged (`branch -d`, never `-D`) — otherwise it stays and the
  message says why.

### Windows: long paths

A worktree adds `.ralphy/worktrees/<name>/` to every path inside it, so a deep
`node_modules/` that fit in the primary tree can cross `MAX_PATH` (260
characters) there; git fails with `Filename too long` and it is not a Ralphy
bug.

```sh
git config --global core.longpaths true
```

## Autostart

`ralphy daemon install` registers the daemon to start at logon, using the
native OS mechanism for the running platform — ralphy never becomes the
scheduler, it only writes and removes one registration:

- **Windows**: a shortcut `Ralphy daemon.lnk` in the user's Startup folder
  (`shell:startup`). It opens `ralphyw.exe`, a small launcher installed beside
  `ralphy.exe`, which starts `ralphy daemon` with no window and appends its
  output to `<home>/.ralphy/daemon.log`. No elevation, no registry tool and no
  PowerShell. The entry shows in Task Manager → Startup apps, where it can be
  turned off; `ralphy daemon status` says so. `install` also removes the
  registry value `ralphy-daemon` under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` that earlier
  versions wrote. This lowers the chance that security software flags the
  autostart; it does not remove it.
- **Linux / WSL**: a systemd **user** unit at
  `~/.config/systemd/user/ralphy-daemon.service`, `WantedBy=default.target`
  (starts at user login), enabled via `systemctl --user enable`.
- **macOS**: a per-user launchd **agent** at
  `~/Library/LaunchAgents/dev.ralphy.daemon.plist`, loaded with
  `launchctl bootstrap gui/$UID` (starts at login, relaunched after a crash but
  not after a clean exit), stdout and stderr appended to
  `~/.ralphy/daemon.log`. The plist pins the `PATH` of the shell that ran
  `install`, because a launch agent's own `PATH` is the login session's, not
  yours — without the pin the daemon's children (`gh`, `git`, the agent CLIs
  under `~/.local/bin` or Homebrew) resolve wrong. A per-user agent, not a
  `/Library/LaunchDaemons` daemon: no elevation, and the daemon is a per-user
  loopback resident.

The first registration also starts the daemon now, when none answers yet:
systemd starts the unit, launchd starts the agent, and on Windows the daemon
starts detached, outside the job of the shell that ran `install`. A
registration that already existed is only written again, and nothing is
started. From an elevated Windows window the daemon is registered but not
started, so it does not run as administrator; it starts at the next sign-in.

All three registrations run `ralphy daemon` with no arguments. The daemon then
uses the port, the address and the public names stored in `daemon.toml`.
`ralphy daemon install --allowed-host <name>` stores a public name, for a proxy
on this computer that serves the ADE over https; the daemon then always requires
a login ([how](server.md#by-a-domain)). For another flag, edit
the shortcut, unit or plist by hand.

```sh
ralphy daemon install     # register autostart
ralphy daemon status      # …prints an `autostart: registered` / `not registered` line
ralphy daemon uninstall   # remove autostart (idempotent — a second call is a no-op)
```

### The daemon log

On Windows and macOS, and after `ralphy daemon restart`, the daemon's output goes to
`~/.ralphy/daemon.log`. On Linux the systemd unit sends it to the journal instead
(`journalctl --user -u ralphy-daemon`), which rotates it for you.

Ralphy does not rotate `daemon.log`. With normal use it grows by about 0.5 MB a month.
Debug logging (`RUST_LOG=debug`) makes it grow much faster, so turn that off when you are
done. You can delete the file at any time while the daemon is stopped; the next start
creates a new one. `~/.ralphy/update.log` works the same way and only gets lines during
`ralphy update`.

### WSL: who keeps the distro awake

WSL is just Linux to ralphy (ADR-0032 §3): the WSL daemon is a plain Linux
build with its own `~/.ralphy`, installed the same way as any other Linux
host, from *inside* the distro. The one Windows-side seam is that WSL keeps a
distro running only while some Windows-side `wsl.exe` holds a session in it —
a systemd user unit does not count, lingering or not — and idles it out
otherwise (`vmIdleTimeout` in `.wslconfig`, 30 s on some hosts). Nothing
inside the distro can prevent that.

The **Windows daemon** is what holds the handle (ADR-0052 §4, amendment of
2026-09-21): for every announced peer that advertises a distro it keeps one
idle `wsl.exe -d <distro> -e sleep infinity` open — opened at daemon start and
by every nudge, one per distro, never waited on. The distro boots on that
handle alone and its `ralphy-daemon.service` comes up under systemd. No
scheduled task is needed, and the older `wsl -d <distro> true` logon task
never held anything: it woke the distro and exited, and the distro followed
30 s later.

The handle outlives the daemon that opened it, so `ralphy daemon restart`
keeps the peer — and its consoles — up. Killing the daemon's whole process
tree (`taskkill /T`) takes the handle with it; the next daemon start reopens
it.

## Local fleet: adding a WSL peer

Two daemons — one on Windows, one inside a WSL distro — can show each other's
repos in one sidebar (ADR-0052). Each daemon still binds loopback only, and
each announces its **own** access token: there is no shared secret, so stopping
one peer or rotating its token leaves the others working.

Set this up once, from *inside* the distro:

1. **Let the user session survive logout.** A systemd *user* unit dies with the
   last login shell unless lingering is on. No nudge can substitute for this —
   without it the daemon stops the moment you close the WSL terminal:

   ```text
   loginctl enable-linger $USER
   ```

2. **Baptize the daemon.** A daemon announces its identity, so it must have one
   first:

   ```sh
   ralphy daemon setup
   ```

   Skip this and the daemon still starts and still serves — it just announces
   nothing, saying so in the journal (`--peer-store was given but this daemon is
   un-baptized`). There is no way to federate an un-named daemon: the
   `daemon_id` it mints is half of every federated repo ref.

3. **Install the unit, give it a peer store, and give it its own port.** Install
   as usual, then edit `~/.config/systemd/user/ralphy-daemon.service` and append
   both flags to its `ExecStart` — the store pointing at the *Windows* profile's
   global store:

   ```sh
   ralphy daemon install
   # then, in ~/.config/systemd/user/ralphy-daemon.service:
   #   ExecStart=/home/<user>/.cargo/bin/ralphy daemon --port 7357 --peer-store /mnt/c/Users/<user>/.ralphy
   systemctl --user daemon-reload
   ```

   `ralphy daemon install` does not pass either flag through — they are
   deliberate, per-host declarations, so it is an edit you make once.

   **`--port` is not optional here.** Both daemons default to the same port, and
   `localhostForwarding` — the relay that makes this whole setup work — publishes
   the distro's listener on *that same port* on the Windows loopback. Leave them
   equal and whichever starts second loses: if that is the Windows daemon it
   fails to bind and says so, and if it is the relay the loss is silent and the
   Windows daemon ends up dialling itself. It will refuse and tell you, but no
   repos federate until one side moves. Any free port will do.

   Run `install` **from your own shell inside the distro**, not from a script
   with a stripped environment: it captures `WSL_DISTRO_NAME` into the unit
   (`Environment="WSL_DISTRO_NAME=<distro>"`). `systemd --user` does not inherit
   WSL's login-session variables and nothing inside a distro can name itself, so
   this pin is how the daemon knows which distro it is — and therefore how a
   sleeping peer can be woken at all (step 5).

   For the same reason it captures your shell's `PATH`
   (`Environment="PATH=<your PATH>"`): `systemd --user` never sources
   `~/.profile`, so without the pin the daemon's children — `gh` for the board,
   `git`, every agent CLI — resolve against the distro's stock `PATH`, and a
   `~/.local/bin/gh` loses to whatever `/usr/bin/gh` the distro shipped with.
   If you wrote the unit by hand, add that line yourself.

   **After rebuilding or reinstalling the binary, restart the unit**
   (`systemctl --user restart ralphy-daemon.service`). The daemon spawns its
   own executable for every query (`changes list`, the board fold, …); a
   running daemon whose file was replaced underneath it sees
   `/proc/self/exe → … (deleted)` and every such query fails with
   `query read failed` until it is restarted.

4. **Start it, and start it at boot.**

   ```text
   systemctl --user enable --now ralphy-daemon.service
   ```

5. **Let the Windows daemon keep it awake** — see *WSL: who keeps the distro
   awake* above. The Windows daemon reads the store at start and opens a
   keepalive for every peer that announced a distro; restart it once after the
   peer's first announcement, or nudge the peer from the ADE.

   A sleeping peer can also be woken on demand. Its environment group reads
   `asleep` when WSL has stopped the distro — after `wsl --shutdown`, or when
   the Windows daemon's process tree was killed and its handle went with it —
   and `unreachable` when the distro is up but its daemon is not. Clicking that
   chip wakes it, and so does opening one of its projects; both call
   `POST /api/fleet/nudge?daemon_id=<id>`, which opens the keepalive (if this
   daemon is not already holding one), runs
   `wsl.exe -d <distro> -e systemctl --user start ralphy-daemon.service`, and
   then waits, up to 30 s, for the peer to answer its handshake. The reply's
   `ready` is the field to act on: `nudged` only ever meant that `wsl.exe` was
   spawned.

   Step 1 remains the prerequisite no nudge can substitute for.

The Windows daemon needs no flag: it reads `%USERPROFILE%\.ralphy\peers\` fresh
on every request, so a newly announced peer appears on the next page load — no
restart needed.

### How Windows protects the secrets of the WSL daemon

`--peer-store` does one more thing. When the Windows daemon has started at least
once, your Windows account also protects the secrets that the WSL daemon keeps,
such as its access token. A copy of the WSL disk does not open them. The WSL
daemon asks Ralphy on Windows for this at its start, so the first folder that you
give with `--peer-store` must be the one of your own Windows account. Give no
folder that another person can write in: the WSL daemon starts the program that a
file in that folder names. `ralphy doctor` in WSL says how the secrets are
protected: here it says "Protected by the system".

From then on, the WSL daemon needs Ralphy on Windows each time it starts, and so
do the commands that read a secret. They cannot open the secrets:

- **When you remove Ralphy on Windows** (`ralphy uninstall`, with or without
  `--purge`). Install it again and start its daemon once. Then restart the WSL
  daemon.
- **When WSL cannot start Windows programs, or cannot read the Windows drive.**
  Test it in WSL with `cmd.exe /c ver`. When it works again, restart the WSL
  daemon: it does not try again by itself.
- **When you change where WSL shows the Windows drives.** Ralphy looks for them in
  `/mnt` only. With another `root` in the `[automount]` part of `/etc/wsl.conf`,
  Windows does not protect the secrets. If you change it later, put the old value
  back.
- **After you install Windows again, after an administrator resets your Windows
  password, or when you move the distribution to another computer.** This is for
  good. Sign in, pair your devices and add your hosts again, and open each vault
  with its password.

In each case `ralphy doctor` in WSL names the secret, the reason and what to do.
Do not delete the file `store-key`: no other file opens the secrets.

### What the descriptor's token does and does not protect

The descriptor at `<store>/peers/<daemon_id>.toml` carries that daemon's access
token in the clear. It protects against **other users and other machines** —
nothing on the network can reach a loopback listener, and nothing another user
can read grants access. It does **not** protect against code running as you:
anything with your profile can read the file, and on `/mnt/c` it cannot even be
mode-protected — 9p drvfs without `metadata` silently ignores `chmod 600`,
leaving only the Windows profile ACL (ADR-0052 §3). Treat a peer store the same
way you treat `~/.ralphy/daemon-token` itself.

This is the descriptor of a WSL peer. For a host on another computer, added
with `ralphy host add`, the descriptor has no token: the token is in its own
sealed file, `<store>/peers/<daemon_id>.token`.

### When a peer's file tree flickers or empties

The symptom is specific: the FILES tree paints, then blanks; a reload paints it
again; a file created on the peer never shows up. The tree is fine and so is the
peer — what has run out is the **dialling host's ephemeral ports**.

Check it from the host that dials (the Windows side, for a WSL peer):

```text
netstat -ano -p tcp | grep -c ":<peer-port>.*TIME_WAIT"
netsh int ipv4 show dynamicport tcp
```

A count approaching the dynamic range (16384 by default) means every new
`connect` is about to fail with `os error 10048`, "address already in use". The
peer answers in milliseconds throughout, which is what makes this look like a
tree bug rather than a transport one. The pool in `peer/client.rs` and the poll
pacing in `spawn_peer_tree_poller` exist to make this unreachable; a recurrence
means something is polling in a loop again.

To see which, the daemon logs every poll with the reason it came back — a
healthy one reads `reason=timeout` after its full 25 s window, or `reason=dirty`:

```text
# in the WSL unit: systemctl --user edit ralphy-daemon.service
[Service]
Environment="RUST_LOG=ralphy_daemon=debug"
```

then `journalctl --user -u ralphy-daemon.service | grep 'peer tree poll'` and
group by `reason`. Anything answering in milliseconds — `no-receiver`,
`no-sub`, a burst of `dirty` — is the caller spinning. Take the reading with the
ADE open on the peer's project and the tree expanded, and with nothing
else probing the peer: a `curl` loop of your own exhausts the same pool and will
be blamed on the daemon.
