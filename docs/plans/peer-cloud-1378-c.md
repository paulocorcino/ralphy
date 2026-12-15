# Peer cloud copies 3/5: Settings, Cloud storage gets a Peers section (#1381) - Staged Execution Plan

<!-- scaffolded 2026-12-14 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/peer-cloud-1378-c.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/peer-cloud-1378-c-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/peer-cloud-1378-c.md <N> <event> "<detail>"
   ```
   Events: `queued` (ready, waiting for a free slot), `launched` (tree, branch,
   brief path, and the executor's handle for the subagent — its id or output
   file), `returned`, `verifying` (integration gates started), `integrated`
   (SHA, once every gate is green), `red`, `stalled` (launched, then silent past
   the window), `retry`, `halted`. After a compaction, a resume, or any doubt
   about what is in flight, read the run log and `git worktree list` before
   the next action; a conversation summary is not a source.
2. Run Stage 0 (Pre-flight) yourself. A red baseline aborts.
3. **Launch the frontier.** A stage is *ready* when every stage its
   `Depends on:` names is integrated green. Launch ready stages longest
   `chain` first (the gate's stage index), then in plan order, up to
   `Concurrency` in flight, each as a fresh subagent (`## Executor adapter`);
   log `launched`, or `queued` when no slot is free:
   - prompt: the one line printed by
     `python3 -B docs/plans/_verify.py brief docs/plans/peer-cloud-1378-c.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/peer-cloud-1378-c-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/peer-cloud-1378-c/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/peer-cloud-1378-c.md <N>`:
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
     tree, then `git worktree remove --force <dir>` and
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/peer-cloud-1378-c.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close peer-cloud-1378-c with end-to-end summary`, so the tree ends clean.
   Then list the externally-blocked items with reopen criteria and, under
   `stash-authorized`, name the stash ref to `git stash pop`.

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
- Reviewer: light  # the consent switch of a peer is written from another daemon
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
`chore(plans): land peer-cloud-1378-c staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase C of program `peer-cloud-1378`, issue #1381 (PRD #1378). Decision: ADR-0103 amendment of 2026-12-14 ("Settings →
Cloud storage shows the main daemon's connection and, below it, the peers that use it"). Base: the tip of phase B;
branch `feat/1381-peer-cloud-settings`. Phase D runs beside it from the same base.

Facts read by the planner on 2026-12-14: `GET /api/cloud-storage` (`routes/api_cloud_storage.rs`, `state_route`)
answers `{local, peers: [{daemon_id, name, connection}]}`, each peer's `connection` read from its `?local=1` through
`PeerJoin::ask`. The page is `assets/ui/wb-cloud-storage.ts` (260 lines) with its markup in
`assets/ui/wb-settings-dialog.part.html` (312 lines; the `cloud-peer` rows), and `POST /api/cloud-storage/space
{"vaults"}` writes this daemon's switch. Phases A and B gave each peer `GET /api/cloud-storage/main/vaults`
(`vault_space`, `own_connection`, `main`, and per vault `state`, `sent_at`, `error`).

Decisions taken in planning:
- **One stage.** The reply and the page change together: a split would leave the page red between two commits,
  because the ui-tests read the golden fixture of `GET /api/cloud-storage`.
- **A peer row is one of five states**, from that peer's vault list (`peer.cloud` in the reply): `served`
  (`vault_space`, the vaults), `own-connection`, `sent-by` (another main holds the claim; its name from this daemon's
  peers folder, else its id), `no-answer` (the call failed), `update` (the peer answered 404). The row text: served →
  the summary of its vaults (any `failed` → "Failed: <error>"; else any `pending` → "Pending"; else the newest send →
  "Sent at <time>"; no send → "No vault sent yet"); own-connection → "Uses its own Google Drive" (no switch); sent-by →
  "Sent by <daemon>"; no-answer → "Did not answer"; update → "Update this peer to send its vaults".
- **The switch of a peer** is `POST /api/cloud-storage/space {"vaults": bool, "daemon_id": "<peer>"}`: the main daemon
  sends `{"vaults"}` to the peer's own route with the peer token and answers what the peer answered.
- **The peer rows lose Connect and Disconnect.** The route relay of a connect or a disconnect to a peer
  (`api_cloud_storage/peer.rs`) stays for now: no page sends it, and its removal is a separate change.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.3 (a space body with a `daemon_id` of no known peer is 404 and writes nothing)
- failure modes: C1.1 (`no-answer` and `update` rows)
- idempotency / retry: existing: the switch writes a bool, and the page reads the state again after a change
- authorization: existing: `/api/cloud-storage` routes sit behind the auth layer; the peer's own space route writes
  its switch, so the consent stays on the peer
- concurrency / ordering: not in scope — one write of one bool per click
- data lifecycle: C1.2 (the switch is stored on the peer, not on the main daemon)
- external-dependency failure: C1.1 (a peer that does not answer is `no-answer`)
- state transitions: C1.2, C1.5 (off → on, written on the peer, shown after the reply)
- observability: C1.4, C1.5 (each state has its own row text)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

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
  - Disk: each phase tree's `target/` grows to about 30 GB; the parent deletes it once the phase is closed and pushed.
  - Subagents read the AGENTS.md of the session start: this list carries the rules that matter here.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Main daemon**, **peer**, **Cloud
  storage**, **Storage provider**, **Cloud space**, **Cloud copy**, **Vault**, **Vault id**, **Checkout**, **store**;
  never "master", "primary", "hub", "sync" or "cloud store"). A daemon with its own connection sends by itself and is
  never watched by a main daemon. The peer's own vault space switch is the consent: with it off, the peer gives no
  vault bytes. The automatic calls between daemons carry only the encrypted `.ralphy.vault` bytes, the label of
  `meta.json` and states; the main daemon never sees a vault password or an entry, except in a restore the operator
  started (phase E). A main daemon sends only for its direct peers. The public Rust API of each crate keeps its paths
  (add or re-export, never move). Where the code and ADR-0103 (amendment 2026-12-14) or ADR-0072 D8 (amendment
  2026-12-14) differ, the ADR wins unless this plan records a decision.
- Commit style: one commit per stage, holding the code and its report `peer-cloud-1378-c-stage-{N}-report.md`; the
  End-to-end summary maps stage to SHA. A stage whose `Files:` line says `split first` makes that split commit before
  its stage commit, with the subject `refactor(<crate>): split <file> by <responsibility>`. Trailer: `Co-Authored-By:
  $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no
  trailer). The body carries one `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is made by the parent before Stage 1, from PowerShell (the Ralphy guard hook refused
  the Bash form of `git worktree add` in planning): `git -C C:\Dev\ralphy worktree add
  C:\Dev\ralphy\.claude\worktrees\peer-cloud-1378-c -b feat/1381-peer-cloud-settings feat/1380-peer-cloud-claim`. The
  plans and verify scripts are tracked, so the tree has them. Every shell in the tree runs with `CARGO_TARGET_DIR`
  unset (cargo then builds in `<tree>/target`; the verify scripts set it so), so two phases never share a target dir.
  A stage isolated inside the phase gets its own worktree from the phase branch, with the same rule.
- Shared runtime: no test binds a fixed port: a daemon or a fake peer a test starts binds `127.0.0.1:0`, with its own
  temp `RALPHY_DAEMON_DIR` or store, and is stopped through its handle. No proof touches `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Peer cloud copies 3/5: Settings, Cloud storage gets a Peers section (#1381).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/plan-peer-cloud/docs/plans/peer-cloud-1378-c.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\plan-peer-cloud/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\plan-peer-cloud/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/plan-peer-cloud
Branch: `feat/1381-peer-cloud-settings` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/peer-cloud-1378-c-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/peer-cloud-1378-c-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\plan-peer-cloud/docs/plans/logs/peer-cloud-1378-c-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-peer-cloud-1378-c-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/peer-cloud-1378-c_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` | 1 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows.rs` | 1 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows/tests.rs` | 1 |
| `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage.json` | 1 |
| `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-space.json` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-api.ts` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-cloud-peers.ts` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-settings.ts` | 1 |
| `crates/ralphy-daemon/src/tests/shell_modules.rs` | 1 |
| `crates/ralphy-daemon/ui-tests/wb-cloud-peers.test.mjs` | 1 |
| `crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs` | 1 |
| `crates/ralphy-daemon/ui-tests/wb-cloud-storage-reply.test.mjs` | 1 |
| `crates/ralphy-daemon/ui-tests/index.mjs` | 1 |
| `docs/DESIGN-SYSTEM.md` | 1 |
| `changelog.d/1381.md` | 1 |

## End-to-end verification (after final stage)
Manual, for the operator after the merge: Settings → Cloud storage on the Windows daemon shows one Google Drive block
and a Peers section; turning the WSL peer's switch on there shows it on in the WSL daemon's own Settings.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The Peers section of Settings, Cloud storage
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A reply that changes shape with its page in one commit, and a consent switch written on another
  daemon.
<!-- STAGE 1: size -->
**Size:** ~33k tokens (`api_cloud_storage.rs`, `api_cloud_storage/peer.rs`, `api_cloud_storage/tests.rs`,
  `peer/join.rs`, `wb-cloud-storage.ts`, `wb-settings-dialog.part.html`, two ui-tests, `wb-api.ts` route part)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1381
<!-- STAGE 1: scope -->
**Scope:** Settings → Cloud storage shows one connection and a Peers section with each peer's switch, written on the
  peer, and its state, with no per-peer connection rows.
**Commit subject:** `feat(daemon): a Peers section under the cloud storage connection`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` - the peer rows read each peer's vault list; `daemon_id` on
  the space route
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows.rs` - new: the five peer states from a peer's answer,
  and the relay of the switch
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer_rows/tests.rs` - new: the tests of C1.1–C1.3 and the fixture
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage.json` - regenerated
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-space.json` - regenerated if its reply changes
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the reply type of `GET /api/cloud-storage` and the space body
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` - the peer rows leave; the Peers section uses the new module
- `crates/ralphy-daemon/assets/ui/wb-cloud-peers.ts` - new: the row text of each state and the switch of a peer
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html` - the Peers section bindings in place of the
  `cloud-peer` rows
- `crates/ralphy-daemon/assets/ui/wb-settings.ts` - register the new component, if components are registered there
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - the source pin of the new module, if the pin lists modules
- `crates/ralphy-daemon/ui-tests/wb-cloud-peers.test.mjs` - new: the tests of C1.4 and C1.5
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs` - drop the per-peer connect tests
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage-reply.test.mjs` - the fields of the new reply
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test
- `docs/DESIGN-SYSTEM.md` - the Peers section, if it is a new component; else nothing
- `changelog.d/1381.md` - `kind: internal`: Settings shows the peers that use this daemon's Google Drive

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the Rust tests of C1.1–C1.3 (a fake peer per state, as `routes/api_fleet/tests.rs` serves one) and the UI
   tests of C1.4–C1.5 over the regenerated fixture.
2. `peer_rows.rs` and the space relay; regenerate the fixtures with `UPDATE_GOLDEN=1`.
3. `wb-cloud-peers.ts`, the markup, the removal of the per-peer connect rows; the changelog fragment.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(each_peer_cloud_state_has_its_row)'`
  Claim: five fake peers (served, own connection, held by another main, no answer, 404) give the five `cloud.state`
    values, and `sent-by` names the holder by its peer name
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_switch_of_a_peer_is_written_on_the_peer)'`
  Claim: `POST /api/cloud-storage/space {"vaults": true, "daemon_id": <peer>}` sets the peer's own switch and leaves
    this daemon's switch off
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_switch_for_an_unknown_peer_is_not_found)'`
  Claim: a space body with a `daemon_id` that is no peer answers 404 and writes nothing
- C1.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the peers section shows each peer state)`
  Claim: over the fixture, the five rows read "Sent at …" (or "Failed: …" / "Pending"), "Uses its own Google Drive",
    "Sent by …", "Did not answer" and "Update this peer to send its vaults", and no row has a Connect button
- C1.5 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the switch of a peer posts its daemon id)`
  Claim: turning a peer's switch on posts `{"vaults": true, "daemon_id": <peer>}`
- C1.6 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragments pass the check
Verify script: `docs/plans/peer-cloud-1378-c-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---
