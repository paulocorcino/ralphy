# Several operators on one shared host (epic #1123) - Staged Program

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/shared-host-1123.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/shared-host-1123-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/shared-host-1123.md <phase id> <event> "<detail>"
   ```
   Events: `phase-started`, `phase-closed` (with its closing commit or summary), `halted`.
   After a compaction, a resume, or any doubt: read this run log, then the run log of each
   started phase, before the next action.
2. **Phase frontier.** A phase is *ready* when every phase its `Depends on:` names is closed.
   Start ready phases in table order: log `phase-started`, then run that phase plan's own
   `## Execution model` as its parent, from this same session.
   Phases ready together run side by side: their ready stages form one frontier, launched
   longest `chain` first across phases, never more in flight than `Concurrency` below, and each stage is launched, integrated and verified as
   its own phase plan says, in its own phase's tree, under `## Execution policy` § Worktree root.
3. **Phase close.** A phase is closed when its plan's last step is done (end-to-end
   verification, reviewer gate, summary). Log `phase-closed`, then recompute the ready phases.
   A closed phase lives on in git, its run log and its summary; its plan is not read again.
4. **Red.** A phase that halts for a human holds only the phases that depend on it; the others
   go on. Once nothing can run, stop with the halted phase's own message and notification.
5. **After the last phase**, fill `## Program summary` and list what is left for a human (the
   pull requests to open, and their merge order from `## Context`).

## Execution policy
- Concurrency: 3 — stages in flight across every phase that runs; each phase
  plan's own policy governs its stages (retries, stall window, working tree, reviewer).
- Worktree root: `C:/Dev/ralphy/.claude/worktrees/` — the repo already keeps its worktrees there
  (`git worktree list`), and `.git/info/exclude` ignores `**/.claude/worktrees/`

## Context
Epic #1123 (several operators on one shared host) has eight sub-issues. Decision: ADR-0032 amendment
"several operators on one shared host" (S1–S8), merged in PR #1122; glossary terms **Shared host** and **Neighbor**.
Issues read on 2026-12-09 at `main` e20c00dd (clean).

Why phases: seven backlog items with code, one pull request each (each issue asks for its own changelog fragment).
**#1131 is not in this program:** it is the live check of the whole epic on a real host with two accounts and a
second computer, a human's work after every phase has merged. The live part of #1129 (a Windows host with two
accounts) is the person's too.

- **A** (#1124) — the port of each account, chosen at `install` and stored in `daemon.toml`; one function finds it.
  Four stages. D, E and G build on it.
- **B** (#1125) — the session and device cookies carry the daemon id. One stage.
- **C** (#1126) — the plain-http warning line and no "keep me signed in" there. One stage.
- **D** (#1127) — `install` on a shared host: network bind, required login; no start without an authenticator.
- **E** (#1128) — the neighbor routes and search, the hide verb, the dropdown on the login page. F builds on it.
- **F** (#1130) — an open daemon reports a neighbor; the ADE bar. One flag, one component.
- **G** (#1129) — `host add` to a Windows host writes the port `describe` reports. One stage.

Decisions the person took at the planning gate (2026-12-09): the design-system entries of C, E and F land as each
phase's first commit and are approved in the pull request review (the run does not pause); the hide marker gets a
verb, `ralphy daemon hide-from-neighbors on|off`. Every other open point is decided in the phase plan's Context.

**Phase trees and branches.** Each phase runs in its own worktree under the Worktree root, on its own branch:
`git worktree add <root>/shared-host-1123-<x> -b <phase branch> <base>`. Bases: A, B, C from `main` (at the landing
commit); D, E and G from A's tip; F from E's tip. Branches: A `feat/1124-port-per-account`, B
`feat/1125-cookie-names`, C `feat/1126-plain-http-warning`, D `feat/1127-shared-posture`, E
`feat/1128-neighbor-jump`, F `feat/1130-neighbor-bar`, G `feat/1129-windows-peer-port`. The plans are tracked, so
every phase tree already has them.

**Files that meet only at merge** (separate branches, small conflicts the second pull request resolves):
`routes/api_security/session.rs` (B, C), `routes/guard.rs` (B, E), `wb-login.part.html` and `wb-api.ts` (C, E),
`docs/DESIGN-SYSTEM.md` (C, E, F: three separate rows), `crates/ralphy-cli/src/daemon.rs` and
`cli/tests/daemon_cmd.rs` (D, E: both start from A's tip), `crates/ralphy-daemon/src/listen.rs` (D only after A).

**Pull requests and merge order (a human opens and merges them):**
1. A, B, C -> `main`, in any order.
2. D, E and G, each opened on A's branch and retargeted to `main` after A merges (close and reopen to start CI).
3. F, opened on E's branch and retargeted after E merges.
Before the tag: the release workflow on D's branch (`gh workflow run release.yml --ref feat/1127-shared-posture`)
for the Linux and macOS account counts, and on A's branch for the port code.

**Left for a human after the program:** the manual checks each phase lists in its `## End-to-end verification`
(the update script after `install` on this computer; one browser signed in to two daemons; the look of the warning
line, the dropdown and the bar, approved in their pull requests; the Windows host with two accounts); then #1131.

Gate warnings carried here: phases B, C, D and G are one stage each, and C, F and G are small (about 20k–40k
tokens), so the gate may warn that a phase fits one session; they stay staged because each is its own pull request
with its own reviewer. Phase B's one stage is about 58k tokens: the cookie names must change at every site in one
commit.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| A | `shared-host-1123-a.md` | #1124 | none |
| B | `shared-host-1123-b.md` | #1125 | none |
| C | `shared-host-1123-c.md` | #1126 | none |
| D | `shared-host-1123-d.md` | #1127 | A |
| E | `shared-host-1123-e.md` | #1128 | A |
| F | `shared-host-1123-f.md` | #1130 | E |
| G | `shared-host-1123-g.md` | #1129 | A |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| A | `shared-host-1123-a.md` | 796eca74 | closed; reviewer pass-with-fixes (install on a second Windows account took the first account's 7257: fixed) |
| B | `shared-host-1123-b.md` | 4aceeba8 | closed; reviewer pass-with-fixes (two cookie read-back tests added) |
| C | `shared-host-1123-c.md` | 4fba2470 | closed; reviewer pass-with-notes |
| D | `shared-host-1123-d.md` | 1192babb | closed; reviewer pass-with-fixes (WSL peer not a neighbor; hidden Windows accounts not persons, the person's decision) |
| E | `shared-host-1123-e.md` | 0465826b | closed; reviewer pass-with-fixes (exact neighbor replies, one shared search, own port left out) |
| F | `shared-host-1123-f.md` | b7a73ca6 | closed; reviewer pass-with-fixes (planned texts, no inline style) |
| G | `shared-host-1123-g.md` | bb4dd732 | closed; reviewer pass-with-notes |

Left for a human:
- Open the pull requests from the branches in `## Context` and merge them in its order: A, B, C to `main`; D, E, G on
  A's branch, retargeted after A merges (close and reopen to start CI); F on E's branch, retargeted after E merges.
  `main` moved during the run; each pull request resolves its own small conflicts.
- Before the tag: `gh workflow run release.yml --ref feat/1127-shared-posture` and `--ref feat/1124-port-per-account`
  (the Linux and macOS account readers and the port code were not built on this machine).
- The manual checks each phase lists: the update script after `install` here (this computer counts two persons,
  so `install` gives it the shared posture and stops until `ralphy daemon setup`); one browser signed in to two
  daemons; the look of the warning line, the dropdown and the bar, approved in their pull requests; the Windows host
  with two accounts; then #1131.
- Two ralphy-daemon tests fail only some of the time under load (`a_console_opens_in_the_selected_checkout_and_says_so`,
  `a_lagged_receiver_sends_the_screen_again_from_a_new_offset`); outside this program.
