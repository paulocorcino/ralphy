<h1 align="center">
  <img src="assets/icons/ralphy.svg" alt="Ralphy" width="64" valign="middle"> Ralphy
</h1>

<p align="center">
  <a href="https://github.com/paulocorcino/ralphy/releases"><img src="https://img.shields.io/github/v/release/paulocorcino/ralphy?include_prereleases&label=release&color=D97706" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/built_with-Rust-D97706?logo=rust" alt="Built with Rust">
  <img src="https://img.shields.io/badge/Windows%20%7C%20Linux%20%7C%20macOS-4493F8" alt="Supported platforms: Windows, Linux and macOS">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPLv3-4493F8" alt="License: GPLv3"></a>
</p>

<h3 align="center">Your coding agents, on your computer, from any screen.</h3>

<p align="center">
  An open-source, self-hosted Agentic Development Environment (ADE). Run Claude Code, Codex and other agent CLIs side by side in your browser, check on them from your phone, and let Ralphy work your GitHub issues while you sleep. Ralphy has no cloud service and needs no API key: it uses your computer and the subscription you already pay for.
</p>

<p align="center">
  One small program: a download of about 16 MB, no runtime to install, and a daemon that uses about 60 to 120 MB of memory with consoles open.
</p>

<h3 align="center"><a href="docs/install.md">Install</a> &nbsp;·&nbsp; <a href="docs/README.md">Docs</a> &nbsp;·&nbsp; <a href="docs/overnight-run.md">The overnight run</a></h3>

<p align="center">
  <img src="docs/screenshots/readme-workbench.png" alt="The Ralphy ADE: the project tree on the left, and a Claude Code console and a Codex console side by side" width="960">
</p>

## Features

<table>
<tr>
<td width="50%" valign="middle">

### Many agents, one screen

Agent CLIs run as real terminals, side by side on one stage. Give an agent its own worktree, and two agents never edit the same files.

[Agents](docs/agents.md) · [Worktrees](docs/daemon.md#worktrees)

</td>
<td width="50%">
  <img src="docs/screenshots/readme-columns.png" alt="Three consoles as columns: Claude and Codex on the same project, and a second Claude in its own worktree" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Pick up on any screen

The terminals run on your computer, not in the browser. Close the laptop, open the same address on a tablet, and your sessions and your layout are still there.

[Open it from another device](docs/install.md#open-it-from-another-device)

</td>
<td width="50%">
  <img src="docs/screenshots/readme-any-screen.svg" alt="Ralphy runs on your computer; a desktop, a laptop and a phone open the same ADE, with the same consoles in the same layout" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Made for the phone too

A key bar adds the keys a phone keyboard does not have: Esc, Tab, Ctrl and the arrows. Paste a screenshot straight into an agent, and lock a console so a finger cannot move it.

[The daemon guide](docs/daemon.md)

</td>
<td width="50%">
  <img src="docs/screenshots/readme-phone-opencode.png" alt="OpenCode in a console on a phone, with the key bar at the bottom" width="48%">
  <img src="docs/screenshots/readme-phone-claude.png" alt="Claude Code on a phone, working in a worktree, with the key bar at the bottom" width="48%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Read and ship the work

A file tree with a real editor (Monaco), the diff of every change, and stage and commit in the same page. Nothing is pushed until you decide to push.

[The daemon guide](docs/daemon.md)

</td>
<td width="50%">
  <img src="docs/screenshots/readme-changes.png" alt="The Changes view: a staged file, a side-by-side diff, and a commit message ready" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Your other computers, in the same page

Add a server, a second machine or a WSL distro. `ralphy host add` connects over SSH and `ralphy host install` puts Ralphy on the other side. Its projects, files and consoles then show up next to yours, and its agents run on that machine.

[Add a WSL peer](docs/daemon.md#local-fleet-adding-a-wsl-peer) · `ralphy host --help`

</td>
<td width="50%">
  <img src="docs/screenshots/readme-fleet.png" alt="The project list with a group for this computer and a group for a connected WSL Ubuntu, each with its own project" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Notes next to the agents

Markdown cards on the same stage as your consoles, with task lists, tables and Mermaid diagrams. Each note is a file in your project.

</td>
<td width="50%">
  <img src="docs/screenshots/readme-fence-note.png" alt="A fence with a Kimi console and a PowerShell console from two projects, and a note beside them" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Wake up to finished issues

Label an issue `ready-for-agent`. Overnight, Ralphy plans it, lets an agent write the code, runs the tests itself, and commits to a branch. In the morning you read one diff and merge what you like.

[The overnight run](docs/overnight-run.md) · [Verify gate](docs/verify-gate.md)

</td>
<td width="50%">
  <img src="docs/screenshots/readme-board.png" alt="The Board with an issue labeled ready-for-agent open beside the backlog" width="100%">
</td>
</tr>
</table>

Also included:

- [Telegram](docs/telegram.md): a status card for each run, and a message when an agent waits for your answer.
- [Scheduled runs](docs/scheduling.md): work through the queue every night on a timer.
- [Event streaming](docs/events.md): send every run event to a dashboard or a webhook.
- [Sign-in with a code](docs/install.md#open-it-from-another-device): a password and an authenticator app code when the ADE is reachable from other devices.
- [Saved settings](docs/configuration.md): stop typing the same flags for every run.

## Supported agents

<p>
  <a href="docs/agents.md"><kbd>Claude Code</kbd></a> &nbsp;
  <a href="docs/agents.md"><kbd>Codex</kbd></a> &nbsp;
  <a href="docs/agents.md"><kbd>OpenCode</kbd></a> &nbsp;
  <a href="docs/agents.md"><kbd>GitHub Copilot</kbd></a> &nbsp;
  <a href="docs/agents.md"><kbd>Grok Build</kbd></a> &nbsp;
  <a href="docs/agents.md"><kbd>Antigravity</kbd></a> &nbsp;
  <a href="docs/agents.md"><kbd>Kimi</kbd></a>
</p>

Plan with one agent and write the code with another. A console can also run any other command, such as `htop` or `lazygit`.

## Install

On Linux and macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.ps1 | iex
```

The script opens Ralphy, and the setup asks for a name and your first project. To open it later, use the Start menu or the applications menu, or run:

```bash
ralphy open
```

On a server, over SSH, or in WSL there is no icon to open: run `ralphy daemon install` ([how](docs/install.md#on-a-server-over-ssh-or-in-wsl)). A script can also [set up a new server](docs/server.md), with OpenTofu, Terraform or cloud-init.

You need at least one agent CLI, signed in, and the `gh` CLI for the issue board.
[Install](docs/install.md) covers the manual download, autostart, updates, and how to remove Ralphy.

## What stays on your computer

Ralphy has no account, no cloud service of its own, and no telemetry. Your prompts and the code an agent reads go to that agent's vendor, under your own login. Issue data goes to GitHub through `gh`. Telegram, the event sink and remote images in the ADE send data only after you turn them on. [SECURITY.md](SECURITY.md)

## How it works

Ralphy is one Rust binary with no runtime to install: the release archive is about 16 MB, and the ADE is plain web assets served by the binary, with no Electron. `ralphy daemon` owns the terminals: each console is a real PTY on your computer, and the browser shows it through a WebSocket. Each agent vendor is an adapter behind one contract, so the run loop and the git work do not depend on a vendor.

[Architecture](docs/ARCHITECTURE.md) · [Design decisions](docs/adr/) · [Glossary](CONTEXT.md) · [Build from source](docs/BUILDING.md)

## Credits

The Ralph loop, the unattended plan-execute-commit pattern, is [Geoffrey Huntley](https://ghuntley.com/ralphy/)'s. The triage labels (`ready-for-agent`, `ready-for-human`) are [Matt Pocock](https://github.com/mattpocock)'s, from his [engineering skills](https://github.com/mattpocock/skills/tree/main/skills/engineering/setup-matt-pocock-skills).

## License

GPLv3, see [LICENSE](LICENSE). Copyright (C) 2026 Paulo Corcino.
