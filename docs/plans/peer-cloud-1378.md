# Peer cloud copies: a main daemon sends for a peer with no connection (PRD #1378) - Staged Program

<!-- scaffolded 2026-12-14 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/peer-cloud-1378.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/peer-cloud-1378-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/peer-cloud-1378.md <phase id> <event> "<detail>"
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
The operator asked on 2026-12-14: plan PRD #1378 (a main daemon sends cloud copies for a peer with no connection) and
its five slices, in the shape of the executed program `cloud-storage-1324`. Issues read on 2026-12-14 at `origin/main`
62797ce16. The decisions are on `main` (PR #1376): ADR-0103 amendment "2026-12-14 — the main daemon sends for a peer
with no connection", ADR-0072 amendment "2026-12-14 — D8: a main daemon sends for a peer", and **Main daemon** in
`CONTEXT.md`. They are settled; this program does not reopen them.

- **A** (#1379, tracer) — the send of the vault space over given bytes; the peer routes for a main daemon (vault list,
  bytes, result), the rule that a daemon with no connection does not send by itself; the peer cloud sender of the
  main daemon over the shared peer tree pollers. Three stages.
- **B** (#1380) — the cloud claim: one main daemon per peer, a 3-minute hold, the holder checked on the peer. Two stages.
- **C** (#1381) — Settings → Cloud storage: one connection and a Peers section (switch written on the peer, five
  states). One stage.
- **D** (#1382) — `pending_since` on the peer, the `cloud-no-sender` request after 24 h, the send of a change that
  waited, and a vault created later. Three stages.
- **E** (#1383) — Install and a restored entry into a peer checkout through the main daemon, with the access rule of
  a peer write, and the Restore targets across peers. Three stages.

Decisions recorded for the whole program (each phase's Context has its own):
- **The automatic calls are routes under `/api/cloud-storage/main`** on the peer (as `/api/telegram/main` is the
  Telegram claim), JSON with golden fixtures, taking only a machine bearer. Vault bytes travel in base64 with their own
  body cap; `/api/peer/command` (about 5.4 MB) is not used for them and its cap is not raised.
- **No raise of the peer protocol** (`PEER_PROTOCOL_VERSION` stays 7): every new route is new, an older peer answers
  404, and the main daemon shows it as "update this peer"; a new field in a page type the pin lists is optional.
- **A daemon with no connection of its own does not send after a change** (phase A), so a peer with an adapter and no
  account raises no failed send; its vault waits for a main daemon. "Send now" is unchanged.
- **A peer vault notes no conflict on the main daemon** (phase A): the rotation runs, so no head is deleted, but a
  conflict in the cloud copy of a peer vault is not shown. A follow-up issue may add it (the PRD does not ask).
- **Install into a peer checkout with no vault needs no grant; over a vault it needs the relay grant** (phase E), so the
  lost-vault story works and a token alone never replaces a vault.
- **Tests never reach Google**: `InMemory` or a failing test port, two in-process daemons on `127.0.0.1:0`.

**Phase trees and branches.** Each phase runs in its own worktree under the Worktree root, on its own branch, made by
the parent from PowerShell when the phase starts: `git -C C:\Dev\ralphy worktree add
C:\Dev\ralphy\.claude\worktrees\peer-cloud-1378-a -b feat/1379-peer-cloud-tracer plans/peer-cloud-copies`
for A, and the same with each phase's slug, branch and base below (the Ralphy guard hook refused the Bash form in
planning). Bases: A from `plans/peer-cloud-copies` at the landing commit of this plan; B and E from A's tip; C and D
from B's tip. Branches: A `feat/1379-peer-cloud-tracer`, B `feat/1380-peer-cloud-claim`, C
`feat/1381-peer-cloud-settings`, D `feat/1382-peer-cloud-pending`, E `feat/1383-peer-cloud-restore`. D depends on B,
not only on A as the issue says, because D edits `peer/cloud_sender.rs`, which B changes. After a phase is closed and
pushed, the parent deletes that tree's `target/` (about 30 GB each).

**Push and pull requests.** The parent pushes each phase branch when the phase closes and opens its pull request
(`gh pr create` after `unset GH_TOKEN` in Bash; base = the branch it started from, `main` for A), with the phase's
changelog and its manual checks in the body. The parent never merges: the operator does. A pull request opened on
another phase's branch is retargeted to `main` after that branch merges (close and reopen it to start CI). A's pull
request carries the landing commit of this plan (`plans/peer-cloud-copies` is not on `origin/main`).

**Merge order (the operator):** A; then B and E (any order); then C and D (after B, any order).

**Files that meet only at merge** (the second pull request resolves a small conflict; for a golden fixture, run the
test again with `UPDATE_GOLDEN=1`): E with B, C and D in `routes/api_cloud_storage.rs` (the route lines),
`ui-tests/index.mjs` and `vault.rs` (re-exports); E with D in `vault/cloud/install.rs` (D clears `pending_since` in `record_version`, E cuts the install of
bytes out of `install`); C with D in `ui-tests/fixtures/api-cloud-storage-main-vaults.json` only if C regenerates it
(C should not).

**Left for a human after the program:** the manual checks each phase lists under `## End-to-end verification` (a WSL
peer with no Google Drive sends through the Windows daemon; two main daemons; Settings; pending after the main daemon
is off; a restore into a WSL checkout); the follow-up on conflicts of peer vaults; brand verification #1332 stays
outside this program.

Gate warnings carried here: in E, Stages 2 and 3 are a chain of ~40k tokens with nothing between them, and the gate
suggests merging them; each keeps its own outcome and gate (the daemon side, then the ADE side), so a red stays small.
Sizing: the twelve stages sum to about 290k tokens of reading, well past one session, so staging is the right shape.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| A | `peer-cloud-1378-a.md` | #1379 | none |
| B | `peer-cloud-1378-b.md` | #1380 | A |
| C | `peer-cloud-1378-c.md` | #1381 | A, B |
| D | `peer-cloud-1378-d.md` | #1382 | A, B |
| E | `peer-cloud-1378-e.md` | #1383 | A |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| A | `peer-cloud-1378-a.md` | | |
| B | `peer-cloud-1378-b.md` | | |
| C | `peer-cloud-1378-c.md` | | |
| D | `peer-cloud-1378-d.md` | | |
| E | `peer-cloud-1378-e.md` | | |
