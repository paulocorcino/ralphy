# Install Ralphy

## 1. Get the `ralphy` binary

One line installs it for your user. On Linux and macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.ps1 | iex
```

The script downloads the newest release for your computer, checks its SHA-256, puts
`ralphy` on your `PATH`, and ends with `ralphy doctor`. It needs no root and no
administrator, and asks before it goes on as either. To also start the daemon at sign-in,
end the Linux and macOS line with `| RALPHY_DAEMON=1 sh`, or on Windows run
`$env:RALPHY_DAEMON = '1'` first. To read the script before it runs, download it, read it,
then run the file. Run it again to repair an install.

In a desktop session the script also adds Ralphy to the Start menu (Windows) or the
applications menu (Linux and macOS) with `ralphy tray install`, and starts the tray once. The
tray starts the daemon and opens the ADE. Over SSH, in WSL, or with no display, it adds no
menu entry and starts nothing. To add the menu entry but not start the tray, set
`RALPHY_TRAY_START=0`.

To open Ralphy later, use that menu entry, or run `ralphy open` in a terminal.

Ralphy then starts at each login: its icon shows, and no window opens. To turn this off, click
**Start at login** in the menu of the icon, run `ralphy tray install --no-login`, or set `RALPHY_TRAY_LOGIN=0` before you install. A later
install keeps your choice.

To install by hand, take the archive for your platform from the
[Releases page](https://github.com/paulocorcino/ralphy/releases): Windows (x64; on ARM64 it
runs under emulation), Linux (x64 and ARM64), or macOS (Intel and Apple Silicon). Unzip it
anywhere, then let it put itself on your `PATH`:

```bash
./ralphy install
```

It links `ralphy` into `~/.cargo/bin` when you have one, otherwise `~/.local/bin`. When that
folder is not on your `PATH`, it adds it: to your shell start-up files on Linux and macOS, or
to your user `Path` on Windows. Then open a new terminal. `--no-modify-path` leaves your
`PATH` alone.

To build from source, see [BUILDING.md](BUILDING.md).

## 2. What you need

- At least one coding-agent CLI, signed in. Ralphy opens it in the consoles and uses it for
  the runs. [Claude Code](https://claude.com/claude-code) is the default; Codex, OpenCode,
  Copilot, Cursor, Antigravity and Kimi work too.
  [Which agents, and how to pick one](agents.md)
- The `gh` CLI, logged in, for the issue board and the overnight run. Check with
  `gh auth status`. Without GitHub, the consoles, explorer, notes and changes still work.

You need no API key. Git and Python must be installed too. `ralphy doctor` checks all of
this and prints the version of each tool it finds.

## 3. Start the ADE

```bash
ralphy daemon install   # start it at each login, and open the setup in your browser
ralphy daemon add .     # register the repo you are in (repeat for each project)
```

The setup page asks for a name and an avatar. If your computer has no browser, follow the
no-browser path in [daemon.md](daemon.md#setup-and-status).

Open `http://127.0.0.1:7257`, pick your project in the sidebar, and open an agent from the
Consoles menu.
The agent now works on your computer, and you watch it from a browser.

To start Ralphy each time you log in, `ralphy daemon install` registers it with your OS (Task
Scheduler on Windows, a systemd user unit on Linux and WSL, a launchd agent on macOS).
`ralphy daemon uninstall` removes it. More in [daemon.md](daemon.md).

## Open it from another device

The ADE is a web page served by your own computer, so any device that can reach that
computer can open it. Ralphy puts no service of its own in between: you choose how your
computer is reached.

- On your own network, bind it to a LAN address: `ralphy daemon --bind 0.0.0.0`. A bind
  that is not loopback requires the access token (see [daemon.md](daemon.md)), or the daemon
  refuses to start.
- From anywhere, put a tunnel in front of it (dev tunnels, ngrok, Cloudflare Tunnel). If the
  tunnel keeps the original hostname, declare that name:
  `ralphy daemon --allowed-host my-tunnel.example.dev`. Declare the exact name, never a
  wildcard. This stops other websites from reaching your daemon through your browser (DNS
  rebinding).

When the ADE can be reached beyond loopback, turn on require-login: a password plus a code
from an authenticator app (TOTP), set up from the Security panel with a QR code you scan
once. It is off by default, because how far your computer can be reached is your decision.

## Update

`ralphy update` installs the newest release: it checks the published checksum, replaces the
binary in place, and restarts the daemon if one is running. `ralphy update --check` only
tells you what is new.

## Uninstall

```bash
ralphy uninstall                # stop the daemon, remove ralphy, and take it off your PATH
ralphy uninstall --purge --yes  # also delete ~/.ralphy (settings, token, peers, logs), without asking
```

In a terminal it first asks whether to delete `~/.ralphy`; the answer is no unless you type `y`.
Without a terminal it keeps `~/.ralphy` unless you add `--purge --yes`. It takes a folder
off your PATH only when `ralphy install` added it: on Windows, `~/.cargo/bin` stays when
rustup put it there. It never changes a project's `.ralphy/` folder or its GitHub labels. To also remove timers, peers, worktrees and Telegram, follow
[Removing Ralphy](getting-started.md#removing-ralphy).
