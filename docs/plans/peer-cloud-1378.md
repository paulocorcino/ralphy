# Peer cloud copies: a main daemon sends for a peer with no connection (PRD #1378) - Staged Execution Plan

<!-- scaffolded 2026-12-14 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/peer-cloud-1378.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/peer-cloud-1378-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/peer-cloud-1378.md <N> <event> "<detail>"
   ```
   Events: `queued` (ready, waiting for a free slot), `launched` (tree, branch,
   brief path, and the executor's handle for the subagent — its id or output
   file), `returned`, `verifying` (integration gates started), `integrated`
   (SHA, once every gate is green), `red`, `stalled` (launched, then silent past
   the window), `retry`, `halted`. After a compaction, a resume, or any doubt
   about what is in flight, read the run log and `git worktree list` before
   the next action; a conversation summary is not a source.
2. Make the run tree first (`## Global conventions` § Worktree setup): it is the main working
   tree of this run. Run Stage 0 (Pre-flight) yourself there. A red baseline aborts.
3. **Launch the frontier.** A stage is *ready* when every stage its
   `Depends on:` names is integrated green. Launch ready stages longest
   `chain` first (the gate's stage index), then in plan order, up to
   `Concurrency` in flight, each as a fresh subagent (`## Executor adapter`);
   log `launched`, or `queued` when no slot is free:
   - prompt: the one line printed by
     `python3 -B docs/plans/_verify.py brief docs/plans/peer-cloud-1378.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/peer-cloud-1378-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/peer-cloud-1378/stage-N` when you create it; whatever name the
     executor's isolation option reports otherwise — record it), under
     `## Execution policy` § Worktree root. Run `## Global conventions`
     § Worktree setup there first, and write the brief with
     `--workdir <worktree path>`.
   Before the first isolated launch, add a Worktree root inside the repo to
   `.git/info/exclude` unless `.gitignore` already ignores it, so the
   clean-tree checks keep meaning something. Two ready stages never share a
   file: the gate turns a shared file into a dependency.
4. On each return, **integrate**, one stage at a time, in plan order among
   the returned stages:
   - isolated: `git cherry-pick <stage SHA>` onto the main working tree. A
     conflict is a scope violation: `git cherry-pick --abort`.
   - log `verifying` and verify **by tree**: evidence holds for the tree it
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/peer-cloud-1378.md <N>`:
     - `fresh` — the stage's verify script passed on this very tree; its
       stamp is your evidence. Read its check lines.
     - `stale` — the tree changed or no stamp exists: run the stage's verify
       script yourself. Its Stage gates catch two stages that break each other.
     The bar holds: the test count is at least the previous integration's, and
     every limit and ratchet is where the plan set it. A drop or a raise is a
     ruling — yours, with its cause in the run log — never the stage's.
   - **scope:** a *consequence* the report lists under `Deviations` is
     accepted as listed. A STOP for a design choice outside the list is yours
     to rule from the plan's Context, doors and the code: add the file to the
     stage's `Files:`, log the ruling, and relaunch from the current `HEAD`
     (log `retry`; a ruled relaunch counts no retry). Only **human stakes**
     (`## Execution policy`) go to a person.
   - a **pilot** (`## Procedures` names its first stage): before launching the
     stages that depend on it, fold what it learned into the recipe and the
     gates — the later stages read the corrected recipe in their briefs.
   - red after the stage reported green: `git reset --keep HEAD~1` drops the
     pick, then the retry rule applies, from the current `HEAD`.
   - green: log `integrated`, copy `docs/plans/logs/` (and the stage report,
     when the report policy is `gitignored`) from the worktree into the main
     tree, then delete `<dir>/target/` (about 30 GB each; the disk holds
     few of them), then `git worktree remove --force <dir>` and
     `git branch -D <stage branch>` (`-d` refuses: the cherry-picked commit
     has a different SHA).
   - **stalled:** a stage is running only while its handle (transcript or
     output file) or its tree (`git log`, `git status`) changed within the
     `Stall window`; check both. While waiting, keep a wake-up armed — a timer
     past the window (`sleep 1200` or the executor's), re-armed at each wake —
     and stop it once nothing is in flight. Past the window with no return:
     log `stalled` with the tree's new commits and `git diff --stat`, stop the
     subagent if the executor can, and treat the stage as red. The retry
     starts from the stalled tip when its commits pass the stage's gates, else
     from the current `HEAD`, and carries the partial report and the diff stat
     as `Tried and abandoned`.
5. Green -> Mode handling:
   - autonomous: recompute the ready stages and launch them (step 3).
   - semi-autonomous: Concurrency is 1. Post the post-stage summary +
     `Resume? [y / edit / abort]` and wait: `y` launches the next ready stage;
     `edit` lets the user adjust its block, then `y`; `abort` stops with the
     committed work kept.
   Red -> log `red` and apply the `## Execution policy` retry rule (log
   `retry` per relaunch, `halted` when a person is needed). A red stage holds
   only its descendants through `Depends on:`; the others keep launching.
   **Executor failure** — the executor ended the subagent (usage or rate
   limit, crash, lost connection), not its work: log `stalled` with the
   error, wait for the reset on a timer, and relaunch the same brief from its
   tree's tip. It is not red and counts no retry.
   **The parent's turn ends at two points only:** the run complete, or halted
   on human stakes. Every other wait is a timer or a completion notification.
6. After the final stage, stop any armed wake-up and run `## End-to-end
   verification` once at the final `HEAD`: the Final gates, then
   `python3 -B docs/plans/_verify.py verify-all docs/plans/peer-cloud-1378.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close peer-cloud-1378 with end-to-end summary`, so the tree ends clean.
   Then list the externally-blocked items with reopen criteria and, under
   `stash-authorized`, name the stash ref to `git stash pop`.
7. **Deliver:** push `feat/1378-peer-cloud-copies` and open its one pull request to `main`
   (`gh pr create` after `unset GH_TOKEN` in Bash), whose body closes #1379, #1380, #1381, #1382 and
   #1383 (one `Closes #N` line each) and lists the manual checks of `## End-to-end verification`.
   The parent never merges: the operator does. Then delete the run tree's `target/` (about 30 GB).

The parent alone launches, integrates, verifies, runs the reviewer gate and
writes the summary, and alone writes to the main working tree while isolated
stages run.

Resuming after a red stage or a lost session: read the run log first.
Integrated stages stay integrated; a stage fixed by hand makes its dependents
ready unchanged. Remove the leftover worktrees and branches of unintegrated
stages (`git worktree list`) before relaunching.

### Resource selection vocabulary

The executor maps each stage's `Tier:` (cognitive load) and `Effort:`
(reasoning budget) to the cheapest model and reasoning setting in its own
lineup that meets both; a retry keeps it. The plan names tiers; models are
the executor's.
- Tier: `mechanical` (literal edits from a list) · `standard` (typical coding
  inside the file list) · `judgment` (scope calls, non-obvious refactors) ·
  `critical` (security, public contract, migration, irreversible change).
- Effort: `minimal` (no extended reasoning) · `standard` · `extended` (the
  executor's maximum).
- Roles: parent `standard / standard`; Stage 0 `mechanical / minimal`;
  reviewer `critical / extended`.

## Execution policy (fixed defaults unless user overrode)
- Mode: autonomous
- Concurrency: 3 — at most 3 ready stages in flight; a stage alone in flight runs in place, the
  others each in an isolated worktree. Integration stays one stage at a time.
- Worktree root: `C:/Dev/ralphy/.claude/worktrees/` — the repo already keeps its worktrees there
  (`git worktree list`), and `.git/info/exclude` ignores `**/.claude/worktrees/`
- Commit authorization: per-stage-direct (an isolated stage commits on its worktree branch; the
  parent cherry-picks it)
- On red: auto-retry-up-to-2 — each retry carries the failure excerpt and the `Tried and abandoned`
  list, keeps the file list and the Tier, and starts from the current `HEAD` (an isolated one in a
  fresh worktree). Hook rejections, test-weakening and hook bypasses halt. A scope STOP is ruled by
  the parent (step 4). A `mechanical` stage red twice was misclassified: halt and replan. On
  exhaustion the red stage's descendants wait; the rest run on, and the halt surfaces once nothing
  else can.
- Stall window: 20 min, longer than any single foreground command (`## Execution model` step 4).
- Working-tree policy: clean-required (`## Stage 0`).
- Reviewer: deep  # one reviewer at the end, by the operator's request; auth and peer contract
- Human stakes — the only reasons execution halts for a person: a regression for someone who depends
  on today's behaviour; loss or corruption of data; a high-risk or irreversible change (security,
  public contract, migration); context nothing in the repo or plan provides. A halt also follows a
  hook bypass, a dirty tree mid-run, retry exhaustion once nothing else can run, and a reviewer
  `fail`/`blocked` after the fix round. Everything else the parent decides, logs, and continues.
- On a halt: launch nothing new, let the stages in flight return and integrate, then send a push
  notification (Claude Code: `PushNotification`; else the executor's equivalent), `"Plan <slug>:
  <reason> — see <report-or-file path>"` under ~120 chars, and end the final message with it inside
  a `<<HUMAN_REQUIRED>>` ... `<<END>>` block for the caller. `pass-with-notes` and
  `pass-with-pending` are no halt: the run completes with its closing commit, and the notes and
  `human-required` items travel in the final message, each with your recommendation. Notifications
  go out on halts only.

## Plan landing commit
The planner lands this plan before Phase 2 in one commit,
`chore(plans): land peer-cloud-1378 staged plan + verify scripts`: the plan, `_verify.py`,
`_report-template.md`, every verify script, and `.gitignore` rules for `docs/plans/logs/`
and `docs/plans/__pycache__/`.
When `git log` lacks it, make it before Stage 0.

## Executor adapter

Each stage runs in a fresh context window via whatever delegated-agent
mechanism the executor provides. Claude Code: `Agent` tool with
`subagent_type: general-purpose`; an isolated stage runs in the background —
launch every ready stage in one message so they run concurrently. When the
Worktree root is `.claude/worktrees/`, where `isolation: "worktree"` places its
trees, add that option and take the path and branch from the tool's result;
under any other root, create the tree as below and launch without it. Codex /
others: the equivalent fresh-window mechanism (Codex: `spawn_agent`, then `wait_agent` until the stage
returns — a turn that ends while a stage runs ends a headless run) plus
`git worktree add <Worktree root>/<slug>-s<N> -b staged/<slug>/stage-N HEAD`. Record the worktree
path, branch, and the subagent's handle (Claude Code: the agent id and its
output file) in the run log at launch. An executor without
background delegation or without worktrees runs at Concurrency 1: in place,
one stage at a time, inline in a clean session if no delegate mechanism
exists.

**The parent's own context:** the parent holds the run for hours of background
stages. Where the executor compacts an idle conversation on its own, turn that
off for the run (Claude Code: `"idleCompaction": false` in `settings.json`).
After any compaction, the run log comes before the next action
(`## Execution model` step 1).

**Mapping for Claude Code** (pass as `model` argument to the `Agent` tool):

| Tier / Effort | `model` |
|---|---|
| mechanical / minimal | `haiku` |
| mechanical / standard | `haiku` |
| standard / minimal | `sonnet` |
| standard / standard | `sonnet` |
| standard / extended | `sonnet` or `opus` |
| judgment / standard | `opus` |
| judgment / extended | `opus` |
| critical / * | `opus` |

Pass `model` on every launch: an omitted one inherits the parent's model,
and every stage silently runs on it.

**Any other executor:** the same shape over its own lineup — `mechanical` on
its smallest model, `standard` on its middle one, `judgment` and `critical` on
its largest; `Effort` maps to its reasoning-effort setting where it has one.
An executor with a single model runs every stage on it and says so in the run
log at the first launch.


## Hand-off conventions (apply to every stage)

**Your ground:** your working tree (the worktree, when the prompt names a
`Working directory:`; the main tree is the parent's while stages run in
parallel), your file list, and one local commit once every verification
passes. The parent pushes, provisions the machine (toolchains, global
config, services) and owns everything else. Hard lines; when crossing one
looks like the only way forward, that is a STOP:
- Gates and hooks run in full: never `--no-verify` or a bypass.
- The `**Checks:**` are the bar, fixed for the stage: an assertion, a test or
  a limit (a ratchet's max, an allowed count) never weakens, skips or rises
  to turn a gate green. A check or test that is genuinely wrong is a STOP;
  a comment justifying a workaround is that STOP, written in the wrong place.
- No nested subagents; pre-existing unrelated edits stay as they are.
- A tool call a permission check denies: stop that line of work and report
  the exact call and why.

**Checks and proofs:**
- Write each new proof from its check, never from the implementation, and
  watch it fail for the right reason (red) before implementing.
- A proof counts once its named test appears in the runner output as run and
  passed; a green suite proves no single check.
- Your verify script is the stage's one verification command: iterate with
  the narrowest proof, then run the script once, after the commit, and again
  only after the code changes. Its stamp is what the parent reads.
- Wait for a long command in one foreground run whose timeout covers it, or
  on its completion notification: a record silent past the stall window
  (20 min) reads as a dead stage.

**Scope:** your file list is the design boundary. A change outside it with no
design choice is a **consequence** — formatting or line endings a gate
demands, a call site the symbol grep finds, a listed file's test module, a
file the build regenerates: make it, and list each file with its cause under
`Deviations` (the verify script's scope check reads that list). A change
outside the list that needs a design choice is a STOP: return the file and
the choice. A pre-existing failure unrelated to the stage is a STOP too.
Improvements you notice go under `Noticed, not touched`.

**Doors found mid-stage:** a hard-to-reverse choice `## One-way doors` does
not cover is yours: record it under `Decisions` (literal shape, alternative
rejected, the property that disqualified it) **before** the code that closes
it. Contradicting a door the plan fixed is a STOP.

**Failure protocol:** a gate red inside your scope: fix within scope and
re-run. A STOP: return to the parent with the reason. After a compaction:
re-read your stage block and `git diff` before continuing.

**Return to parent:**
- Per-file summary with actual grep-found locations.
- Check results: check id -> proof run -> pass/fail.
- Verify script result: `N/M checks passed` and its stamp path.
- Commit SHA + subject.
- Deviations from the plan, if any.
- Tried and abandoned: approaches discarded and why (mandatory on a red
  return — the parent passes it into the retry so the next attempt starts
  past the dead ends).
- Path to the post-stage report written to disk.
- Every background command you started has ended before you return.

## Context
PRD #1378 (a main daemon sends cloud copies for a peer with no connection) and its five slices #1379–#1383, read on
2026-12-14 at `origin/main` 62797ce16. The decisions are on `main` (PR #1376): ADR-0103 amendment "2026-12-14 — the main
daemon sends for a peer with no connection", ADR-0072 amendment "2026-12-14 — D8: a main daemon sends for a peer", and
**Main daemon** in `CONTEXT.md`. They are settled; this plan does not reopen them.

**Shape, and why.** The plan landed first as a program of five phases (A–E, twelve stages, five reviewers, five pull
requests; commit de51496c3). The operator asked on 2026-12-14: "Reduce phases and stages, I want one reviewer at the
end, I need the plan to be more agile." So it is now one plan of five stages on one branch, `feat/1378-peer-cloud-copies`,
delivered as one pull request that closes #1379–#1383, with one deep reviewer at the end. The investigation, the checks,
the known traps, the one-way doors and the decisions of the phase plans stay; only the shape changed:
- Stage 1 = old A1 + A2 (the core send over bytes, the peer routes for vaults, bytes and result).
- Stage 2 = old A3 + B1 + B2 (the main daemon's sender on the shared `PeerPollers`, and the cloud claim on both sides).
- Stage 3 = old D1 + D2, daemon side only (`pending_since`, `cloud-no-sender` after 24 h, the send of a change that
  waited, a vault created later).
- Stage 4 = old E1 + E2, daemon side only (the peer write routes, `peer_write_refusal`, the relay, the target list).
- Stage 5 = old C + D3 + E3: every ADE change, plus the daemon side of old C (the peer rows of `GET /api/cloud-storage`
  and the relayed switch), because that reply and its page change in one commit (the ui-tests read its golden fixture).
- The graph: 1 → 2 → {3, 4} → 5. Stages 3 and 4 run side by side after Stage 2 (widest wave 2).
- Checks merged from the old stages and renumbered per stage. Dropped: the grep that the claim lives in the sender
  module (old B C2.4, a seam between two old stages), and the four per-stage changelog checks (one fragment and one check
  now, in Stage 5).

Changes to the old plan forced by the new graph or found in this revision (each also in its stage block):
- **Every `VaultSpace` is built in `vault/cloud/state.rs`** (Stage 1): `install::record_version` and the main
  daemon's result record through one `record_sent` there, which also writes `sent_hash`. So Stage 3 adds
  `pending_since` and its clear in `state.rs` only, never in `install.rs`, which Stage 4 cuts — that is what lets
  Stages 3 and 4 run side by side. Behavior is the old plan's: an install and a recorded result clear the pending change
  when the hash they name is the file's hash now.
- **The `cloud-no-sender` request comes through `send_problems`** (Stage 3): a new `Problem::NoSender`, read from the
  state file, so `send_problems` takes the store path (`send_problems(store)`; the callers are `attention/tick.rs` and two
  test files). So Stage 3 does not touch `vault.rs`, which Stage 4 edits. The old plan had a separate re-export.
- **`attention/telegram.rs` matches `Kind` exhaustively** (two matches): Stage 3 lists it. A `cloud-no-sender` request
  sends no Telegram message, as the other cloud kinds.
- **The ADE registers a component in `assets/ui/main.ts`** (`Alpine.data`), not in `wb-settings.ts` as the old plan
  guessed: Stage 5 lists `main.ts`.
- **One changelog fragment**, `changelog.d/1378.md`, `kind: feature`, written in Stage 5 (AGENTS.md: one fragment per
  pull request), in place of the five per-phase fragments.
- Stage 2 is over the ~60k target (~62k): its rationale says why it stays one stage.

Facts read by the planner on 2026-12-14 (each stage block names the code it reads): `vault/cloud.rs` (465 lines)
`send` reads the local checkout, writes the version and records to the local `cloud-vaults.json`, then
`history::after_send` notes a conflict for this daemon and deletes past the newest 5. A version 1 vault gets its vault
id only through `capture::rewrite`, which needs it open. `vault/cloud/schedule.rs` runs whenever the build has a
provider, connected or not, so today a peer with an adapter and no connection records a failed send after each change.
`PeerPollers` (`routes/ws_tree/peer_pollers.rs`) is shared through `RouterShared::peer_pollers`; the root rel of a
primary checkout is `""`, of an agent worktree `.ralphy/worktrees/<name>`. The Telegram claim is
`peer/telegram_claim.rs` (`claim_once`, `run`, every `EVERY` = 60 s, `Claimed::{Taken, OldPeer, Refused}`) and
`routes/api_telegram.rs` (`claim_route`, `is_machine_bearer`); the claim itself is `telegram_state::Claim` (`take`,
`holder(now)`), `SharedClaim`, `CLAIM_HOLDS` (3 min) and `holder_at`, in `telegram_state.rs` (474 lines). The
attention requests of the vault space come from `attention/cloud.rs` and the `Kind` enum of `attention.rs` (399 lines).
`POST /api/cloud-storage/install` and `restore-entry` (`routes/api_cloud_storage/restore.rs`) refuse a bearer and write
into a registered checkout of this daemon (`vault/cloud/install.rs`: dated `.ralphy.vault.bak-<utc>` backup, a replace
only while the vault still holds the backed-up bytes, `forget_identity`, `record_version`; `vault/cloud/opened.rs`:
`OpenedCopies::restore_entry`). A relayed vault verb on a peer is `VaultCaller::Relay { granted }`; the main daemon keeps
a relay grant per peer checkout (`vault/kept.rs`, `Kept::token(&PeerCheckout)`) and sends it in `x-ralphy-vault-grant`.
`/api/peer/command` reads at most about 5.4 MB, below a 20 MiB vault. `GET /api/cloud-storage` answers `{local, peers:
[{daemon_id, name, connection}]}`; the Settings page is `assets/ui/wb-cloud-storage.ts` with its markup in
`wb-settings-dialog.part.html`; the Restore dialog is `assets/ui/wb-cloud-restore.ts`.

Decisions (from the phase plans; they stand):
- **The core send takes bytes.** `vault/cloud/version.rs` (from the split of `cloud.rs`) holds `Label` and a core
  `send_bytes(storage, id, bytes, &label, parent) -> Result<String, StorageError>` that writes `meta.json` when it is
  missing, the version, and runs the rotation of 5; it records nothing. The local `send` is built on it and keeps its
  behavior (its state file writes and the conflict note).
- **A peer vault notes no conflict on the main daemon.** `history::after_send` is cut into the rotation (every send)
  and the conflict note (a local send only). The rotation never deletes a head, so no version is lost; a conflict in the
  cloud copy of a peer vault is not shown (PRD out of scope; a follow-up issue may add it).
- **A daemon with no connection of its own does not send after a change.** The scheduler sends only when
  `storage.status()` answers `Ok(Connection::Connected { .. })`; with `Ok` of any other state it sends nothing and
  records nothing (Stage 3 adds `pending_since` there). An `Err` of `status` still runs the send, so a provider failure
  is recorded as before. "Send now" is not changed.
- **The automatic calls are routes under `/api/cloud-storage/main`** on the peer (as `/api/telegram/main` is the
  Telegram claim), JSON with golden fixtures, taking only a machine bearer (`is_machine_bearer`, made `pub(crate)`).
  Vault bytes travel in base64 in JSON with their own body cap; `/api/peer/command` is not used and its cap not raised.
- **No raise of the peer protocol** (`PEER_PROTOCOL_VERSION` stays 7): every new route is new, an older peer answers
  404, and the main daemon shows it as "update this peer"; a new field in a page type the pin lists is optional.
- **A change is a new hash.** The vault list gives each vault's `size` and `hash` (SHA-256, lowercase hex). The sender
  keeps the last stamp it saw per vault; on a nudge of the root folder it reads the list again and starts the 60 s delay
  only for a vault whose stamp changed. The first stamp it sees is kept, not sent; Stage 3 sends a change that waited.
- **The peer keeps the hash of each recorded send** (`sent_hash` in its `cloud-vaults.json`); Stage 3 compares it.
- **`available` of the `cloud` object** of `vault.state` is true when this daemon has a storage provider or a main
  daemon recorded a send for this vault.
- **The sender reads the vault list at start and every 5 minutes** (`VAULT_LIST_EVERY`), and drops the watch of a peer
  whose switch went off, that got its own connection, or that left the peers folder.
- **One claim type for both claims.** `Claim`, `SharedClaim`, `CLAIM_HOLDS` and `holder_at` move to `src/main_claim.rs`
  and `telegram_state` re-exports them. `Claim` gains `try_take(main, at) -> Result<(), String>`: it takes the claim
  when nobody holds it at `at` or `main` holds it, else answers the holder. The Telegram route keeps `take`.
- **The cloud claim lives in memory** on the peer (`RouterShared::cloud_claim`), as the Telegram claim does.
- **`POST /api/cloud-storage/main {"daemon_id"}`**: 200 `{"held_by": "<id>"}` when taken or renewed; 409 `{"held_by":
  "<other id>"}` while another main holds it; 409 `{"reason": "own-connection"}` when the peer has its own connection;
  400 for an id that is not one; 403 for a caller that is not a machine bearer. An older peer answers 404.
- **The holder is checked on the peer too**: the bytes and the result routes take the main's id (`main` in the query
  and the body) and answer 409 to a main that does not hold the claim. The vault list gains `"main": "<holder id>"|null`.
- **The main side** claims each peer every 60 s inside the sender (`peer/cloud_sender/claim.rs`) and watches a peer only
  while its last claim was taken; a peer that answered 404 is kept as an older peer (Stage 5 shows it) and not watched.
- **`pending_since` is persisted** in the peer's `cloud-vaults.json` (RFC 3339, serde default). The scheduler of a
  daemon with no connection sets it when it fires, the vault space is on, the vault is not excluded, and the file's
  SHA-256 differs from `sent_hash`; an earlier `pending_since` is kept. A recorded send (a main daemon's result, or an
  install) clears it when the hash it names is the file's hash now.
- **The alert** is a new kind `CloudNoSender` (`cloud-no-sender`), not dismissable, raised for a vault whose
  `pending_since` is at least `PENDING_ALERT_AFTER` (24 h) before now, gone when `pending_since` is cleared; read from the
  state file, so it survives a restart. Its text says the vault waits to be sent and no daemon sends it.
- **A main daemon sends a change that waited.** The vault list carries `pending_since`; when the sender sees it on a
  vault it holds the claim for and no timer runs for that vault, it starts the 60 s delay as for a change.
- **Two peer write routes, not vault verbs**: `POST /api/cloud-storage/main/install {"repo", "version", "created",
  "bytes": "<base64>"}` (body cap `VAULT_LIMIT` in base64 + 64 KiB) and `POST /api/cloud-storage/main/restore-entry
  {"repo", "entry", "content": "<base64>", "overwrite"}` (body cap `ENTRY_LIMIT` in base64 + 8 KiB). Both take only a
  machine bearer and present the main's kept grant of that checkout.
- **The access rule is in `vault/access.rs`** (`peer_write_refusal`): an install over a vault that is there needs a
  relay grant of that checkout; an install into a checkout with no vault needs none, as `vault.create` needs none; a
  restored entry always needs a grant, and the request must be one that may carry a secret (`request_may_carry_a_secret`,
  ADR-0092 D10b). So a local process with the token alone never replaces a peer's vault and never writes an entry.
- **The targets are a daemon reply**: `GET /api/cloud-storage/targets` → `{"targets": [{"daemon_id": null|"<peer>",
  "host", "repo", "label"}]}`: the projects of this daemon, then those of each peer whose vault list says `own_connection`
  false. A target is a primary checkout. The main daemon downloads the version (`stat` for `created`, `get`) and posts
  it; for an entry it takes the content from its opened copy. Delete stays on the main daemon, unchanged.
- **A peer row of Settings is one of five states**, from that peer's vault list (`peer.cloud` in the reply): `served`
  (`vault_space`, the vaults), `own-connection`, `sent-by` (another main holds the claim; its name from this daemon's
  peers folder, else its id), `no-answer` (the call failed), `update` (the peer answered 404). The row text: served →
  the summary of its vaults (any `failed` → "Failed: <error>"; else any `pending` → "Pending"; else the newest send →
  "Sent at <time>"; no send → "No vault sent yet"); own-connection → "Uses its own Google Drive" (no switch); sent-by →
  "Sent by <daemon>"; no-answer → "Did not answer"; update → "Update this peer to send its vaults".
- **The switch of a peer** is `POST /api/cloud-storage/space {"vaults": bool, "daemon_id": "<peer>"}`: the main daemon
  sends `{"vaults"}` to the peer's own route with the peer token and answers what the peer answered.
- **The peer rows lose Connect and Disconnect.** The route relay of a connect or a disconnect to a peer
  (`api_cloud_storage/peer.rs`) stays: no page sends it, and its removal is a separate change.
- **The vault modal** shows "Pending since <time>" when `cloud.pending_since` is set.
- **Tests never reach Google**: `InMemory` or a failing test port, two in-process daemons on `127.0.0.1:0`.

**Left for a human after the run:** merging the one pull request; the manual checks of `## End-to-end verification`;
the follow-up issue on conflicts of peer vaults; brand verification #1332 stays outside this plan.

Gate notes: Stage 2 is ~62k tokens of reading (its Tier rationale says why it is one stage). The gate warns on five
backlog items in one plan and a parent's part of ~24k tokens (target ~20k, one read holds ~25k): both are the
operator's chosen shape, one plan and one pull request. Six files sit in three
stages or more and are marked `hotspot accepted` on one listing each (route table, re-exports, the vault list and its
fixture and pin test, `ui-tests/index.mjs`): each is a list one line per stage grows, all in a chain the graph already
orders. Sizing: the five stages sum to about 250k tokens of reading, well past one session, so staging stays.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.8 (a result for a vault id the checkout does not hold is 409, records nothing); C2.12 (a claim with an
  id that is not one is 400); C4.6 (install bytes that are not a vault are 422); C5.3 (a switch for an unknown peer is
  404); existing: `pending_since` is written only by the daemon itself, and names by `install::version_key`
- failure modes: C2.7 (a full quota is recorded on the peer with the local reason); C1.10 (a failed result raises the
  request on the peer); C2.19 (an older peer answers 404 and gets no send); C3.2, C3.3 (24 h with no sender raises a
  request, 23 h none); C4.11 (a peer that refuses passes its status on); C5.1 (`no-answer` and `update` rows)
- idempotency / retry: C2.2 (several nudges within the delay give one version); C2.9 (the holder renews with the same
  call); C3.1 (a second change keeps the first `pending_since`); existing: each install keeps a new dated backup
- authorization: C1.7 (a page session cannot call the routes for a main daemon); C1.6 (no bytes while the switch is
  off); C2.5 (a peer with its own connection is not watched); C2.11 (it refuses the claim); C2.13 (a page cannot
  claim); C4.3–C4.5 (the access rule of a peer write); C4.10 (a bearer on the main daemon cannot install on a peer);
  existing: `/api/cloud-storage` routes sit behind the auth layer, and the peer's own space route writes its switch
- concurrency / ordering: C2.2 (one timer per peer vault; one send at a time); C2.9, C2.14, C2.17 (one holder at a
  time; bytes only to the holder; one main sends); C3.4 (a result for an older hash keeps the change pending); existing:
  `capture::replace` replaces only while the vault holds the backed-up bytes
- data lifecycle: C1.9 (the result is the peer's state in its own `cloud-vaults.json`; the main keeps only the last
  stamp seen, in memory); C3.5 (a recorded send clears `pending_since` and the request); C4.1, C4.2 (the dated backup
  stays; the installed version is the next parent); existing: the claim is in memory, as the Telegram claim
- external-dependency failure: C2.7; C3.8 (a main daemon that was off sends the pending change when it comes back);
  existing: `install` maps `StorageError` to 502; a peer that does not answer is skipped until the next list read
- state transitions: C1.9, C2.6 (sent → next parent); C1.11 (no connection → no local send); C2.10, C2.18 (held → ended
  after 3 min → taken by another main); C3.1–C3.5 (changed → pending → alert → sent); C5.2 (switch off → on, on the peer)
- observability: C1.9 (the peer's vault modal state); C2.15 (the vault list names the holder); C5.4, C5.6, C5.7, C5.8
  (each Settings state, the modal line, the attention row, the target host); the sender logs a skipped peer at debug

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The routes for a main daemon** — `GET /api/cloud-storage/main/vaults` → `{"vault_space": bool, "own_connection":
  bool, "host": "<host>", "main": "<holder id>"|null, "vaults": [{"repo", "checkout": "<name>"|null, "rel", "folder",
  "remote"|null, "vault_id"|null, "size", "hash", "state": "none"|"sent"|"pending"|"failed", "sent_at"|null,
  "error"|null, "last_version"|null, "sent_hash"|null, "pending_since"|null}]}`; `GET /api/cloud-storage/main/vault?repo=
  <slug>[&checkout=<name>]&main=<id>` → `{"vault_id", "hash", "bytes": "<base64>"}`, 403 while the switch is off, 409
  with its own connection, for a closed version 1 vault, or to a main that does not hold the claim, 404 for no such
  vault; `POST /api/cloud-storage/main/result {"main", "repo", "checkout"?, "vault_id", "hash", "outcome": "sent"|
  "failed"|"quota-full", "version"?, "at", "error"?}`. Other daemons of later versions read these shapes: a new field is
  optional. Rejected: relaying through `/api/peer/command` — its body cap (about 5.4 MB) is below a 20 MiB vault.
  (`main` comes in Stage 2 and `pending_since` in Stage 3; all ship in one pull request.)
- **`POST /api/cloud-storage/main`** — the cloud claim, shape in `## Context`; golden fixture `api-cloud-storage-main`.
  Rejected: reusing `POST /api/telegram/main` — a peer may send Telegram by itself and still use a main daemon for cloud
  copies, so the two claims are separate facts.
- **`cloud-vaults.json` gains `sent_hash` and `pending_since`** per vault (serde default, absent = none). Rejected:
  comparing or computing from modification times — a restore or a checkout of git changes them without changing the
  vault.
- **The label host of a peer vault is the peer's host name** (`host` of the vault list, `vault::host_name()` on the
  peer), so a version name is `<utc>-<peer host>-<random>.vault`, as if the peer had sent it.
- **The attention kind `cloud-no-sender`** — serialized kebab-case like every kind; the page matches it exhaustively.
  **`PENDING_ALERT_AFTER: Duration = Duration::from_hours(24)`** — one constant, so a night with the main daemon off is
  no alert.
- **`POST /api/cloud-storage/main/install` and `POST /api/cloud-storage/main/restore-entry`** on the peer — shapes in
  `## Context`, golden fixtures `api-cloud-storage-main-install` and `api-cloud-storage-main-restore-entry`. Rejected: a
  vault verb on `/api/peer/command` — its body cap is below a 20 MiB vault, and raising it for every peer command widens
  ADR-0072 D11 for all of them.
- **The access rule of a peer write** — `peer_write_refusal(write: PeerWrite { Install { vault_there }, RestoreEntry },
  granted, secret_ok) -> Option<DaemonFailure>` in `vault/access.rs`, matched exhaustively. Rejected: a grant for every
  install — a lost vault has no vault to open, so no grant can exist.
- **`GET /api/cloud-storage/targets`** — shape in `## Context`, fixture `api-cloud-storage-targets`; `daemon_id` on the
  bodies of `install` and `restore-entry` (absent: this daemon).
- **The peer rows of `GET /api/cloud-storage`** — `{"daemon_id", "name", "cloud": {"state": "served", "vault_space":
  bool, "vaults": [{"folder", "state", "sent_at", "error"}]} | {"state": "own-connection"} | {"state": "sent-by",
  "main": "<name>"} | {"state": "no-answer"} | {"state": "update"}}`; the per-peer `connection` field is dropped.
  Rejected: keeping `connection` beside `cloud` — no page reads it, and the `reply_fields` ratchet asks for read fields.
- **`daemon_id` on `POST /api/cloud-storage/space`** — optional; absent is this daemon, as on connect and disconnect.

## Global conventions
- Stage gates: while working, run only the stage's named proofs (`cargo nextest run -p ralphy-daemon --locked -E
  'test(<name>)'`, `node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`). Before the commit, the crate's
  whole suite (Known traps). After the commit, the verify script runs ONE `cargo run -q -p xtask -- gate --fast` (8–10
  min on Windows: every lint row, the UI suite, the daemon's source pins), then `cargo nextest run -p ralphy-daemon
  --locked --retries 2`, which is also the proof run. At integration the parent re-runs the proofs
  (`STAGED_PLAN_PROOFS_ONLY=1`) but not the gate when the stage's gate log at the same commit is green (the operator
  approved this on 2026-12-06); a cherry-picked stage keeps the full gate.
- Final gates: `cargo run -q -p xtask -- gate --fast`, then the Windows suite `cargo nextest run --workspace --locked
  --retries 2` and `cargo test --doc --workspace --locked`, then `cargo run -q -p xtask -- changelog --check`
  (AGENTS.md: the local run is the only Windows test before a merge; a pull request runs the Linux suite).
- Known traps (each one cost a re-run in the cloud-storage-1324 program):
  - Size: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines; a `.rs` or `.ts` line at most 100 characters.
    A file a stage grows near the cap is split first, in its own commit that changes no behavior (ADR-0022; ADE
    modules by ADR-0073). New tests go into a new sibling file when the old one is near the cap
    (`vault/cloud/tests.rs` 489 lines, `routes/api_cloud_storage/tests.rs` 434). Measure with `wc -l` first.
  - Complexity: a production function scores at most 10 (`cargo run -q -p xtask -- complexity --check --base main`;
    oxlint for TypeScript); no new exception line.
  - Rust baseline (AGENTS.md): no `unwrap`/`expect` on a recoverable path, no `let _ =` on a `Result`, lowercase
    errors with `.context()`; a closed set is an `enum` matched exhaustively. No new trait, crate or dependency
    (`sha2`, `data-encoding`, `serde_json`, `jiff`, `uuid` are already dependencies of `ralphy-daemon`).
  - Every new test is seen red alone: one production mutation, only the new test fails, revert, and a line `red:
    <file> <mutation> fails <test>` in the commit body.
  - Before the commit, run the crate's whole suite, `cargo nextest run -p ralphy-daemon --locked --retries 2` (and `-p
    xtask` when a ratchet moved): a registry pin slipped last time when only the named proofs ran.
  - Load-flaky tests fail under parallel load and pass alone, on `main` too: `tests::console_usage::*`,
    `repo_facts_reads`, the mux flood test, the UI tests of `worktree.add`, Run scripts and `wb-console-frames`.
    `--retries 2` absorbs them; name one that passed only on a retry in the report.
  - Golden fixtures: a new route or a changed reply gets its fixture through `golden::check("<type>", value, &[])`,
    written with `UPDATE_GOLDEN=1` into `crates/ralphy-daemon/ui-tests/fixtures/<type>.json` (the type of
    `/api/cloud-storage/main/vaults` is `api-cloud-storage-main-vaults`). A ui-test reads it through
    `fixture("<type>")` and `ui-tests/index.mjs` imports that test; `UNSHARED_BASELINE` (`shared_replies.rs`) stays.
  - Other ratchets: `reply_fields` (`FLAT_REPLIES`), `failure_free_text` (a failure is a status or a closed set of
    reasons; no helper named `refused(`), `markup_bindings`, the source pins of `src/tests/shell_modules.rs` (a new
    ADE module), `peer_reply_pin` (a change to a page type it lists, such as `VaultState`, moves its hash: the new
    field is optional, `PEER_PROTOCOL_VERSION` stays 7, and the hash and one comment line change). No dispatch verb is
    added, so the pins of `dispatch/tests.rs` and `src/tests/vault_access.rs` stay; needing a verb is a STOP.
  - The automatic routes between daemons (`/api/cloud-storage/main*`) take only a machine bearer (`is_machine_bearer`,
    `routes/api_telegram.rs`); a page session is refused 403. Vault bytes travel in base64 with their own body cap
    (`VAULT_LIMIT` 20 MiB in base64 + 64 KiB); the shared `MAX_PEER_BODY` is not raised.
  - Line endings: write every file with LF; CRLF failed oxfmt before (a CRLF copy under `eol=lf`: `git rm --cached
    <f>` then `git checkout <f>`). Write files with the editor tool, never a Bash heredoc. When `oxfmt` fails, the
    first command of its log without `--check` writes the format.
  - Judge a command by its exit code, never through `| tail`. `gh` in Bash: `unset GH_TOKEN` first.
  - Never stop a process by its name: the operator's own daemon runs on this machine. Stop only a PID your script
    started. Never run `scripts/update-ralphy.ps1`.
  - Never reach Google or any outside host: tests use `ralphy_cloud_storage::InMemory` or a failing test port. Never
    read `.ralphy/spike-1325/client.json` or `.ralphy/gdrive-client.json` (a real OAuth secret).
  - Two daemons in one test: the peer is the daemon router (`crate::routes::router`, built as in
    `src/tests/vault_on_peer.rs`) on `127.0.0.1:0` with its own temp store and no storage provider; the main is the
    module under test with `InMemory` and a peers folder holding the peer's descriptor (`peer::write_descriptor`).
    Delays are parameters (60 s runs at 50 ms in a test).
  - A daemon-wide capability is a route under `/api/cloud-storage` (`docs/ARCHITECTURE.md` §7) with a body limit
    (ADR-0072 D11). The daemon does not import `ralphy-core`.
  - ADE: a new `.ts` module, never `.js`; `import type`; the markup holds bindings only; a reply is typed through
    `apiFetch` (`wb-api.ts`), no `any`, no cast; a new `*.test.mjs` runs only when `ui-tests/index.mjs` imports it; a
    new component or icon gets its `docs/DESIGN-SYSTEM.md` entry first; UI text follows ADR-0065 §10; jscpd fails a
    new duplicated block.
  - Text a user reads never cites an ADR or an issue and uses plain, literal English; cite the ADR in a `//` comment.
  - Disk: each tree's `target/` grows to about 30 GB. The parent deletes an integrated stage tree's `target/` before it
    removes the tree, and the run tree's `target/` after the push (`## Execution model` steps 4 and 7).
  - The Ralphy guard hook refuses `git worktree add` from Bash; PowerShell with backslash paths works.
  - Subagents read the AGENTS.md of the session start: this list carries the rules that matter here.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Main daemon**, **peer**, **Cloud
  storage**, **Storage provider**, **Cloud space**, **Cloud copy**, **Vault**, **Vault id**, **Checkout**, **store**;
  never "master", "primary", "hub", "sync" or "cloud store"). A daemon with its own connection sends by itself and is
  never watched by a main daemon. The peer's own vault space switch is the consent: with it off, the peer gives no
  vault bytes. The automatic calls between daemons carry only the encrypted `.ralphy.vault` bytes, the label of
  `meta.json` and states; the main daemon never sees a vault password or an entry, except in a restore the operator
  started (Stage 4). A main daemon sends only for its direct peers. The public Rust API of each crate keeps its paths
  (add or re-export, never move). Where the code and ADR-0103 (amendment 2026-12-14) or ADR-0072 D8 (amendment
  2026-12-14) differ, the ADR wins unless this plan records a decision.
- Commit style: one commit per stage, holding the code and its report `peer-cloud-1378-stage-{N}-report.md`; the
  End-to-end summary maps stage to SHA. A stage whose `Files:` line says `split first` makes that split commit before
  its stage commit, with the subject `refactor(<crate>): split <file> by <responsibility>`. Trailer: `Co-Authored-By:
  $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no
  trailer). The body carries one `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the run tree is the planning tree `C:/Dev/ralphy/.claude/worktrees/plan-peer-cloud`, on
  branch `feat/1378-peer-cloud-copies` made at the commit that landed this plan (parent ruling 2026-12-14:
  the Ralphy guard refused a second tree, so the run uses this one). The plan and verify scripts are tracked, so every tree has them. An
  isolated stage gets its own worktree of the run tree's `HEAD` under the Worktree root. Every shell in a tree runs with
  `CARGO_TARGET_DIR` unset (cargo then builds in `<tree>/target`; the verify scripts set it so), so two trees never
  share a target dir. No other setup: the checkout alone suffices.
- Shared runtime: no test binds a fixed port: a daemon or a fake peer a test starts binds `127.0.0.1:0`, with its own
  temp `RALPHY_DAEMON_DIR` or store, and is stopped through its handle. No proof touches `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Peer cloud copies: a main daemon sends for a peer with no connection (PRD #1378).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/plan-peer-cloud/docs/plans/peer-cloud-1378.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:/Dev/ralphy/.claude/worktrees/plan-peer-cloud/AGENTS.md`, `C:/Dev/ralphy/.claude/worktrees/plan-peer-cloud/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/plan-peer-cloud (the run tree)
Branch: `feat/1378-peer-cloud-copies` (the run tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/peer-cloud-1378-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/peer-cloud-1378-stage-{{N}}-report.md`, then commit it with the code, as
`Global conventions` says.

Begin now.
```
<!-- END HANDOFF TEMPLATE -->

## Stage 0 - Pre-flight (mandatory, no feature work, no commit, no versioned report)
**Tier:** mechanical
**Effort:** minimal
Records the baseline and applies the working-tree policy, so a later red is
never the repo's prior state. Its evidence lives in the gitignored logs dir,
keeping the tree clean.

1. Capture `git status` and the current HEAD SHA. Write them to
   `C:/Dev/ralphy/.claude/worktrees/plan-peer-cloud/docs/plans/logs/peer-cloud-1378-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-peer-cloud-1378-pre"`; record stash ref in the log + parent summary.
   - integrate-existing: leave changes in place; list them in the log + parent summary.
   - abort-until-clean: abort the plan; user resolves manually.
3. Run every gate (build, lint, tests, etc.) on the resulting baseline.
   `run_gate()` already writes its own per-command log under `docs/plans/logs/`.
4. Red -> abort. Green, with the tree still clean (or matching the
   integrate-existing manifest) -> Stage 1.

## Reviewer gate (only if Reviewer != none)
**Tier:** critical
**Effort:** extended
After the final stage commits green, the **parent** dispatches a fresh
reviewer subagent — never a stage subagent, never a child of one — over the
whole plan: diff range `<plan landing commit>..HEAD` and **every** check of
every stage block, whoever wrote them.
- reviewer: light -> accounts for every check: its proof is green at `HEAD`
  (the stamps `verify-all` wrote; a proof is re-run only to test an assertion)
  and the assertion that settles it is located (`file:line` + the assertion
  expression, targeting the value the check names). A check without a located
  assertion counts as not proven. Plus scope, diff vs. plan, post-stage
  reports, `## Swept` / `## One-way doors` honoured, and obvious risk.
- reviewer: deep -> same plus a security/perf/maintainability lens for
  stack-relevant best practices, plus **fault injection**: in a scratch
  worktree (`git worktree add <scratch> HEAD`; never `git stash`), inject one
  behaviour-level fault per distinct assertion surface (flip a condition,
  change a returned value, shift a bound by one; cap 5), run the narrowest
  covering proof, confirm it FAILS, discard the scratch. A surviving mutant is
  a finding.

The reviewer returns a verdict (`pass | pass-with-notes | fail | blocked`), a
check table (check id, proof run, `file:line` evidence, result) and findings
(`file:line`, severity, description); it only reads and reports. Prefer the
executor's `reviewer` skill when it has one, else an inline QA prompt over
the plan and the diff range.

### Arbiter (only with findings)
**Tier:** critical / **Effort:** standard
Over the verdict, findings and diff range, it classifies each finding with
this tree and records both answers in the output file:
1. A real defect (correctness, security, contract, data integrity)? No ->
   `nice-to-have`. Yes -> step 2.
2. A mechanical fix (one obvious answer, no design choice) fully inside the
   plan's file lists? Yes -> `must-fix`. No -> `open`.

### Fix round (only with a `must-fix`; one round at most)
**Tier:** standard / **Effort:** standard
A fix subagent gets the `must-fix` items and their files, fixes inside them,
and writes a fix note per item (what changed, lines, the finding it answers).
An item that needs a design choice or another file becomes `open`; the
others proceed. Then run the verify script of every stage the fixes touched
and the Final gates; a red gate goes to `Pending` and degrades the verdict.

### Re-review (once, conditional)
A second pass at the same level when the plan's Tier was `critical` or the
fixes left their finding's files. Its new findings go to the next sequence
file and are resolved as below.

### Resolve before escalating (parent)
Answer every `open` finding and every question the reviewer leaves first, from
the code, the plan, the repo's docs and git history; record each under
`## Resolved by the parent` with its evidence. An answer that becomes a
mechanical in-scope fix is applied and re-gated like a fix-round item. A
finding goes to a person only on **human stakes** (`## Execution policy`):
it becomes `human-required`, naming its criterion. When unsure, the cost of a
wrong guess decides.

### Output file (always written when this gate runs)
`docs/plans/reports/peer-cloud-1378_reviewer_<seq>.md`, `<seq>` from `001` per run
against the plan; each file is immutable once written.

Top of file: final verdict in
`pass | pass-with-notes | pass-with-fixes | pass-with-pending | fail | blocked`

Body sections (in order):
- `## Reviewer verdict` -- raw reviewer output, verbatim.
- `## Arbiter classification` -- table per finding: `file:line`, severity,
  class (must-fix / nice-to-have / open), decision-tree answers
  (defect? yes/no -- mechanical+in-scope? yes/no), 1-line reason.
- `## Fixes applied` -- one entry per `must-fix` corrected, with the fix
  note (what changed, lines, link to finding).
- `## Resolved by the parent` -- every `open` finding the parent answered:
  the question, the answer, its evidence (`file:line`, command + output),
  and what changed if anything.
- `## Pending` -- every `human-required` item: `file:line`, the finding
  (short quote), its human-stakes criterion and what the parent established,
  and the decision asked.

Verdict mapping:
- `pass` / `pass-with-notes` -- the reviewer's verdict; nothing needed fixing.
- `pass-with-fixes` -- every `must-fix` corrected, nothing pending.
- `pass-with-pending` -- `Pending` holds `human-required` items.
- `fail` / `blocked` -- the reviewer said so, or a gate stayed red after the
  fix round: a halt, surfacing this file's path.

## Critical files (cross-stage index)
| File | Stages |
|---|---|
| `crates/ralphy-daemon/src/vault/cloud.rs` | 1, 3 |
| `crates/ralphy-daemon/src/vault/cloud/state.rs` | 1, 3 |
| `crates/ralphy-daemon/src/vault/cloud/version.rs` | 1 |
| `crates/ralphy-daemon/src/vault/cloud/history.rs` | 1 |
| `crates/ralphy-daemon/src/vault/cloud/install.rs` | 1, 4 |
| `crates/ralphy-daemon/src/vault/cloud/schedule.rs` | 1, 3 |
| `crates/ralphy-daemon/src/vault/cloud/for_main.rs` | 1, 2, 3 |
| `crates/ralphy-daemon/src/vault/cloud/pending.rs` | 3 |
| `crates/ralphy-daemon/src/vault/cloud/opened.rs` | 4 |
| `crates/ralphy-daemon/src/vault/access.rs` | 4 |
| `crates/ralphy-daemon/src/vault.rs` | 1, 2, 4 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` | 1, 2, 4, 5 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side.rs` | 1, 2 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage/main_restore.rs` | 4 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage/restore.rs` | 4 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage/restore_peer.rs` | 4 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows.rs` | 5 |
| `crates/ralphy-daemon/src/routes/api_telegram.rs` | 1 |
| `crates/ralphy-daemon/src/telegram_state.rs` | 2 |
| `crates/ralphy-daemon/src/main_claim.rs` | 2 |
| `crates/ralphy-daemon/src/routes.rs`, `routes/shared.rs`, `lib.rs` | 2 |
| `crates/ralphy-daemon/src/peer/cloud_sender.rs` | 2, 3 |
| `crates/ralphy-daemon/src/peer/cloud_sender/claim.rs` | 2 |
| `crates/ralphy-daemon/src/peer/client.rs` | 2, 4 |
| `crates/ralphy-daemon/src/attention.rs`, `attention/cloud.rs`, `attention/telegram.rs`, `attention/tick.rs` | 3 |
| `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json` | 1, 2, 3 |
| `crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs` | 1, 2, 3 |
| `crates/ralphy-daemon/ui-tests/index.mjs` | 1, 4, 5 |
| `crates/ralphy-daemon/assets/ui/wb-api.ts` | 5 |
| `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts`, `wb-cloud-peers.ts`, `wb-settings-dialog.part.html` | 5 |
| `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts`, `wb-attention-kinds.ts` | 5 |
| `crates/ralphy-daemon/assets/ui/wb-cloud-restore.ts`, `wb-cloud-restore.part.html` | 5 |
| `changelog.d/1378.md` | 5 |

## End-to-end verification (after final stage)
The Final gates and `verify-all` prove every check. Left unproven, manual, for the operator after the merge (not run by
the parent); they go into the pull request body:
1. With Google Drive connected on the Windows daemon only, turn on the vault space switch of the WSL peer and change a
   vault entry of a WSL checkout: about a minute later a new version named with the WSL host is in
   `Ralphy/vaults/<vault id>/versions/` in Google Drive, and the WSL vault modal says it was sent.
2. With two daemons connected to Google Drive that both have the WSL daemon as a peer, a change of a WSL vault gives one
   version; with the holder stopped, a change made 4 minutes later is sent by the other daemon.
3. Settings → Cloud storage on the Windows daemon shows one Google Drive block and a Peers section; turning the WSL
   peer's switch on there shows it on in the WSL daemon's own Settings.
4. With the main daemon stopped, a change of a WSL vault shows "Pending since" in the WSL vault modal; when the main
   daemon starts again, the change is sent within about a minute.
5. From the Windows daemon, Restore a cloud copy into a WSL checkout: the WSL checkout has the vault and a
   `.ralphy.vault.bak-…` of the old one, and the next change of that vault is sent with the installed version as its
   parent.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The core send over bytes and the peer routes | critical | extended | opus | 13/13 | 985ee0966 | integrated | stage-1-report |
| 2 | The main daemon sends for its claimed peers | judgment | extended | opus | 19/19 | 0a145e333 | integrated | stage-2-report |
| 3 | A pending change on the peer | judgment | extended | opus | 9/9 | b0fec8031 | integrated | stage-3-report |
| 4 | Restore into a peer checkout (daemon side) | critical | extended | opus | 12/12 | 97a6ce5a9 | integrated | stage-4-report |
| 5 | The ADE: Peers, pending, Restore targets | judgment | extended | opus | 10/10 | 28ab1f6f7 | integrated | stage-5-report |

Split commits: 242a584c6, 513b4cbe6, d0c210c8b, 991704f69. Reviewer (deep): pass-with-notes twice; fix rounds
2fcaa6a4d..d66eee371 and 97bf6fb6e..411736d94; output in `reports/peer-cloud-1378_reviewer_001.md`. Stages 3 and 4 ran
serially in place (parent ruling: memory). Final gates at the closing commit: workspace suite, doctests, changelog
check and `verify-all` green.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The core send over bytes and the peer routes for a main daemon
<!-- STAGE 1: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** The consent rule (no bytes while the switch is off) and routes that take the daemon token; a wrong
  guard gives a vault to a caller the operator did not agree to. The split and the core send under it are guarded by
  the existing send tests.
<!-- STAGE 1: size -->
**Size:** ~46k tokens (`vault/cloud.rs`, `cloud/history.rs`, `cloud/tests.rs`, `cloud/schedule.rs`,
  `cloud/install.rs`, `api_cloud_storage.rs`, `api_cloud_storage/tests.rs`, `vault/locate.rs`, `vault/verbs.rs`,
  `attention/cloud.rs`, `api_telegram.rs` claim part)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1379
<!-- STAGE 1: scope -->
**Scope:** One send of the vault space takes given bytes and records nothing, and a peer answers its vault list, the
  encrypted bytes of a vault (refused while its switch is off) and the result of a send, which it records as a local
  send does; a daemon with no connection sends nothing itself.
**Commit subject:** `feat(daemon): a peer gives its vaults to its main daemon and records the result`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/cloud.rs` - split first (465 lines): the state file and the version write move out;
  `send` calls the core; `mod for_main`; `available` of the `cloud` object; `send_if_allowed` takes the own-connection
  rule
- `crates/ralphy-daemon/src/vault/cloud/state.rs` - new, from the split: `StateFile`, `VaultSpace`, `read_states`,
  `update`, `record`, `vault_space`, `set_vault_space`; then `VaultSpace` gains `sent_hash` (serde default), every
  `VaultSpace` is built by a constructor here, and `record_sent` records a send with its hash
- `crates/ralphy-daemon/src/vault/cloud/version.rs` - new, from the split: `Label`, `send_version`, `key_host`,
  `random`; then `Label::new` and the core `send_bytes`
- `crates/ralphy-daemon/src/vault/cloud/version/tests.rs` - new: the tests of C1.1–C1.3
- `crates/ralphy-daemon/src/vault/cloud/history.rs` - `after_send` cut into the rotation and the local conflict note;
  its `VaultSpace` comes from a `state.rs` constructor
- `crates/ralphy-daemon/src/vault/cloud/install.rs` - `record_version` records through `state::record_sent` with the
  SHA-256 of the installed bytes
- `crates/ralphy-daemon/src/vault/cloud/install/tests.rs` - the test of C1.13
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` - new: the vault checkouts of the registry with their stamp, the
  bytes for a main daemon, and the recorded result (through `record_sent`); hotspot accepted: an extension folder
  would split one vault list reply across files / a closing wiring stage cannot own a reply its stages test
- `crates/ralphy-daemon/src/vault/cloud/for_main/tests.rs` - new: the tests of C1.5, C1.6, C1.8–C1.10
- `crates/ralphy-daemon/src/vault/cloud/schedule.rs` - no local send without a connection of its own
- `crates/ralphy-daemon/src/vault/cloud/schedule/tests.rs` - new: the test of C1.11 (`cloud/tests.rs` has 489 lines)
- `crates/ralphy-daemon/src/vault.rs` - re-export what the routes call; hotspot accepted: it is the module's one
  re-export list, so a folder would change the public paths / a closing wiring stage leaves stages 2–4 unable to call
  their own code
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` - register the three routes, with their body limits; hotspot
  accepted: it is the route table of the capability (`docs/ARCHITECTURE.md` §7) / a closing wiring stage could not
  prove a route reachable inside the stage that writes it
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side.rs` - new: the handlers of the three routes
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side/tests.rs` - new: the route test of C1.7 and the golden
  fixtures
- `crates/ralphy-daemon/src/routes/api_telegram.rs` - `is_machine_bearer` becomes `pub(crate)`; nothing else
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json` - new golden fixture; hotspot accepted:
  a golden fixture follows its reply / a wiring stage would leave the reply's stages without their pin
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vault.json` - new golden fixture
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-result.json` - new golden fixture
- `crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs` - new: pins the fields of the three fixtures; hotspot
  accepted: one pin test per reply family / a wiring stage would leave the reply's stages without their pin
- `crates/ralphy-daemon/ui-tests/index.mjs` - import it; hotspot accepted: the one list of UI test files (AGENTS.md) /
  a closing wiring stage would leave each stage's UI tests unrun in its own verify

<!-- STAGE 1: order -->
**Order of operations:**
1. Split `cloud.rs` by responsibility (state file → `state.rs`, version write → `version.rs`) in its own commit that
   changes no behavior (`refactor(daemon): split vault/cloud.rs by responsibility`); run the crate suite.
2. Write the tests of C1.1–C1.3 over `InMemory`; cut `history::after_send` into `rotate` and the note; write
   `send_bytes`; make `send` call it.
3. Write the tests of C1.5–C1.11 and C1.13 (domain tests in `for_main/tests.rs`, route tests in `main_side/tests.rs`,
   the scheduler test in `schedule/tests.rs`, the install test in `install/tests.rs`).
4. `state.rs`: `sent_hash`, the `VaultSpace` constructors (`history.rs`, `cloud.rs` and `install.rs` build none of
   their own), `record_sent(store, checkout, id, version, at, hash)` — it takes the checkout so Stage 3 can compare the
   file's hash there.
5. `for_main.rs`: walk the registry (each project's primary checkout and its agent worktrees) for a `.ralphy.vault`;
   the stamp; the bytes (the switch, its own connection, the vault id); the result record (`record_sent` and the same
   `note_problem` as a local send).
6. The three routes with the machine-bearer guard; the own-connection rule in the scheduler; `available`.
7. Golden fixtures with `UPDATE_GOLDEN=1`, the ui-test that reads them, and its import.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_send_of_given_bytes_writes_one_version_with_the_given_host_and_parent)'`
  Claim: `send_bytes` with host `vps` and parent `p.vault` creates one version whose name holds `-vps-` and whose meta
    has `host` = `vps` and `parent` = `p.vault`, plus one `meta.json`
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_send_of_given_bytes_records_nothing_in_the_store)'`
  Claim: after `send_bytes`, the daemon store has no `cloud-vaults.json` and no send problem is noted
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_send_of_given_bytes_keeps_the_newest_versions)'`
  Claim: seven sends of given bytes leave exactly `KEPT_VERSIONS` (5) versions
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_second_send_adds_a_version_and_keeps_one_meta_json)'`
  Claim: the local send keeps its behavior: the existing test passes unchanged
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_vault_list_names_each_vault_checkout_with_its_size_and_hash)'`
  Claim: a registry with a vault in the primary checkout and one in an agent worktree lists both, with `rel` `""` and
    `.ralphy/worktrees/<name>`, the file size and its SHA-256
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_vault_bytes_are_refused_while_the_switch_is_off)'`
  Claim: `GET /api/cloud-storage/main/vault` with the switch off answers 403 and no bytes
- C1.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_page_session_cannot_call_the_routes_for_a_main_daemon)'`
  Claim: each of the three routes answers 403 to a request with no bearer under the session policy
- C1.8 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_result_for_another_vault_id_records_nothing)'`
  Claim: a result whose `vault_id` is not the id of the checkout's vault answers 409 and leaves `cloud-vaults.json` as
    it was
- C1.9 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_sent_result_shows_in_the_vault_state_of_the_peer)'`
  Claim: after a `sent` result, `vault.state` of that checkout has `cloud.state` `sent`, its `sent_at`, and
    `available` true on a daemon with no storage provider
- C1.10 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_quota_full_result_raises_the_quota_request_on_the_peer)'`
  Claim: a `quota-full` result records `failed` and raises `cloud-quota-full` for the checkout on the peer
- C1.11 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_daemon_with_no_connection_sends_nothing_after_a_change)'`
  Claim: with the switch on and `status` disconnected, a captured version gives no version after the delay, and one
    record with `pending_since` set and no `sent_at`
- C1.12 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the replies a main daemon reads from a peer keep their fields)`
  Claim: the three fixtures have the fields of the one-way door (without `main` and `pending_since`, which come later)
- C1.13 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_install_records_the_hash_of_the_installed_vault)'`
  Claim: after an install, `sent_hash` of that vault id in `cloud-vaults.json` is the SHA-256 of the installed bytes
Verify script: `docs/plans/peer-cloud-1378-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The main daemon sends for the peers whose cloud claim it holds
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A new watcher of the shared peer pollers, a timer per peer vault, a claim type moved out of
  `telegram_state.rs` with a rule that differs from Telegram's, and two-daemon and two-main tests; the risks are a nudge
  that never comes for `.ralphy.vault` (C2.1 first) and two mains that both send. ~62k is over the target: the sender
  and the claim are one outcome — a sender without the claim, alone in a commit, lets two mains write two histories of
  one peer vault.
<!-- STAGE 2: size -->
**Size:** ~62k tokens (`peer_pollers.rs`, `peer_poll.rs`, `peer_poll/poll_loop.rs`, `peer/client.rs`,
  `peer/telegram_claim.rs`, `peer/join.rs`, `api_cloud_storage.rs`, `src/tests/vault_on_peer.rs`, `telegram_state.rs`,
  `api_telegram.rs`, `api_telegram/tests.rs`, `routes/shared.rs`, `routes.rs` shared-state part, and Stage 1's
  `for_main.rs` and `main_side.rs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1379, #1380
<!-- STAGE 2: scope -->
**Scope:** A peer takes one cloud claim at a time for 3 minutes and gives its bytes and takes a result only from the
  holder; a main daemon with its own connection claims each peer every minute, watches each vault checkout of the peers
  it holds whose switch is on, and 60 s after a change sends the vault under the peer's host and posts the result back.
**Commit subject:** `feat(daemon): the main daemon sends the vaults of the peers whose cloud claim it holds`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/telegram_state.rs` - split first (474 lines): `Claim`, `SharedClaim`, `CLAIM_HOLDS`,
  `holder_at` move out and are re-exported
- `crates/ralphy-daemon/src/main_claim.rs` - new, from the split; then `Claim::try_take`
- `crates/ralphy-daemon/src/main_claim/tests.rs` - new: the unit test of `try_take` (C2.10)
- `crates/ralphy-daemon/src/lib.rs` - `mod main_claim`
- `crates/ralphy-daemon/src/routes.rs` - `cloud_claim: SharedClaim::default()` in the shared state
- `crates/ralphy-daemon/src/routes/shared.rs` - the `cloud_claim` field
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` - register `POST /api/cloud-storage/main` with its body limit;
  spawn the sender when the build has a provider and an identity
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side.rs` - the claim handler; the holder check of the bytes
  and the result; `main` in the vault list
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side/claim_tests.rs` - new: the route tests of C2.9,
  C2.11–C2.15
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` - the vault list reply gains `main`
- `crates/ralphy-daemon/src/vault.rs` - re-export `send_bytes`, `Label` and the vault list types
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main.json` - new golden fixture
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json` - regenerated with `main`
- `crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs` - reads the new fixture and the `main` field
- `crates/ralphy-daemon/src/peer/cloud_sender.rs` - new: start for the peers of a peers folder / stop at shutdown; the
  list read, the watch (only while the claim is taken), the stamp, the delay, the send and the result, with `main`
- `crates/ralphy-daemon/src/peer/cloud_sender/tests.rs` - new: the two-daemon tests of C2.1–C2.7
- `crates/ralphy-daemon/src/peer/cloud_sender/claim.rs` - new: the claim of each peer every `EVERY`, and what it came to
- `crates/ralphy-daemon/src/peer/cloud_sender/claim_tests.rs` - new: the two-main tests of C2.17–C2.19
- `crates/ralphy-daemon/src/peer.rs` - `pub(crate) mod cloud_sender`
- `crates/ralphy-daemon/src/peer/client.rs` - a GET with its own body cap, for the vault bytes

<!-- STAGE 2: order -->
**Order of operations:**
1. Move the claim type to `main_claim.rs` with re-exports, in its own commit that changes no behavior
   (`refactor(daemon): split telegram_state.rs by the claim of a main daemon`); run the crate suite.
2. Write C2.1 first: a write of `.ralphy.vault` in a peer checkout nudges the watcher of its root folder. If no nudge
   comes, stop and report: the trigger of the ADR does not hold.
3. Write the tests of C2.9–C2.15, then `try_take`, the shared `cloud_claim`, the claim route (machine bearer, own
   connection, holder), the holder check of the bytes and the result, `main` in the list, the fixtures.
4. Write the tests of C2.2–C2.7 and C2.17–C2.19 (peer = the daemon router on `127.0.0.1:0`; main = the sender with
   `InMemory`, a delay of 50 ms and a list period of 100 ms; the hold is passed in time by setting the peer's
   `cloud_claim` back 4 minutes through its shared handle).
5. `cloud_sender.rs`: a run loop that reads each peer's vault list (`VAULT_LIST_EVERY` = 5 min), holds the root rel of
   each vault checkout through one `PeerWatcher` of the shared `PeerPollers`, and on a nudge compares the stamp; one
   timer per peer vault with `schedule::SEND_DELAY`; one send at a time. `claim.rs` after the shape of
   `peer/telegram_claim.rs` (`Taken`, `OldPeer`, `Refused`); the sender keeps the last outcome per peer and holds the
   watch only on `Taken`.
6. The send: read the bytes, `send_bytes` with the peer host and the peer's `last_version` as parent, post the result
   with the hash. Spawn the sender in `cloud_storage_routes`.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_write_in_a_peer_checkout_nudges_its_root)'`
  Claim: a new `.ralphy.vault` written in a peer checkout gives the sender's watcher a nudge of rel `""` within 2 s
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_peer_vault_change_sends_one_version_labeled_with_the_peer_host)'`
  Claim: two writes of the peer vault 10 ms apart give exactly one new version, whose name holds the peer's host and
    whose `meta.json` `origin_host` is the peer's host
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(another_file_change_in_a_peer_checkout_sends_nothing)'`
  Claim: a new file beside the vault in the peer checkout gives no version
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_peer_with_its_switch_off_gets_no_send)'`
  Claim: with the peer's switch off, a vault change gives no version
- C2.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_peer_with_its_own_connection_is_not_watched)'`
  Claim: a peer whose list says `own_connection` true is not held by the watcher, and a change gives no version from
    the main daemon
- C2.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_sent_version_is_recorded_on_the_peer_and_is_the_next_parent)'`
  Claim: after the first send the peer's `last_version` is that version, and the second version's meta `parent` is its
    name
- C2.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_full_quota_is_recorded_on_the_peer_as_a_local_send_records_it)'`
  Claim: with a storage port that answers `QuotaFull`, the peer's vault state is `failed` with the error text of
    `StorageError::QuotaFull`
- C2.8 · Proof: `grep -nE 'VAULT_LIST_EVERY: Duration = Duration::from_mins\(5\)' crates/ralphy-daemon/src/peer/cloud_sender.rs (present)`
  Claim: the vault list is read again every 5 minutes
- C2.9 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_peer_takes_one_cloud_claim_at_a_time)'`
  Claim: a claim of main B while main A holds it answers 409 with `held_by` A, and A's renewal answers 200
- C2.10 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_claim_that_was_not_renewed_ends_after_three_minutes)'`
  Claim: `try_take` of B at 3 min 1 s after A's last claim succeeds, and at 2 min 59 s answers A
- C2.11 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_peer_with_its_own_connection_refuses_the_cloud_claim)'`
  Claim: with a connected storage provider the claim answers 409 with `reason` `own-connection`
- C2.12 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_cloud_claim_with_a_bad_id_is_refused)'`
  Claim: a claim whose `daemon_id` is empty or the peer's own id answers 400
- C2.13 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_page_cannot_claim_a_peer_for_cloud_sends)'`
  Claim: the claim with no bearer under the session policy answers 403
- C2.14 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_vault_bytes_go_only_to_the_holder_of_the_claim)'`
  Claim: the bytes route with `main` B while A holds the claim answers 409, and with `main` A answers 200
- C2.15 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_vault_list_names_the_holder_of_the_claim)'`
  Claim: after A's claim the vault list has `main` = A
- C2.16 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the reply of a cloud claim keeps its fields)`
  Claim: the fixture `api-cloud-storage-main` has `held_by`
- C2.17 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(only_the_main_that_holds_the_claim_sends)'`
  Claim: two mains watching one peer: a vault change gives one version, in the storage of the holder only
- C2.18 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(another_main_sends_after_the_claim_ends)'`
  Claim: with the holder stopped and the claim 4 minutes old, the other main takes it and sends the next change
- C2.19 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_older_peer_that_answers_404_gets_no_send)'`
  Claim: a fake peer that answers 404 to the claim is not watched and gets no bytes request
Verify script: `docs/plans/peer-cloud-1378-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - A pending change on the peer: pending since, the request after 24 h, and its send
<!-- STAGE 3: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** A persisted field, a race between the scheduler and a result (the hash decides), a new attention
  kind matched exhaustively in three places, and one more trigger in the sender proven by two-daemon tests.
<!-- STAGE 3: size -->
**Size:** ~46k tokens (`cloud/schedule.rs`, `vault/cloud.rs`, `cloud/state.rs`, `cloud/for_main.rs`,
  `attention/cloud.rs`, `attention.rs`, `attention/telegram.rs` kind part, `attention/tick.rs` cloud part,
  `peer/cloud_sender.rs`, `peer/cloud_sender/tests.rs`, `peer/cloud_sender/claim.rs`)
**Depends on:** Stage 1, Stage 2
<!-- STAGE 3: items -->
**Items:** #1382
<!-- STAGE 3: scope -->
**Scope:** A peer with no connection keeps `pending_since` for a changed vault until a recorded send, shows it in
  `vault.state` and its vault list, raises `cloud-no-sender` after 24 h, and a main daemon sends a change that waited
  and a vault created after it started.
**Commit subject:** `feat(daemon): a peer keeps a pending change until a main daemon sends it`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/cloud/state.rs` - `VaultSpace` gains `pending_since`; `record_sent` clears it when
  the hash it names is the file's hash now
- `crates/ralphy-daemon/src/vault/cloud/schedule.rs` - set `pending_since` when no send runs
- `crates/ralphy-daemon/src/vault/cloud/pending.rs` - new: set `pending_since`, the vaults past `PENDING_ALERT_AFTER`
- `crates/ralphy-daemon/src/vault/cloud/pending/tests.rs` - new: the tests of C3.1–C3.5 and C3.9
- `crates/ralphy-daemon/src/vault/cloud.rs` - `mod pending`; `pending_since` in the `cloud` object; `Problem::NoSender`;
  `send_problems(store)` adds the vaults past `PENDING_ALERT_AFTER`
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` - the vault list carries `pending_since`
- `crates/ralphy-daemon/src/vault/cloud/tests.rs` - the call of `send_problems` gains the store (489 lines: one line
  changes, the count stays)
- `crates/ralphy-daemon/src/vault/cloud/history/tests.rs` - the call of `send_problems` gains the store
- `crates/ralphy-daemon/src/attention.rs` - `Kind::CloudNoSender`, its doc line and `dismissable` (false)
- `crates/ralphy-daemon/src/attention/cloud.rs` - `Problem::NoSender` → `Kind::CloudNoSender`, with its text
- `crates/ralphy-daemon/src/attention/telegram.rs` - the new kind in its two matches: no Telegram message
- `crates/ralphy-daemon/src/attention/tick.rs` - pass the store to `send_problems` (470 lines: one line changes, the
  count stays)
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-vaults.json` - regenerated with `pending_since`
- `crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs` - the `pending_since` field
- `crates/ralphy-daemon/src/peer/cloud_sender.rs` - start the delay for a listed vault with `pending_since` and no timer
- `crates/ralphy-daemon/src/peer/cloud_sender/pending_tests.rs` - new: the tests of C3.7 and C3.8

<!-- STAGE 3: order -->
**Order of operations:**
1. Write the tests of C3.1–C3.5 and C3.9 over a peer store with a disconnected `InMemory` and a clock passed in.
2. `pending.rs`, the scheduler hook, the clear in `record_sent`, the field in the `cloud` object and the vault list.
3. The kind, `Problem::NoSender` through `send_problems(store)` and its callers; regenerate the fixture.
4. Write the tests of C3.7–C3.8 (list period 100 ms, delay 50 ms); the trigger on `pending_since` in the list read.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_change_with_no_connection_keeps_pending_since)'`
  Claim: two captures an hour apart on a daemon with no connection leave `pending_since` at the first firing, shown in
    `vault.state` `cloud.pending_since`
- C3.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_change_pending_for_a_day_raises_a_request)'`
  Claim: with `pending_since` 24 h before now, the attention list has `cloud-no-sender` for the checkout
- C3.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_change_pending_under_a_day_raises_none)'`
  Claim: with `pending_since` 23 h before now, the list has no `cloud-no-sender`
- C3.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_result_for_an_older_hash_keeps_the_change_pending)'`
  Claim: a `sent` result whose hash is not the file's hash now leaves `pending_since` set
- C3.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_recorded_send_clears_the_pending_change_and_its_request)'`
  Claim: a `sent` result with the file's hash clears `pending_since`, and the `cloud-no-sender` request is gone
- C3.6 · Proof: `grep -nE 'PENDING_ALERT_AFTER: Duration = Duration::from_hours\(24\)' crates/ralphy-daemon/src/vault/cloud/pending.rs (present)`
  Claim: the alert comes after 24 hours
- C3.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_created_on_a_peer_after_start_is_sent)'`
  Claim: a vault created in a peer checkout after the sender started is watched at the next list read, and its next
    change gives one version
- C3.8 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_main_that_comes_back_sends_the_pending_change)'`
  Claim: a peer vault with `pending_since` set before the sender started is sent once after the delay, and the peer's
    `pending_since` is cleared
- C3.9 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_install_clears_the_pending_change)'`
  Claim: an install of a version whose bytes are the vault file now clears `pending_since` of that vault id
Verify script: `docs/plans/peer-cloud-1378-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - Restore into a peer checkout through the main daemon (daemon side)
<!-- STAGE 4: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** A write of a vault and of a file on a daemon from another daemon; the access rule is the security
  of the slice, and the relay with a kept grant is a two-daemon contract.
<!-- STAGE 4: size -->
**Size:** ~50k tokens (`cloud/install.rs`, `cloud/opened.rs`, `api_cloud_storage/restore.rs`, `vault/access.rs`,
  `vault_from_peer.rs`, `vault/relay.rs`, `vault/kept.rs`, `main_side.rs`, `api_cloud_storage.rs`, `peer/join.rs`,
  `peer/client.rs`, `src/tests/vault_on_peer.rs`)
**Depends on:** Stage 1, Stage 2
<!-- STAGE 4: items -->
**Items:** #1383
<!-- STAGE 4: scope -->
**Scope:** A peer installs given vault bytes with the dated backup and writes a restored entry, each only as far as
  the access rule lets the presented grant reach; the main daemon's install and restore-entry take a peer as the target
  and relay the write with the kept grant; `GET /api/cloud-storage/targets` lists the projects of this daemon and of
  the peers with no connection, with their host.
**Commit subject:** `feat(daemon): restore a cloud copy into a peer checkout through the main daemon`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/cloud/install.rs` - the install of given bytes is cut out of `install`, which calls
  it
- `crates/ralphy-daemon/src/vault/cloud/opened.rs` - the write of one entry's content is cut out of `restore_entry`;
  the content of one entry of an opened copy, for the relay
- `crates/ralphy-daemon/src/vault/access.rs` - `PeerWrite` and `peer_write_refusal`
- `crates/ralphy-daemon/src/vault.rs` - re-exports
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` - register the two peer routes with their body limits and
  `GET /api/cloud-storage/targets`
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_restore.rs` - new: the two peer handlers (grant check,
  decode, write)
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_restore/tests.rs` - new: the tests of C4.1–C4.6 and the
  fixtures
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore.rs` - `daemon_id` on the two bodies; a peer target relays
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore_peer.rs` - new: the relay of an install and of an entry,
  and the target list
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore_peer/tests.rs` - new: the two-daemon tests of C4.8–C4.12
- `crates/ralphy-daemon/src/peer/client.rs` - a POST with a body over the shared size and a header, if none fits
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-install.json` - new golden fixture
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-restore-entry.json` - new golden fixture
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-targets.json` - new golden fixture
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-install.json` - regenerated if its reply changes
- `crates/ralphy-daemon/ui-tests/cloud-main-restore-replies.test.mjs` - new: pins the fields of the two peer fixtures
- `crates/ralphy-daemon/ui-tests/index.mjs` - import it

<!-- STAGE 4: order -->
**Order of operations:**
1. Write the tests of C4.1–C4.6 (a grant made with `vault::make_grant` for the checkout's open vault).
2. Cut the install of bytes and the write of an entry out of the existing functions (the local routes keep their
   behavior); `peer_write_refusal`; the two peer routes; their fixtures and ui-test.
3. Write the tests of C4.8–C4.12 (peer = the daemon router with a registered checkout; main with `InMemory` holding a
   copy, and a kept grant for the peer checkout).
4. The relay of an install (download, post, pass the status on), of an entry, and the target list; its fixture.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_install_on_the_peer_keeps_the_dated_backup)'`
  Claim: an install over an open vault with a grant answers 200, writes the new vault and keeps the old bytes in
    `.ralphy.vault.bak-<utc>`
- C4.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_install_on_the_peer_records_the_parent)'`
  Claim: after the install, the peer's `last_version` of that vault id is the installed version
- C4.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_token_without_a_grant_cannot_replace_a_peer_vault)'`
  Claim: an install over a vault that is there, with no grant or another checkout's grant, answers 403 and the vault
    file is unchanged
- C4.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_token_installs_into_a_peer_checkout_with_no_vault)'`
  Claim: an install into a registered checkout with no vault and no grant answers 200 and writes no backup
- C4.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_restored_entry_needs_a_grant_of_the_checkout)'`
  Claim: a restored entry with no grant answers 403 and writes no file; with the grant it writes the entry
- C4.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_install_of_bytes_that_are_not_a_vault_is_refused)'`
  Claim: bytes with no vault header answer 422 and write nothing
- C4.7 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the replies of a restore on a peer keep their fields)`
  Claim: the two peer fixtures have the fields their routes answer
- C4.8 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_install_into_a_peer_checkout_goes_through_the_main_daemon)'`
  Claim: `POST /api/cloud-storage/install` with the peer's `daemon_id` writes the version into the peer checkout, with
    the dated backup there
- C4.9 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_entry_restored_into_a_peer_checkout_reaches_the_peer)'`
  Claim: `POST /api/cloud-storage/restore-entry` with the peer's `daemon_id` writes the entry in the peer checkout
- C4.10 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_bearer_cannot_install_into_a_peer_checkout)'`
  Claim: the install with a bearer on the main daemon answers 403 and sends nothing to the peer
- C4.11 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_refused_peer_write_passes_its_status_on)'`
  Claim: when the peer answers 403 (no grant), the main daemon answers 403
- C4.12 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_targets_list_peer_checkouts_with_their_host)'`
  Claim: the target list has this daemon's projects with `daemon_id` null and the peer's projects with its id and
    host, and leaves out a peer with its own connection
Verify script: `docs/plans/peer-cloud-1378-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none
<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - The ADE: the Peers section, pending in the vault modal, and the Restore targets
<!-- STAGE 5: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 5: tier-rationale -->
**Tier rationale:** A reply that changes shape with its page in one commit, a consent switch written on another
  daemon, a new ADE component, and two smaller page changes over replies the earlier stages pinned.
<!-- STAGE 5: size -->
**Size:** ~55k tokens (`api_cloud_storage.rs`, `api_cloud_storage/peer.rs`, `api_cloud_storage/tests.rs`,
  `peer/join.rs`, `wb-cloud-storage.ts`, `wb-settings-dialog.part.html`, `wb-api.ts`, `wb-vault-cloud.ts`, the cloud
  part of `wb-vault-dialog.part.html`, `wb-attention-kinds.ts`, `wb-cloud-restore.ts`, `wb-cloud-restore.part.html`,
  `wb-cloud-opened.ts`, and their five ui-tests)
**Depends on:** Stage 1, Stage 2, Stage 3, Stage 4
<!-- STAGE 5: items -->
**Items:** #1381, #1382, #1383
<!-- STAGE 5: scope -->
**Scope:** Settings → Cloud storage shows one connection and a Peers section with each peer's switch, written on the
  peer, and its state; the vault modal says "Pending since <time>" and the attention list shows a vault nobody sent for
  a day; the Restore dialog lists the checkouts of this daemon and of the peers with no connection, with the host.
**Commit subject:** `feat(ade): the peers of a main daemon in Settings, a pending change, and peer restore targets`

<!-- STAGE 5: files -->
**Files:**
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` - the peer rows read each peer's vault list; `daemon_id` on
  the space route
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows.rs` - new: the five peer states from a peer's answer,
  and the relay of the switch
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows/tests.rs` - new: the tests of C5.1–C5.3 and the fixture
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage.json` - regenerated
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-space.json` - regenerated if its reply changes
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the reply type of `GET /api/cloud-storage`, the space body, and the
  route and reply type of the targets
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` - the peer rows leave; the Peers section uses the new module
- `crates/ralphy-daemon/assets/ui/wb-cloud-peers.ts` - new: the row text of each state and the switch of a peer
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html` - the Peers section bindings in place of the
  `cloud-peer` rows
- `crates/ralphy-daemon/assets/ui/main.ts` - `Alpine.data` of the new component, if it is one
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - the source pin of the new module
- `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts` - read `pending_since`; the line "Pending since <time>"
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - its binding, if the line needs a new one
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - the kind `cloud-no-sender`
- `crates/ralphy-daemon/assets/ui/wb-cloud-restore.ts` - the targets from `GET /api/cloud-storage/targets`;
  `daemon_id` on install and restore-entry
- `crates/ralphy-daemon/assets/ui/wb-cloud-restore.part.html` - the target label with its host
- `crates/ralphy-daemon/assets/ui/wb-cloud-opened.ts` - `daemon_id` on restore-entry, if the entry is restored from
  there
- `crates/ralphy-daemon/ui-tests/wb-cloud-peers.test.mjs` - new: the tests of C5.4 and C5.5
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs` - drop the per-peer connect tests
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage-reply.test.mjs` - the fields of the new reply
- `crates/ralphy-daemon/ui-tests/wb-vault-cloud.test.mjs` - the test of C5.6
- `crates/ralphy-daemon/ui-tests/wb-attention-cloud.test.mjs` - the test of C5.7
- `crates/ralphy-daemon/ui-tests/wb-cloud-restore.test.mjs` - the tests of C5.8–C5.9 (it reads
  `fixture("api-cloud-storage-targets")`)
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test
- `docs/DESIGN-SYSTEM.md` - the Peers section, if it is a new component; else nothing
- `changelog.d/1378.md` - new, `kind: feature`: a main daemon keeps the cloud copies of its peers with no Google Drive
  (sends their vaults, restores into their checkouts)

<!-- STAGE 5: order -->
**Order of operations:**
1. Write the Rust tests of C5.1–C5.3 (a fake peer per state, as `routes/api_fleet/tests.rs` serves one) and the UI
   tests of C5.4–C5.9 over the fixtures.
2. `peer_rows.rs` and the space relay; regenerate the fixtures with `UPDATE_GOLDEN=1`.
3. `wb-cloud-peers.ts`, its `DESIGN-SYSTEM.md` entry first if it is a new component, the markup, the removal of the
   per-peer connect rows.
4. The modal line and the attention kind; the restore targets and the `daemon_id` bodies.
5. The changelog fragment.

<!-- STAGE 5: checks -->
**Checks:**
- C5.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(each_peer_cloud_state_has_its_row)'`
  Claim: five fake peers (served, own connection, held by another main, no answer, 404) give the five `cloud.state`
    values, and `sent-by` names the holder by its peer name
- C5.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_switch_of_a_peer_is_written_on_the_peer)'`
  Claim: `POST /api/cloud-storage/space {"vaults": true, "daemon_id": <peer>}` sets the peer's own switch and leaves
    this daemon's switch off
- C5.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_switch_for_an_unknown_peer_is_not_found)'`
  Claim: a space body with a `daemon_id` that is no peer answers 404 and writes nothing
- C5.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the peers section shows each peer state)`
  Claim: over the fixture, the five rows read "Sent at …" (or "Failed: …" / "Pending"), "Uses its own Google Drive",
    "Sent by …", "Did not answer" and "Update this peer to send its vaults", and no row has a Connect button
- C5.5 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the switch of a peer posts its daemon id)`
  Claim: turning a peer's switch on posts `{"vaults": true, "daemon_id": <peer>}`
- C5.6 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the vault modal says since when a change is pending)`
  Claim: a `cloud` object with `pending_since` shows "Pending since" and the time
- C5.7 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the attention list shows a vault that nobody sent for a day)`
  Claim: a `cloud-no-sender` row names the checkout and says that no daemon sends its vault
- C5.8 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the restore targets name the host of each peer checkout)`
  Claim: over the fixture, a peer target reads "repo on host" (its repo name, the word on, its host name) and a local
    one only its repo name
- C5.9 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: an install into a peer checkout posts its daemon id)`
  Claim: installing into a peer target posts `daemon_id` with the copy, the version and the repo
- C5.10 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragments, with `changelog.d/1378.md`, pass the check
Verify script: `docs/plans/peer-cloud-1378-verify-stage-5.py`

<!-- STAGE 5: manual -->
**Manual verification (if any):** none
<!-- END STAGE 5 -->
---
