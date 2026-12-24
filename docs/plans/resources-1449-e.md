# Resources E (#1454): warnings for short memory and a nearly full disk - Staged Execution Plan

<!-- scaffolded 2026-12-22 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/resources-1449-e.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/resources-1449-e-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/resources-1449-e.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/resources-1449-e.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/resources-1449-e-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/resources-1449-e/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/resources-1449-e.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/resources-1449-e.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close resources-1449-e with end-to-end summary`, so the tree ends clean.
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
- Worktree root: `C:/Dev/ralphy/worktrees/` — `.gitignore` already ignores `/worktrees/`. The Ralphy guard
  hook refuses `git worktree add` from Bash: create a tree from PowerShell with backslash paths
  (`git worktree add C:\Dev\ralphy\worktrees\<tree-name> -b <new-branch> <base-commit>`).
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
- Reviewer: deep  # program of 9 PRs, 32 stages, a peer wire contract and native readers on three
  systems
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
`chore(plans): land resources-1449-e staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase E of the program `docs/plans/resources-1449.md` (epic #1449, issue #1454; ADR-0107 D9 and D12, ADR-0085 D10-D14).
It starts from phase C's tip (the program's `## Context`, Branches and trees). Two new kinds of attention request,
raised with no page open: short memory and a nearly full disk.

**Built on phase C.** C creates the crate `crates/ralphy-machine` (CPU, memory, the previous reading of each counter),
the daemon's machine module (`crates/ralphy-daemon/src/machine.rs` and `machine/`, which owns a `sampler::Sampler` of
phase A with a permanent 5 s hold of CPU and memory), the `machine` channel (`mux/kinds/machine.rs`) and the ADE meter
store and load summary (`wb-machine-store.ts`, `wb-machine-summary.part.html`). These names are the program's plan; before
launching Stage 1 the parent reads C's final tree (`git show --stat` of C's stage commits) and corrects a path in a
`Files:` line that drifted (a consequence, logged in the run log, not a scope ruling). Phase D (peer meters) runs
beside this phase on its own branch; the two share no file of this plan.

**Decisions settled here** (the stages build them):
- The **memory state** (CONTEXT.md term) is a pure function in `ralphy-machine`: `MemoryState { level: Level { Normal,
  Low, Short }, short_of: Option<ShortOf { Physical, Commit, Swap }> }`, computed from the previous state and a
  `MemoryInputs` value (the reading of C plus two inputs this phase adds: the Windows low-memory notification and the
  macOS `kern.memorystatus_vm_pressure_level`). The table is ADR-0107 D9; a level is entered at its limit and left 5
  points below it. PSI is not an input.
- **Volumes**: `ralphy-machine` lists the mounted volumes with their free and total bytes and keeps only local fixed
  ones (no network, removable, read-only, snap, `squashfs`, `tmpfs`, system volume; in WSL no `/mnt/<letter>` drive
  of Windows). The filter is a pure function over a recorded list per system; the native list is behind `#[cfg]`.
- **Warnings** live in the daemon's machine module, `machine/warnings.rs`: the 30 s rule for memory, and per volume
  the disk limits (opens under 5 % **and** under 5 GB free; ends above 10 % **or** above 10 GB). They are policy, not
  facts, so they are not in the crate. The machine module adds a permanent hold of the volumes metric at 60 s.
- **Attention**: two `attention::Kind` variants, `MemoryShort` and `DiskNearlyFull` (wire `memory-short`,
  `disk-nearly-full`), not dismissable. Their requests come from a static source in the machine module
  (`machine::WARNINGS.requests()`, the pattern of `worktree_notices::NOTICES`), chained last in `attention::list`.
  Ids: `machine-memory` and `machine-disk:<mount>`. `name` holds the machine's name (the daemon identity's `name`,
  else the host name), `detail` the resource: `physical memory`, `commit` or `swap`; for a disk
  `<mount> has <free> free (<n> %)`. `vendor` is empty, `repo`, `console`, `run`, `issue` are `None`.
- **Telegram**: `what()` gives `Some("is short of memory")` and `Some("has a nearly full disk")`; `subject_of()` gives
  `The machine "<name>"`. So a message reads `The machine "box" is short of memory: commit`. No process is named:
  the request holds none. A peer's request reaches the main daemon by the existing join (`from_peer`).
- **ADE action** (P9): a new `AttentionAction` value `"machine"`; the row sends `workbench:machine-open` with
  `{ daemon: string | null }` (the id prefix of a peer's request, `null` for this daemon), and phase C's load summary
  opens for that machine. Phase F changes the listener to open the Resources tab.

Known risk, not changed here: an older main daemon reading a newer peer's `?local=1` list fails on an unknown kind
and names the peer as unanswered, as it did for the cloud kinds of ADR-0103. Both run the same version in a fleet
updated together; the peer protocol version stays 7 (P1).

Out of scope: ADR-0083's memory trigger (it will read the same state); a CPU warning; warnings the operator sets.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.1-C1.4 (inputs out of range: a total of 0 gives an unknown state, never a level)
- failure modes: C1.7 — a volume whose free space cannot be read is left out of the warning, logged once; existing: a failed sample is logged by the sampler
- idempotency / retry: C2.2, C2.4 — one request per episode, same id and `since` while open; existing: a failed send is tried again by `Sender`
- authorization: C2.5 — the requests cannot be dismissed; existing: the attention routes and their guard
- concurrency / ordering: existing: the attention tick reads the static source each 3 s under its mutex, as `NOTICES`
- data lifecycle: not in scope — the warnings live in memory and end with the daemon (D7, D12)
- external-dependency failure: C2.7 — a peer that does not answer keeps its sent ids (existing `Sender`); Telegram failures are the existing path
- state transitions: C1.4, C2.1-C2.4 — normal/low/short with hysteresis; memory and disk requests open and end by their limits
- observability: C1.7 log line; existing: the attention list itself and `attention.dirty` pushes

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Two wire kinds** — shape: `memory-short` and `disk-nearly-full` in `GET /api/attention`, ids `machine-memory` and
  `machine-disk:<mount>`. Rejected: one kind `machine` with the resource in `detail` — the page and Telegram need
  each kind's own words and the issue names two kinds.
- **The machine name in `name`** — shape: `AttentionRequest.name` carries the machine's name for these kinds.
  Rejected: a new field `machine` — every reader (page, peer join, Telegram) already carries `name`, and a new
  field changes the shape an older main parses.
- **One open event for the machine** — shape: `workbench:machine-open` with `{ daemon: string | null }`.
  Rejected: the row opening the summary itself — phase F must change the target to the Resources tab in one place.

## Alternatives considered
- Four stages (memory state, volumes, daemon, ADE): rejected — the two crate pieces are under 25k tokens together,
  share `lib.rs`, and one would wait for the other anyway.

## Global conventions
Stage gates: while working, run only the stage's named proofs (`cargo nextest run -p <crate> --locked -E
  'test(<name>)'`, `node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`). Before the commit, the whole
  suite of each crate the stage changed (Known traps). After the commit, the verify script runs ONE
  `cargo run -q -p xtask -- gate --fast` (8–14 min on Windows: every lint row, clippy for Linux through
  `cargo-zigbuild`, the UI suite, the daemon's source pins); a stage that changes macOS code also runs
  `cargo clippy --target x86_64-apple-darwin -p <crate> --locked --all-targets -- -D warnings` with
  `CARGO_TARGET_DIR=target/mac-clippy` (the target is installed; nothing links, so no SDK is needed). Then the proof
  runs: `cargo nextest run -p <crate> --locked --retries 2`. At integration the parent re-runs the proofs
  (`STAGED_PLAN_PROOFS_ONLY=1`) but not the gate when the stage's gate log at the same commit is green (the operator
  approved this on 2026-12-06); a cherry-picked stage keeps the full gate.
- Final gates: `cargo run -q -p xtask -- gate --fast`, then the Windows suite `cargo nextest run --workspace --locked
  --retries 2` and `cargo test --doc --workspace --locked`, then `cargo run -q -p xtask -- changelog --check`
  (AGENTS.md: the local run is the only Windows test before a merge; a pull request runs the Linux suite).
- Known traps:
  - Size: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines; a `.rs` or `.ts` line at most 100 characters.
    A file a stage grows near the cap is split first, in its own commit that changes no behavior (ADR-0022; ADE
    modules by ADR-0073), with the subject `refactor(<crate>): split <file> by <responsibility>`. New tests go into
    a new sibling file when the old one is near the cap. Measure with `wc -l` first.
  - Complexity: a production function scores at most 10 (`cargo run -q -p xtask -- complexity --check --base main`;
    oxlint for TypeScript); no new exception line.
  - Rust baseline (AGENTS.md): no `unwrap`/`expect` on a recoverable path, no `let _ =` on a `Result`, lowercase
    errors with `.context()`; a closed set is an `enum` matched exhaustively. `unsafe_code` is denied in the
    workspace: each FFI call site carries `#[expect(unsafe_code, reason = "...")]` and a `// SAFETY:` line, as
    `ralphy-proc-util` does today.
  - Platform code: a parser of system data (`/proc` text, a `sock_diag` dump, `pcblist_n` records, a recorded
    Windows table) is a pure function compiled on every platform, so the Windows suite runs the Linux and macOS
    parsers on recorded data in `tests/fixtures/`. Only the native call is behind `#[cfg(...)]`. A native read is
    checked by the one `#[ignore]` probe of the crate (`tests/probe.rs`, program P11), which a person runs on
    that system; extend that test, never add a second ignored test.
  - Every new test is seen red alone: one production mutation, only the new test fails, revert, and a line `red:
    <file> <mutation> fails <test>` in the commit body.
  - Before the commit, run the whole suite of each crate the stage changed (`cargo nextest run -p <crate> --locked
    --retries 2`, and `-p xtask` when a ratchet moved): a registry pin slipped before when only the named proofs ran.
  - Load-flaky tests fail under parallel load and pass alone, on `main` too: `tests::console_usage::*`,
    `repo_facts_reads`, the mux flood test, the UI tests of `worktree.add`, Run scripts and `wb-console-frames`.
    `--retries 2` absorbs them; name one that passed only on a retry in the report.
  - Ratchets that a new module, reply or verb moves: `reply_fields` (`FLAT_REPLIES`), `failure_free_text`,
    `markup_bindings`, the source pins of `src/tests/shell_modules.rs` (a new ADE module), `peer_reply_pin` (a page
    type it lists moves its hash; `PEER_PROTOCOL_VERSION` stays 7), `every_kind_is_read_from_its_name`
    (`mux/kinds.rs`), `vendored_files_match_the_manifest`, `every_ui_test_file_is_imported_by_the_barrel`.
  - ADE: a new `.ts` module, never `.js`; `import type`; the markup holds bindings only; a reply is typed through
    `apiFetch` and a socket frame through `socketFrame` (`wb-api.ts`); no `any`, no cast; a new `*.test.mjs` runs
    only when `ui-tests/index.mjs` imports it and a new component is listed in `MODULE_COMPONENTS`
    (`ui-tests/harness-components.mjs`); a new component or icon gets its `docs/DESIGN-SYSTEM.md` entry first; UI
    text follows ADR-0065 §10; names and paths of processes go through `wb-html.ts` as text; jscpd fails a new
    duplicated block. The class prefix `meter-*` belongs to the Spend bars: the header meter uses `machine-meter-*`.
  - Text a user reads never cites an ADR or an issue and uses plain, literal English; cite the ADR in a `//` comment.
  - A changelog fragment `changelog.d/<issue>.md` per phase (`changelog.d/README.md`); a refactor is `kind: internal`.
  - Line endings: write every file with LF; CRLF failed oxfmt before (a CRLF copy under `eol=lf`: `git rm --cached
    <f>` then `git checkout <f>`). Write files with the editor tool, never a Bash heredoc. When `oxfmt` fails, the
    first command of its log without `--check` writes the format.
  - Judge a command by its exit code, never through `| tail`. `gh` in Bash: `unset GH_TOKEN` first.
  - Never stop a process by its name: the operator's own daemon runs on this machine, and a WSL peer daemon runs in
    WSL. Stop only a PID your script started. Never run `scripts/update-ralphy.ps1` and never restart the WSL peer.
    A daemon a check starts uses a scratch store (`RALPHY_DAEMON_DIR` set to a temp dir) and port 0.
  - Disk: each tree's `target/` grows to about 30 GB. The parent deletes an integrated stage tree's `target/` before
    it removes the tree.
  - Subagents read the AGENTS.md of the session start: this list carries the rules that matter here.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**daemon**, **peer**, **local
  fleet**, **socket channel**, **memory state**, **engine container**, **process registry**, **attention request**,
  **detached fence**). No command line and no environment of any process is read (no `cmdline`, `environ`,
  `KERN_PROCARGS2`, `ProcessCommandLineInformation`). No spawned process reads a machine fact (no `Command::new` in
  `ralphy-machine`). No privilege is asked for. No action on another process. A value the system does not let Ralphy
  read is unknown, shown as "—" with a tooltip, never 0. `sysinfo` is never a dependency. The public Rust API of each
  crate keeps its paths (add or re-export, never move). Where the code and ADR-0107 differ, the ADR wins unless the
  program's `## Context` records a decision (`docs/plans/resources-1449.md`).
- Commit style: one commit per stage, holding the code and its report
  `resources-1449-e-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: phase E runs in its phase tree on branch `feat/1454-machine-warnings` (the program's `## Context` names
  its base). The plan and verify scripts are tracked, so every tree has them. An isolated stage gets its own worktree
  of the phase tree's `HEAD` under the Worktree root. Every shell in a tree runs with `CARGO_TARGET_DIR` unset (the
  verify scripts set it to `<tree>/target`), so two trees never share a target dir. No other setup.
- Shared runtime: no test binds a fixed port: a daemon or a fake peer a test starts binds `127.0.0.1:0`, with its own
  temp `RALPHY_DAEMON_DIR` or store, and is stopped through its handle. No proof touches `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Resources E (#1454): warnings for short memory and a nearly full disk.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/resources-1449-plan/docs/plans/resources-1449-e.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/resources-1449-plan
Branch: feat/1454-machine-warnings
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11 (win32), Git Bash for shell commands  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/resources-1449-e-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/resources-1449-e-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/docs/plans/logs/resources-1449-e-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-resources-1449-e-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/resources-1449-e_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-machine/src/lib.rs` (phase C) | 1 |
| `crates/ralphy-machine/src/memory.rs` (phase C) | 1 |
| `crates/ralphy-daemon/src/machine.rs` (phase C) | 2 |
| `crates/ralphy-daemon/src/attention.rs` | 2 |
| `crates/ralphy-daemon/src/attention/telegram.rs` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-attention.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/globals.d.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` (phase C) | 3 |

## End-to-end verification (after final stage)
- Manual: on the operator's Mac (macOS 12, Intel) and the Ubuntu 20.04 peer, run the `#[ignore]` probes of Stage 1
  (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`) and paste the memory state and the kept volumes into the PR.
- Manual: fill a scratch volume below 5 % and 5 GB (a small VHD or loop file) on one machine and see the request in
  the ADE within 60 s and on Telegram two minutes later with the page closed; free it and see the request end.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Memory state and local fixed volumes | judgment | extended | opus | 9/9 | 653f8a574 | integrated | stage-1 report |
| 2 | Two attention kinds, warnings, Telegram | judgment | extended | opus | 10/10 | c52392506, 896d8120d | integrated | stage-2 report |
| 3 | The two attention rows in the ADE | standard | standard | sonnet | 5/5 | 4c12051ce | integrated | stage-3 report |
| review | Deep reviewer, pass-with-fixes (F-1..F-3 fixed) | - | - | opus | - | 253692cb7 | closed | reports/resources-1449-e_reviewer_001.md |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The memory state and the local fixed volumes of a reading
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Two decision tables with hysteresis over three systems, two new native inputs (a Windows
  notification handle, a macOS sysctl) and a volume filter whose cases differ per system.
<!-- STAGE 1: size -->
**Size:** ~14k tokens (C's `lib.rs`, `memory.rs`, `Cargo.toml`, ADR D9/D12, research sections: ~35 KB / 2.5)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1454
<!-- STAGE 1: scope -->
**Scope:** `ralphy-machine` computes the memory state of a reading and lists the local fixed volumes with their free
  space, on the three systems, tested on recorded data.
**Commit subject:** `feat(machine): the memory state and the local fixed volumes of a machine (#1454)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-machine/src/memory_state.rs` - (new) `MemoryState`, `Level`, `ShortOf`, `MemoryInputs`, the pure
  function with the D9 table and 5-point hysteresis
- `crates/ralphy-machine/src/memory_state/tests.rs` - (new) the tables of cases per system (C1.1-C1.4)
- `crates/ralphy-machine/src/memory.rs` - the reading gains the two inputs: Windows low-memory notification
  (`CreateMemoryResourceNotification` once, `QueryMemoryResourceNotification` per read) and macOS
  `kern.memorystatus_vm_pressure_level`
- `crates/ralphy-machine/src/volumes.rs` - (new) `Volume { mount, total, free, .. }`, the pure filter, the native
  lists behind `#[cfg]` (`GetLogicalDriveStringsW`, `GetDriveTypeW`, `GetVolumeInformationW`, `GetDiskFreeSpaceExW`;
  `/proc/self/mountinfo` + `statvfs`; `getmntinfo` + `statfs`)
- `crates/ralphy-machine/src/volumes/tests.rs` - (new) the filter on recorded lists (C1.5-C1.7)
- `crates/ralphy-machine/tests/fixtures/volumes/` - (new) recorded volume lists: `linux-mountinfo.txt` (WSL and Ubuntu
  20.04 shapes), `windows-drives.json`, `macos-mntinfo.json`
- `crates/ralphy-machine/src/lib.rs` - `pub mod memory_state; pub mod volumes;` and re-exports
- `crates/ralphy-machine/Cargo.toml` - `windows-sys` features for the memory notification and volume calls, if C did
  not enable them
- `Cargo.lock` - only if the `windows-sys` features change it
- `crates/ralphy-machine/tests/probe.rs` - (parent ruling 2026-12-22, program P11) the one ignored test of
  the crate calls two plain helpers, `probe_memory_state_on_this_machine` and `probe_local_volumes`, that
  print and check the native reads; no new `#[ignore]` test, `IGNORED_TESTS` stays 16

<!-- STAGE 1: order -->
**Order of operations:**
1. Read phase C's `memory.rs` and `lib.rs`: reuse its reading type for `MemoryInputs`.
2. Write `memory_state/tests.rs` from C1.1-C1.4 as tables of cases (state before, inputs, state after); see them fail
   to build.
3. Write `memory_state.rs` until they pass; then add the two native inputs to `memory.rs` with the helper
   `probe_memory_state_on_this_machine` in `tests/probe.rs`.
4. Record the three volume fixtures (WSL rows from `/proc/self/mountinfo` of this machine's WSL are allowed; write the
   Ubuntu 20.04, Windows and macOS rows from the research files and the man pages they cite), write `volumes/tests.rs`
   (C1.5-C1.7), then `volumes.rs` with the helper `probe_local_volumes` in `tests/probe.rs`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_windows_memory_state_follows_its_table)'`
Claim: Windows table (8 cases): notification → low of physical memory; commit 90 % of its limit → low of commit;
    commit 95 % → short of commit; available physical under 5 % → short of physical memory; all others normal
- C1.2 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_linux_memory_state_follows_its_table)'`
Claim: Linux table (6 cases): available memory plus free swap under 10 % of memory → low, under 5 % → short, short of
    swap when swap exists and is under its limit, else of physical memory
- C1.3 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_macos_memory_state_follows_the_pressure_level)'`
Claim: macOS: pressure level warn → low, critical → short, normal → normal (3 cases)
- C1.4 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_level_is_left_five_points_below_its_limit)'`
Claim: a level entered at 90 % stays at 86 % and leaves at 84.9 % (5 points), for both limits
- C1.5 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_linux_volume_filter_keeps_local_fixed_volumes)'`
Claim: the Linux filter keeps `/` and `/home` (ext4) and drops tmpfs, squashfs, a snap mount, a read-only mount, nfs,
    and the WSL `/mnt/c` drive of Windows
- C1.6 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_windows_volume_filter_keeps_local_fixed_volumes)'`
Claim: the Windows filter keeps fixed `C:` and `D:` and drops removable, remote, CD-ROM, read-only and a volume with
    no letter
- C1.7 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_macos_volume_filter_keeps_local_fixed_volumes)'`
Claim: the macOS filter keeps the data volume and drops the read-only system volume, devfs, autofs and a network mount
- C1.8 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_reading_with_no_total_has_no_memory_state)'`
Claim: a total of 0 bytes of memory gives no level (unknown), never normal
- C1.9 · Proof: `V.assert_grep_nonzero(r'fn probe_local_volumes', ['crates/ralphy-machine/tests/probe.rs'])`
Claim: the one ignored probe of the crate reads the volumes and the memory state
Verify script: `docs/plans/resources-1449-e-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** Run the probes on this Windows machine and in WSL; paste their output in the report.
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Two attention kinds, their warnings and their Telegram text
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A new attention source with timing rules (30 s, 60 s, hysteresis), two exhaustive enums and the
  Telegram text that must never name a process; the peer path must keep working.
<!-- STAGE 2: size -->
**Size:** ~48k tokens (attention, Telegram, peer join, notices, their tests, C's machine module: ~120 KB / 2.5)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1454
<!-- STAGE 2: scope -->
**Scope:** Short memory for 30 s and a nearly full local disk each open a live attention request with no page open,
  which ends by itself, reaches Telegram with the machine and the resource, and joins from a peer.
**Commit subject:** `feat(daemon): short memory and a nearly full disk open attention requests (#1454)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/machine/warnings.rs` - (new) `WARNINGS` static, the 30 s memory rule and the disk limits
  per volume, `requests()`
- `crates/ralphy-daemon/src/machine/warnings/tests.rs` - (new) C2.1-C2.4, C2.10 with recorded readings and a fake
  clock
- `crates/ralphy-daemon/src/machine.rs` - (phase C) feed each 5 s reading to the memory rule; a permanent 60 s hold of
  the volumes metric feeds the disk rule
- `crates/ralphy-daemon/src/attention.rs` - `Kind::MemoryShort`, `Kind::DiskNearlyFull`, not dismissable; `list`
  chains `machine::WARNINGS.requests()`; the id list of the doc comment
- `crates/ralphy-daemon/src/attention/telegram.rs` - `what()` and `subject_of()` for the two kinds
- `crates/ralphy-daemon/src/attention/telegram/tests.rs` - C2.6
- `crates/ralphy-daemon/src/attention/telegram/peer_tests.rs` - C2.7 with the existing `fake_peer`
- `crates/ralphy-daemon/src/attention/tests.rs` - C2.8 (`from_peer` keeps the two kinds and prefixes the id)
- `crates/ralphy-daemon/src/routes/api_attention/tests.rs` - C2.5 (dismiss answers 409)
- `crates/ralphy-daemon/ui-tests/fixtures/api-attention--memory-short.json` - (new) golden reply, C2.9
- `crates/ralphy-daemon/ui-tests/fixtures/api-attention--disk-nearly-full.json` - (new) golden reply
- `changelog.d/1454.md` - (new) one sentence: short memory and a nearly full disk open an attention request
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` - (parent ruling 2026-12-22) one test reads
  `fixture("api-attention--memory-short")` and `fixture("api-attention--disk-nearly-full")` and asserts
  their kind, id and `dismissable: false`, so the shared-reply ratchet finds a reader before Stage 3

<!-- STAGE 2: order -->
**Order of operations:**
1. Write `machine/warnings/tests.rs` from C2.1-C2.4 and C2.10 (readings 5 s apart through a fake clock; the volumes
   metric of the machine sampler with no channel open); see them fail.
2. Write `machine/warnings.rs` and wire it in `machine.rs` until they pass.
3. Add the two kinds to `attention.rs` (the compiler lists every exhaustive match: `dismissable`, `what`,
   `subject_of`), then C2.5-C2.8 and the two golden replies with `UPDATE_GOLDEN=1` (C2.9).
4. Add the changelog fragment.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(memory_short_for_thirty_seconds_opens_a_request)'`
Claim: memory short in every reading for 25 s opens nothing; at 30 s one request `machine-memory` with detail `commit`
    opens
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_memory_request_ends_only_when_the_level_is_normal)'`
Claim: the open memory request stays while the level is low and ends at the first normal reading
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_disk_opens_a_request_under_five_percent_and_five_gb)'`
Claim: a volume at 4 % of 1 TB free (40 GB) opens nothing; at 4 % of 100 GB (4 GB) it opens `machine-disk:<mount>`
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_disk_request_ends_above_ten_percent_or_ten_gb)'`
Claim: an open disk request stays at 8 % and 8 GB free and ends at 11 GB free
- C2.5 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(dismissing_a_machine_request_is_refused)'`
Claim: `POST /api/attention/dismiss` of a machine request answers 409
- C2.6 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_machine_request_sends_the_machine_and_the_resource)'`
Claim: the Telegram text of a memory request is `The machine "box" is short of memory: commit`
- C2.7 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_peer_memory_request_is_sent_with_the_peer_machine_name)'`
Claim: a peer's memory request is sent by the main daemon with the peer machine's name
- C2.8 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_peer_machine_request_reaches_the_main_list)'`
Claim: `from_peer` keeps a machine request for the page with its id `<daemon_id>/machine-memory`
- C2.9 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_attention_reply_of_a_machine_request_keeps_its_fields)'`
Claim: the reply of `GET /api/attention` with a memory request matches its golden fixture
- C2.10 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_disk_check_runs_every_minute_with_no_reader)'`
Claim: with no channel open, the volumes metric is read once per 60 s
Verify script: `docs/plans/resources-1449-e-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The two attention rows in the ADE
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Three exhaustive switches and one new action inside an existing component; the target of the
  action is phase C's summary.
<!-- STAGE 3: size -->
**Size:** ~27k tokens (attention modules and test, `globals.d.ts`, C's summary, fixtures: ~66 KB / 2.5)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1454
<!-- STAGE 3: scope -->
**Scope:** The attention list shows the two machine requests with their own words and no Dismiss, and a click opens
  the load summary of that machine.
**Commit subject:** `feat(ade): the attention rows of short memory and a nearly full disk (#1454)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - the two kinds in `AttentionKind`, `kindText`, `actionOf`,
  `dotOf`; `AttentionAction` gains `"machine"`
- `crates/ralphy-daemon/assets/ui/wb-attention.ts` - `actionTitle` and `act` for `"machine"`: send
  `workbench:machine-open`
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the event `workbench:machine-open` with `{ daemon: string | null }`
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` - (phase C; parent ruling: no `wb-machine-meter.ts`
  exists, the `machine` store holds the view methods) listen to `workbench:machine-open` and open the
  summary of that machine
- `crates/ralphy-daemon/ui-tests/wb-attention-machine.test.mjs` - (new) C3.1-C3.5 over the golden fixtures
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file

<!-- STAGE 3: order -->
**Order of operations:**
1. Write `wb-attention-machine.test.mjs` from C3.1-C3.5, reading the fixtures of Stage 2 through `fixture(...)`;
   import it in `index.mjs`; see it fail.
2. Add the kinds and the action until it passes. UI text: `Short of memory`, `A disk is nearly full`, row tooltip
   `Show the load of this machine` (ADR-0065 §10).

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `node --test --test-name-pattern="machine rows name short memory and a full disk" crates/ralphy-daemon/ui-tests`
Claim: the rows read `Short of memory` and `A disk is nearly full` with the detail of the request
- C3.2 · Proof: `node --test --test-name-pattern="a peer machine row opens that machine" crates/ralphy-daemon/ui-tests`
Claim: a click on a peer's row sends `workbench:machine-open` with the peer's daemon id
- C3.3 · Proof: `node --test --test-name-pattern="a local machine request opens this machine" crates/ralphy-daemon/ui-tests`
Claim: a click on this daemon's row sends `workbench:machine-open` with `daemon: null`
- C3.4 · Proof: `node --test --test-name-pattern="a machine request row has no Dismiss" crates/ralphy-daemon/ui-tests`
Claim: a machine request row has no Dismiss
- C3.5 · Proof: `node --test --test-name-pattern="machine-open opens the load summary of that machine" crates/ralphy-daemon/ui-tests`
Claim: `workbench:machine-open` opens the load summary under that machine's header
Verify script: `docs/plans/resources-1449-e-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---
