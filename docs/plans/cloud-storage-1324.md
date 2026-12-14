# Cloud storage for vault copies (epic #1324) - Staged Program

<!-- scaffolded 2026-12-13 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/cloud-storage-1324.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/cloud-storage-1324-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/cloud-storage-1324.md <phase id> <event> "<detail>"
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
The operator asked on 2026-12-13: plan epic #1324, cloud storage (PRD in the epic body). Six slices, six pull
requests. Issues read on 2026-12-13 at `main` 4792e901e; ADR-0103 (proposed) and its amendments to ADR-0092 and ADR-0072,
the rows of `docs/ARCHITECTURE.md` and the terms of `CONTEXT.md` are on `main` (the "Pending commit" banners in the
issue bodies are out of date). The spike #1325 is closed: a second installation of the same OAuth client, as the same
user, lists and reads the `drive.file` files of the first, so ADR-0103 D14 holds and no amendment is needed.
#1332 (Google brand verification) is a manual task of the operator, outside this program.

- **A** (#1326, tracer) — the port crate `ralphy-cloud-storage` with its in-memory adapter and contract tests, the
  crate rules, the vault header version 2 with a vault id, the port in `DaemonConfig`, and Send now in the vault modal
  over the in-memory adapter (unwired in a released build: the CLI passes `None`). Four stages.
- **B** (#1327) — the adapter crate `ralphy-storage-gdrive` (device flow, token file, Drive API v3), the composition
  root, the `/api/cloud-storage` routes with the peer relay, Settings → Cloud storage. Four stages.
- **C** (#1328) — the vault space switch, the exclusion, the send 60 s after each change, two attention kinds.
- **D** (#1329) — parents, the rotation of 5, conflicts and the pick.
- **E** (#1330) — the Restore list and Install into any checkout, Restore from cloud in an empty vault modal.
- **F** (#1331) — Open without installing (read-only, restore single entries) and Delete this copy.

Decisions recorded for the whole program (each phase's Context has its own):
- **The client id and secret of Google are embedded at build time** from `RALPHY_GDRIVE_CLIENT_ID` /
  `RALPHY_GDRIVE_CLIENT_SECRET` (`option_env!`), set by the release workflow from repository secrets; nothing of the
  spike's `client.json` enters the repo. A build without them has no Google Drive and says so in Settings.
- **The token file is written owner-only through `ralphy_daemon::owner_only::write_owner_only`**, which the
  composition root passes to the adapter as a function; the adapter never depends on the daemon.
- **Daemon-wide actions are routes** under `/api/cloud-storage` (connect, state, disconnect, the space switch, the
  copies, install, open, restore-entry, delete); **a checkout's actions are vault verbs** (`vault.cloud.send`,
  `vault.cloud.exclude`, `vault.cloud.pick`), which already relay to the peer that holds the checkout.
- **No new third-party package:** `ureq`, `uuid`, `serde_json`, `jiff`, `thiserror` are already in `Cargo.lock`.
- **Tests never reach Google**: a fake HTTP server on `127.0.0.1:0` stands for the device flow and Drive API v3, and
  the browser checks stub the cloud routes in the page.

**Phase trees and branches.** Each phase runs in its own worktree under the Worktree root, on its own branch, made by
the parent when the phase starts: `git worktree add <root>/<phase slug> -b <branch name> <base branch>`; the plans are tracked, so
every tree has them. Bases: A from local `main` at the landing commit; B from A's tip; C and E from B's tip; D from
C's tip; F from E's tip. Branches: A `feat/1326-cloud-storage-tracer`, B `feat/1327-gdrive-connect`, C
`feat/1328-cloud-auto-send`, D `feat/1329-cloud-versions`, E `feat/1330-cloud-restore`, F `feat/1331-cloud-open-delete`.

**Push and pull requests.** The parent pushes each phase branch when the phase closes and opens its pull request
(`gh pr create`, base = the branch it started from, `main` for A), with the phase's changelog and its manual checks in
the body. The parent never merges: the operator does. A pull request opened on another phase's branch is retargeted to
`main` after that branch merges (close and reopen it to start CI). A's pull request carries the landing commit of this
plan when it has not reached `origin/main`.

**Merge order (the operator):** A; B; then C and E (any order); then D (after C) and F (after E).

**Files that meet only at merge** (D and E run side by side on separate branches; the second pull request resolves a
small conflict): `crates/ralphy-daemon/src/vault/cloud.rs` (the `mod` lines), `crates/ralphy-daemon/src/vault/cloud/
tests.rs`, `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`, `crates/ralphy-daemon/ui-tests/index.mjs`,
`docs/DESIGN-SYSTEM.md`. C and D both add attention kinds (`attention.rs`, `wb-attention-kinds.ts`) but run in a chain.

**Left for a human after the program:** the two repository secrets `RALPHY_GDRIVE_CLIENT_ID` and
`RALPHY_GDRIVE_CLIENT_SECRET` before the release; brand verification #1332; the manual checks each phase lists under
`## End-to-end verification` (connect from a phone, a peer with the same account, the send after a change, a restore on
a second daemon, open and delete); then ADR-0103 moves to accepted in a docs change.

Gate warnings carried here: the program has more than 3 backlog items (it is already phased). In D and F two chained
stages sum to ~36k and ~44k tokens and the gate suggests merging them; each keeps its own outcome and gate (the daemon
side, then the ADE side), so a red stays small.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| A | `cloud-storage-1324-a.md` | #1326 | none |
| B | `cloud-storage-1324-b.md` | #1327 | A |
| C | `cloud-storage-1324-c.md` | #1328 | B |
| D | `cloud-storage-1324-d.md` | #1329 | C |
| E | `cloud-storage-1324-e.md` | #1330 | B |
| F | `cloud-storage-1324-f.md` | #1331 | E |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| A | `cloud-storage-1324-a.md` | 52f086b49 | closed — PR #1349, pass-with-fixes |
| B | `cloud-storage-1324-b.md` | c6628e722 | closed — PR #1364, pass-with-fixes |
| C | `cloud-storage-1324-c.md` | 108e31e08 | closed — PR #1365, pass-with-notes |
| D | `cloud-storage-1324-d.md` | 47af45fc7 | closed — PR #1368, pass-with-pending (N2) |
| E | `cloud-storage-1324-e.md` | 219ebff4c | closed — PR #1366, pass-with-fixes |
| F | `cloud-storage-1324-f.md` | 257497d7f | closed — PR #1369, pass-with-notes |

Left for a human: merge in order A #1349 → B #1364 → C #1365 and E #1366 → D #1368 (after C) and F #1369 (after E);
retarget each stacked PR to `main` after its base merges (close and reopen to start CI); D and E meet in a few files
and the second to merge resolves a small conflict. Before the release, add the repository secrets
`RALPHY_GDRIVE_CLIENT_ID` and `RALPHY_GDRIVE_CLIENT_SECRET`. Decide D's N2 (the repeated pick). Run the manual checks
each PR lists; brand verification #1332; then ADR-0103 moves to accepted in a docs change. The two
`tests::console_usage` tests fail in parallel workspace runs on every branch and pass alone (their file is unchanged
since main): a load-flaky pair to look at outside this program.
