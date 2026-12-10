# Agent worktrees (epic #1184) and the vault (epic #1004) - Staged Program

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py --program -->

## Execution model (READ FIRST)
This plan is a program: one entry point over phase plans. Each phase plan is a staged plan of
its own, with its stages, gate, briefs and run log. One parent runs the whole program from this
file; whoever called it runs nothing else.

0. **Program gate** (mandatory, before any phase starts). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/worktrees-vault-1184-1004.md
   ```
   (Use `python` where `python3` is absent.) It checks this file, the phase graph, and every
   phase plan's own gate, then prints each phase's stage index. Non-zero: abort and surface it.
1. **Read** this file in one read. A phase plan is read down to its `## Stages` when its phase
   starts, as its own `## Execution model` step 1 says.
   **Program run log:** `docs/plans/logs/worktrees-vault-1184-1004-run.md`. Append one line per phase event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/worktrees-vault-1184-1004.md <phase id> <event> "<detail>"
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
The operator asked on 2026-12-09: "implement epic #1184 and epic #1004". Two independent epics, eleven pull requests.
Issues read on 2026-12-09 at d621b1cf (since merged into `main` as #1241).

- **Epic #1184, agent worktrees** — ADR-0100 (proposed). Agent trees stay inside the project; Ralphy records who
  made each tree and collects the finished ones; the ADE lists and cleans them.
- **Epic #1004, the vault** — PRD #997, ADR-0092 (proposed, D1–D16 of 2026-11-25). One age-encrypted
  `.ralphy.vault` per checkout, with entries, versions, secrets and a `ralphy vault` CLI. No vault code exists.

Why phases: each sub-issue is its own pull request with its own changelog fragment and review. One prefactor phase
comes first:

- **P0** (prefactor, no issue) — `dispatch.rs` (498 lines) holds the verb registry every phase but W1/W2 grows, and
  `wb-attention.ts` the attention kinds three phases grow. P0 moves both to their own modules once, so parallel
  phases do not each split them. One stage.
- **W1** (#1185) — the inventory, the origin record, the one safe removal, the collector, `ralphy worktree gc`, the
  setting `worktree.allow_outside`. Four stages. W2 and W3 build on it.
- **W2** (#1186) — the end-of-item check of a queue run, the guard by subcommand (and Codex's JSON answer), the
  Codex, OpenCode and Copilot prevention. Three stages.
- **W3** (#1187) — consoles record their trees (CLI verbs the daemon spawns), the collector at console end and daemon
  start, attention notices, the `⋯` menu and the Worktrees modal, the setting in the repo settings. Three stages.
- **V1** (#998, HITL) — the `age` dependency, the file format, the key store, the create and open verbs with the
  vault's access rule, the FILES-bar button and modal. Three stages.
- **V2** (#999) — the model of entries and limits, capture, the git warnings, Add to vault and the entry list.
- **V3** (#1000) — read, restore, the merge-conflict choice, and their UI. **V4** (#1001) — vault secrets.
- **V5** (#1002) — the 14-day password check and the password change. **V6** (#1003) — files outside the checkout.
- **V7** (#1045) — the bearer scope, the record of uses, `ralphy vault` and the masking of `run`.

Decisions recorded for the whole program (each phase's Context has its own):
- **The daemon cannot import `ralphy-core` and runs no git.** The console side of ADR-0100 D5 is therefore a pair of
  CLI verbs the daemon spawns (W3), and the vault lives in `ralphy-daemon/src/vault/`, not in core as the PRD says
  (V1 writes an ADR-0092 amendment).
- **ADR-0092 D10 cannot be built as written:** the daemon has one bearer (its token, held by the CLI and by a peer's
  main daemon alike), the console token is not built, and the events token never reaches the daemon. V1 builds the
  rule the daemon can enforce (operator session versus bearer, no relay to a peer, password verbs only on a loopback
  or https request) and records it as an amendment.
- **New dependency `age` 0.13** (MIT OR Apache-2.0), in `ralphy-daemon` only. V1's first stage runs `cargo deny`; a new
  duplicate version or license stops the vault track for the operator's decision (ADR-0072 D12).
- **HITL of #998:** the operator reviews the dependency and the design entries in V1's pull request (the run does not
  pause), then checks create and open on his own daemon after the merge.
- **Vendor CLIs are not run live** (no authorization for bypass flags in this plan): W2 proves each vendor's
  prevention with unit tests; the issue's live probe on the lab repo, the OpenCode `bash`/`shell` key, and the Cursor
  probe are the operator's after the merge.
- **Icons:** the project menu uses Lucide `ellipsis`, not `bi-three-dots` (the design system: a new icon is Lucide).

**Phase trees and branches.** Each phase runs in its own worktree under the Worktree root, on its own branch:
`git worktree add <root>/<phase slug> -b <branch name> <base>`, made by the parent when the phase starts; the plans are
tracked, so every tree has them. Bases: P0 from local `main` at the landing commit (see below); W1 and V1 from
P0's tip; W2 and W3 from W1's tip; V2 and V5 from V1's tip; V3 and V4 from V2's tip; V6 from V3's tip; V7 from V4's
tip. Branches: P0 `refactor/verb-registry-room`, W1 `feat/1185-agent-worktree-inventory`, W2
`feat/1186-worktree-guard`, W3 `feat/1187-worktrees-modal`, V1 `feat/998-vault-create-open`, V2
`feat/999-vault-entries`, V3 `feat/1000-vault-restore`, V4 `feat/1001-vault-secrets`, V5 `feat/1002-vault-password`,
V6 `feat/1003-vault-outside-files`, V7 `feat/1045-vault-cli`.

**The landing commit** is on local `main`. During planning, `fix/menu-digit-empty-projects` merged as #1241 and the
checkout moved to `main`, where another session had committed two plan-docs commits (ffb0e0bd, dba07d58); local
`main` is then ahead of `origin/main` by those two and this landing. P0's tree starts there: `git worktree add
<root>/worktrees-vault-1184-1004-p0 -b refactor/verb-registry-room main`, so every phase tree has the plans. P0's
pull request carries the plan-docs commits that have not reached `origin/main` when it opens; the parent names them in
its body and changes nothing else about them.

**Push and pull requests.** The parent pushes each phase branch when the phase closes and opens its pull request
(`gh pr create`, base = the branch it started from, `main` for P0), with the phase's changelog and its manual checks in
the body. The parent never merges: the operator does. A pull request opened on another phase's branch is retargeted
to `main` after that branch merges (close and reopen it to start CI).

**Merge order (the operator):** P0; then W1 and V1 (any order); then W2, W3, V2, V5; then V3, V4; then V6, V7.

**Files that meet only at merge** (separate branches; the second pull request resolves a small conflict):
`crates/ralphy-daemon/src/dispatch/verb.rs` and `dispatch/tests.rs` (W3, V1–V7), `crates/ralphy-daemon/src/attention.rs`
and `assets/ui/wb-attention-kinds.ts` (W3, V2, V5), `crates/ralphy-daemon/src/serve.rs` (W3, V2), `src/lib.rs` (W3,
V1), `crates/ralphy-daemon/src/vault/verbs.rs`, `vault.rs`, `vault/tests.rs` and `assets/ui/wb-vault-dialog.part.html`
(V3, V4, V5, V6 beside each other), `vault/keystore.rs` (V3, V5), `docs/vault.md` (V5, V7),
`crates/ralphy-git-read/src/lib.rs` (V2 → V3, chained), `crates/ralphy-daemon/ui-tests/index.mjs` (every ADE stage).

**Left for a human after the program:** the manual checks each phase lists under `## End-to-end verification`; the
live probes of W2; the browser check of the whole vault (the epic's "create, add, capture, view, restore and copy");
`ralphy vault run` in a real agent console; then ADR-0100 and ADR-0092 move to accepted in a docs change.

Gate warnings carried here: the program has more than 3 backlog items (it is already phased). In W1, V2, V4, V5
and V6 two chained stages sum to 27k–42k tokens and the gate suggests merging them; each keeps its own outcome and
its own gate (a refactor, then a feature; a model, then its capture; the daemon side, then its ADE side), so a red
stays small. V5 as a whole is about 27k tokens, under one session; it stays a phase because #1002 is its own pull
request with its own review.

## Phases
| Phase | Plan | Items | Depends on |
|---|---|---|---|
| P0 | `worktrees-vault-1184-1004-p0.md` | prefactor (#1187, #998–#1003, #1045) | none |
| W1 | `worktrees-vault-1184-1004-w1.md` | #1185 | P0 |
| W2 | `worktrees-vault-1184-1004-w2.md` | #1186 | W1 |
| W3 | `worktrees-vault-1184-1004-w3.md` | #1187 | W1 |
| V1 | `worktrees-vault-1184-1004-v1.md` | #998 | P0 |
| V2 | `worktrees-vault-1184-1004-v2.md` | #999 | V1 |
| V3 | `worktrees-vault-1184-1004-v3.md` | #1000 | V2 |
| V4 | `worktrees-vault-1184-1004-v4.md` | #1001 | V2 |
| V5 | `worktrees-vault-1184-1004-v5.md` | #1002 | V1 |
| V6 | `worktrees-vault-1184-1004-v6.md` | #1003 | V3 |
| V7 | `worktrees-vault-1184-1004-v7.md` | #1045 | V4 |

## Program summary (parent fills after the last phase)
| Phase | Plan | Closing commit | Status |
|---|---|---|---|
| P0 | `worktrees-vault-1184-1004-p0.md` | 0894502a | green, PR #1249 merged |
| W1 | `worktrees-vault-1184-1004-w1.md` | 764dbe7a | green, PR #1250 merged |
| W2 | `worktrees-vault-1184-1004-w2.md` | aa2da6c5 | green, PR #1253 merged |
| W3 | `worktrees-vault-1184-1004-w3.md` | 3ac52971 | green, PR #1254 merged |
| V1 | `worktrees-vault-1184-1004-v1.md` | def29ad8 | green, PR #1251 merged |
| V2 | `worktrees-vault-1184-1004-v2.md` | e20eb5a9 | green, PR #1257 merged |
| V3 | `worktrees-vault-1184-1004-v3.md` | e3079b97 | green, PR #1273 merged |
| V4 | `worktrees-vault-1184-1004-v4.md` | 8905bce6 | green, PR #1272 merged |
| V5 | `worktrees-vault-1184-1004-v5.md` | 29f65ea1 | green, PR #1255 merged |
| V6 | `worktrees-vault-1184-1004-v6.md` | c697950b | green, PR #1275 merged |
| V7 | `worktrees-vault-1184-1004-v7.md` | 54a27d91 | green, PR #1274 merged |

Every phase is closed green, with its reviewer gate passed. Every pull request merged on 2026-12-10 in the order
below; each was brought up to date with `main` and passed CI before its merge.

Merge order (each PR is based on the branch of the phase it depends on; after its base merges, retarget it to
`main`, then close and reopen it to start CI):
1. #1249 P0.
2. Worktrees: #1250 W1, then #1253 W2 and #1254 W3 in any order.
3. Vault: #1251 V1; then #1257 V2 and #1255 V5; then #1273 V3 and #1272 V4; then #1275 V6 (after V3) and #1274 V7
   (after V4).

Merge conflicts to expect:
- `vault/access.rs` `carries_hidden_value`, `wording.rs` and `assets/wording/daemon.json`: V3, V4 and V7 each add
  verbs under `vault-secret-in-clear` (Read, Restore; Reveal, SecretSave; Env, Set). Keep the union, with one wording
  entry (the same text on every branch).
- `vault/capture.rs`: V6 moves the vault-file write to `capture/vault_file.rs`, V7 to `capture/replace.rs`; both add
  the same Windows rename retry. Keep one file, one retry, and V7's Windows test that holds the file open.
- `verbs/open.rs`: V2 and V5.
- `assets/ui/globals.d.ts` is near 494 lines on several branches; the merge may pass the 500-line limit and need a
  split.

Decisions of the operator (2026-12-10) on the open items:
- `dir.list` lists files only for the operator; a bearer gets folders only (#1275, d6debb01).
- `runHostVerb` no longer shows a started process as failed (#1254, 572ca67c).
- The lock between a password change and a vault write: #1276, done in #1255 (`capture::rewrite`).
- "Add to .gitignore" offers to stop tracking a tracked file: #1277.
- Small limits of outside files and `vault run`, and a `vault-step-failed` flake still seen under load: #1278.
- D16 is an accepted limit; `docs/vault.md` says how to get the vault file back from git (#1274, cbfa4621).
- The release workflow on `feat/1000-vault-restore` runs before the tag.
- The manual checks, the live probes and the ADR moves are a checklist on #1184 and on #1004.
