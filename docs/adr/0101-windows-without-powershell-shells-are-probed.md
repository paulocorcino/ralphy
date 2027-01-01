# On Windows, every shell is probed before use, and each adapter names the shells it accepts

Status: proposed
Kind: structural
Protects: portability, operability

Amended by ADR-0114 (proposed: Grok Build replaces Cursor, and its hooks need no
shell).

## Context

Some Windows machines block PowerShell by policy (AppLocker, WDAC or a group
policy) and do not allow WSL. On such a machine an operator can still install
Git for Windows, which brings Git Bash. Today Ralphy does not work there.

What exists today (read on 2026-12-06):

- The **free console** picks its shell with `default_shell`
  (`crates/ralphy-daemon/src/session/spec/console.rs:14`): `pwsh`, then
  `powershell`, then `%ComSpec%`, then `cmd.exe`. It checks only that the
  program is on the path. A `powershell.exe` that a policy blocks is found,
  chosen, and the console fails to start. There is no way to choose a shell.
- Only the Cursor adapter chooses the shell of its vendor CLI: PowerShell when
  it is on the path, else it sets `SHELL` and `MSYSTEM` to Git Bash
  (`crates/ralphy-agent-cursor/src/command.rs:142`, ADR-0042 D20). The other
  vendor CLIs pick their own shell, and some need PowerShell.
- A run stops before an issue through `StopReason`
  (`crates/ralphy-core/src/runner/types.rs:173`) from the run's preflight
  (`crates/ralphy-core/src/runner/queue_run.rs:125`). `Outcome`
  (`crates/ralphy-core/src/types.rs:129`) is the result of one agent call,
  classified from what the vendor did.
- `ralphy schedule` wraps its task in `pwsh -NoProfile -WindowStyle Hidden
  -Command` (`crates/ralphy-cli/src/schedule/platform.rs:76`).
- `install.sh` refuses Windows and points to `install.ps1`
  (`assets/install/install.sh:73`). Git Bash on this machine has `curl`,
  `sha256sum` and `unzip` (checked 2026-12-06, Git for Windows,
  `uname -s` = `MINGW64_NT-10.0-26300`).
- `ralphy host install` for a Windows host writes the binary and the key with
  `powershell -Command` (`crates/ralphy-cli/src/host/shell.rs:143`, `:194`).
- The daemon autostart already needs no PowerShell
  (`crates/ralphy-daemon/src/autostart.rs:5`).

Which shells each vendor CLI accepts on Windows is not measured yet, except
for Cursor. The spike in D13 measures them.

## Decision

**D1.** A Windows machine where PowerShell and WSL are blocked, and Git Bash is
installed, is a supported machine for the free console, the agent runs,
`install.sh`, `ralphy schedule` and `ralphy doctor`.

**D2.** The shells Ralphy knows on Windows are a closed set:
`ShellKind { Pwsh, WindowsPowerShell, GitBash, Cmd }`. There is no free path
to a shell program. MSYS2, Cygwin and busybox-w32 are not in the set; a new
kind is a new variant.

**D3.** A **shell probe** is one vendor-neutral function in
`ralphy-proc-util`. It starts the shell, runs a trivial command, and returns
"started" or "failed, with the reason". A program found on the path that
fails the probe is not available. The probe has no cache file.

**D4.** A Windows daemon runs the shell probe for every `ShellKind` when it
starts, and keeps the result in memory. The operator can run it again from
the Settings dialog. A Linux or macOS daemon runs no probe: its free console
uses `$SHELL`, as before.

**D5.** The console shell is a daemon-scoped setting, in the Daemon section of
the Settings dialog, only on a Windows daemon. Its values are Automatic, plus
each `ShellKind` that passed the probe. The operator can override it for one
free console when opening it; the override is not saved.

**D6.** Automatic means the first kind that passed the probe, in this order:
`Pwsh`, `WindowsPowerShell`, `GitBash`, `Cmd`. When none passed, opening a free
console shows an error that names the Settings dialog, and opens no console.

**D7.** When the chosen shell fails to start a free console:

- a shell the operator chose fails with an error, and no other shell is tried;
- Automatic tries the next kind in the order of D6, marks the failed kind as
  not available, and shows one line in the console that names both;
- a free console with a startup command never changes shell, whatever was
  chosen, because the command is written for one shell.

**D8.** The console shell setting does not apply to agent runs. A shell a human
types in and the shell a vendor CLI needs are separate facts.

**D9.** Each agent adapter declares, for Windows, an ordered list of the
`ShellKind` values its vendor CLI accepts. The declaration is part of the
agent contract in `ralphy-core`. An adapter that needs no shell declares an
empty list. How the chosen shell reaches the vendor CLI (`SHELL`, a vendor
variable, a flag) stays inside the adapter. The Cursor pin is the first
adapter that uses it.

**D10.** At the start of a run, before the first issue, Ralphy runs the shell
probe over the declared list of each adapter the run uses, the planner and the
executor of a **split run** both, and gives each adapter the first kind that
passed. Core never names a vendor to do this.

**D11.** When no declared kind passes for an adapter, the run stops before the
first issue with a new `StopReason` variant (working name `ShellUnavailable`)
that names the adapter and the kinds it accepts. It is not an `Outcome`: no
agent call happened.

**D12.** The ADE shows an agent whose declared kinds all failed the daemon's
probe as not available, with the reason, where the operator picks an agent.
`ralphy doctor` lists, for each agent, the kind it would use, or none.

**D13.** Before this ADR is accepted, a spike measures each vendor CLI on a
Windows VM where an AppLocker rule denies `powershell.exe` and `pwsh.exe`,
and the result is checked once on a physical locked-down machine. The spike
fills each adapter's list in D9.

**D14.** `install.sh` installs on Windows from Git Bash: `MINGW*` and `MSYS*`
map to the Windows target, the `.zip` archive is extracted with `unzip`, and
the launcher `ralphyw.exe` is checked as `install.ps1` checks it.
`install.ps1` stays.

**D15.** `ralphy schedule` on Windows starts `ralphy.exe` directly, with no
shell between the task and the binary.

**D16.** `ralphy host install` for a Windows host keeps using PowerShell on
that host. A remote Windows host without PowerShell is a known limit;
`ralphy doctor` on that host reports it.

## Consequences

- The agent contract gains a declaration, so adding a vendor gains one more
  item in the ADR-0040 inventory: its Windows shell list.
- A run on Windows starts one or two shell processes more before the first
  issue (about 100 ms each on Windows, not measured yet). The daemon starts
  four more at startup.
- `StopReason` gains a variant, so the run summary and the events that carry
  a stop reason gain a value.
- The free console of an operator with PowerShell does not change: Automatic
  picks `pwsh` or `powershell` as today.

## Considered options

- **One setting for the console and the agents.** A vendor CLI may need a
  shell the operator does not like to type in: Claude Code needs Git Bash.
  One setting would break one of the two.
- **A free path ("Other…") for the console shell.** No user asked for a
  shell outside the set, and a free path cannot be matched to the argument
  form each shell needs (`-Command`, `/c`, `-lc`).
- **A new `Outcome` for the refusal.** `Outcome` classifies what a vendor
  did. The refusal happens before any vendor runs, and a machine without the
  shell fails every issue alike, so it stops the run.
- **Each adapter probes by itself.** The same rule would live in every
  adapter crate.
- **The daemon's probe result read by the CLI from a file.** A run can start
  without a daemon, and the file can be old. One probe per run costs little
  next to an agent call.
- **Git Bash first in Automatic.** It would change the free console of every
  Windows operator who has Git installed.

## Compliance

- D2: checked by the compiler: `ShellKind` is an enum matched exhaustively.
- D3: not checked by code: a second probe written in another crate is found
  in review.
- D4, D5, D6, D7: not checked by code: behavior, pinned by the daemon's tests.
- D8: not checked by code: manual, reviewed in the PR.
- D9: not checked by code until the declaration exists; then by the compiler,
  as a required item of the agent contract.
- D10: not checked by code: that core names no vendor is the rule of
  ADR-0002, which the existing dependency check holds.
- D11, D12: not checked by code: behavior, pinned by the runner's tests.
- D13: not checked by code: needs a locked-down Windows machine.
- D14: not checked by code yet: a test that runs `install.sh` in Git Bash on
  the Windows runner of the release workflow is part of the work.
- D15: not checked by code: behavior, pinned by the schedule tests.
- D16: not checked by code: a known limit.
