# Containers F: images, volumes and networks, removal and pull (#1439, #1440, #1441) - Staged Execution Plan

<!-- scaffolded 2026-12-26 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/containers-1426-f.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/containers-1426-f-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/containers-1426-f.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/containers-1426-f.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/containers-1426-f-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/containers-1426-f/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/containers-1426-f.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/containers-1426-f.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close containers-1426-f with end-to-end summary`, so the tree ends clean.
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
- Concurrency: 1 — one stage at a time, in place.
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
- Reviewer: light  # verbs that delete data of the operator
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
`chore(plans): land containers-1426-f staged plan + verify scripts`: the plan, `_verify.py`,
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
Issues #1439, #1440 and #1441: the Images, Volumes and Networks lists, the removal of a container, a compose project or an
image, and the pull of an image. Read first: ADR-0105 D9, D10, D15, D16, D21
(`docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`). Builds on phases A to E; peers, audit, the refusal of a bearer
and the ephemeral console work already for what is added to their families.

What the investigation found, and what this phase does about it:
- **`/system/df` takes seconds,** so a volume has no size until "Measure sizes" asks (D21). Its call limit is 30 s, a constant
  of its own.
- **The dialog can be old when the operator confirms.** The daemon removes only what the dialog listed, checks it again, and
  leaves out what changed; it never adds to the list.
- **A removal has several steps and the engine has no undo.** The reply lists what is gone and what is not, with the reason.
- **"The container is stopped, then removed"** (mockup 13) agrees with "no force" (D16): a stop with its grace time, then a
  plain remove. A container that does not stop is not removed.
- **"Remove unused"** and a bulk prune are not in the issues and are not built.

Rulings of the parent after phases C to E (2026-12-27), where they changed what this plan was written on:
- **WSL containers: measure before the code.** A start through the engine's API inside the VM left `wslc` with a wrong state
  (ADR-0105 D4, research part F). Before Stage 3 writes a removal, measure on a check object what an API removal of a container,
  an image, a volume and a network leaves in the lists of `wslc`, and if the name and the port can be used again. Where the two
  disagree, the removal runs the `wslc` program with a fixed argv, as `wslc start` does. The same for the lists of Stage 1.
- **A removal never takes what the dialog did not show.** An anonymous volume is offered only when the container being removed
  owns it and no other container mounts it; a bind mount is never offered. The engine's flag that removes volumes with a
  container is not used: each volume goes by its own name, after the check.
- **Podman 3.4.4** differs from Docker in replies: its image in use, its pods (a pod's infra container is not offered alone) and
  its missing sizes are measured, not assumed.
- **`engine_text` and "More detail"** serve each new verb and each item that was kept; a bearer gets none (D17).
- **Peers:** the new reads and verbs go through the relay of phase D, with 55 s for a verb. A removal with many items that would
  pass the limit says what is known: gone, kept, unknown. An operation goes on when the page goes away (phase E).
- **Hidden values:** the history of an image goes through the same code as Origin (D17 with its limits), never a second one.
- **The whole cycle:** `tests/browser/containers/cycle_scenarios.py` gets the removal of the container and of its image from the
  page, in the place `step_removal` marks, on Docker, `wslc` and Podman. It is the operator's request.
- **Real engines hold objects of the operator,** anonymous volumes among them. A check makes named objects with the check label,
  removes only what has the name and the label, by ID, and compares the lists before and after. A database of the operator is read only.

Rulings after Stage 1 (measurements: `containers-1426-f-stage-1-report.md`):
- **The four counts** come from the lists that the read of Stage 1 gives, never from `/system/df`. A count that an engine did not
  give in time is absent, and the header shows no number for it, not 0. They are a read of their own, `kind=counts`, that the page
  asks for after it shows the containers: with the counts inside, the containers read went from 20 ms to 130 ms on Docker (its
  image list takes 95 ms). This replaces step 2 of Stage 2.
- **A volume's mount point** shows only when it is the engine's own `volumes/<name>/_data` folder. ADR-0105 D17 gets that line in
  Stage 2.
- **Label and option values stay hidden** (D17 wins over mockup 07); the compose project is a field of its own.
- **Aliases of a neighbor:** Docker's container list has none, so the Network tab of phase E showed none. Stage 2 reads them as the
  network detail of Stage 1 does, one rule for both, with a limit on the neighbors it asks for.
- **`wslc list -a` does not show a container made through the API inside the VM.** Stage 3 measures if `wslc` can remove such a
  container, and removes it through the API when it cannot.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C3.7 for a reference; the IDs of a confirmed list: C3.5
- failure modes: C3.6, C1.2
- idempotency / retry: an item that is already gone counts as removed: C3.6
- authorization: existing: every verb of the Engine class (phase C, C3.3; phase D, C2.2)
- concurrency / ordering: C3.5
- data lifecycle: this phase deletes data of the operator: C3.2, C4.1; nothing of Ralphy's own is stored
- external-dependency failure: a registry that refuses the login shows in the pull's console, in the CLI's own words
- state transitions: the selected object is removed: the pane says so: phase C, C2.1
- observability: C3.8, C1.3

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The lists are the same route** — `GET /api/containers?kind=images|volumes|networks`, joined and shaped as the containers
  are; no `kind` is the containers. An object's detail is `/api/containers/detail?kind=...`. Rejected: a route per list; four
  joins of one rule.
- **The removal plan** — `GET /api/containers/removal?daemon=&engine=&target=container|project|image&id=` answers `{ "items": [{
  "kind", "id", "name", "size"?, "offered", "selected", "why"? }] }`. The verbs take `{ "daemon"?, "engine", "target", "items":
  [{ "kind", "id" }] }` and answer `{ "removed": [...], "kept": [{ "kind", "id", "why" }] }`. Rejected: a verb that computes the
  list itself; it could remove what the operator never saw.
- **The verbs** — `engine.container.remove`, `engine.compose.remove`, `engine.image.remove`, `engine.volume.size`.
- **The pull's console** — `{ "console": 1, "engine_pull": { "engine", "reference" } }`, beside `engine_shell`. It has no token
  and no cleanup: its process ends with its client.

## Global conventions
- Stage gates: the verify script runs them once, after the commit: format, clippy of the changed crates, `oversized`,
  `complexity`, `lint-added`, `typos`, `jscpd`, the xtask ratchets, then the whole suite of each changed crate. A stage that
  changes the ADE adds the UI tests, `tsc`, `oxlint`, `oxfmt`, `stylelint`, `html-validate` and `ui-copy`. A stage with no Rust
  change runs only the daemon's pins on its source text (`source-pins`) and no other cargo suite. About 3 to 5 minutes on a warm
  tree (an estimate from the logs of the last programs). While working, run only the test you write and `cargo check` or `tsc`.
  Do NOT run `gate --fast`, `cargo doc`, the workspace suite or a browser check in a stage unless the stage says so. In a check,
  `nextest -p <crate> <test>` is short for `cargo nextest run -p <crate> --locked <test>`, and `ui-tests: <name>` for that named
  test of `node --test crates/ralphy-daemon/ui-tests`.
- Final gates: once per phase, by one command: `python -B docs/plans/_containers_checks.py final`. It runs `cargo run -q -p
  xtask -- gate --fast`, the Windows suite `cargo nextest run --workspace --locked --retries 2` and `cargo test --doc
  --workspace --locked`, and keeps their logs with the commit they ran on. `verify-all` then reads each check's test name from
  those logs and starts no test again. About 10 to 15 minutes.
- Stage 0 baseline: `python -B docs/plans/_containers_checks.py baseline`, and no other gate. It accepts the Final gates of the
  phase before when the code is the same.
- Known traps:
  - Size: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines, a `.rs` or `.ts` line at most 100 characters. A file
    marked `split first (N lines)` is split along a responsibility it has, as step 1, in its own commit that changes no
    behavior (`refactor(<crate>): split <file> by <responsibility>`, ADR-0022). New code goes in a new child module.
  - Complexity: a production function scores at most 10; each `#[cfg]` branch and closure counts. No exception line.
  - Rust baseline: no `unwrap` or `expect` on a recoverable path, no ignored `Result`, lowercase errors with `.context()`, a
    closed set is an `enum` matched exhaustively. The new crate needs no `unsafe`.
  - Every new test is seen red alone: one mutation of the production code fails only that test; revert it; write
    `red: <file> <mutation> fails <test>` in the commit body. A negative test has a control (docs/TESTING.md).
  - `CARGO_BIN_EXE_*` exists only in the integration tests of the crate that owns the binary. The daemon has its own small
    binary that includes the code of the fake engine (`One-way doors`).
  - A reply the page reads needs its golden in `ui-tests/fixtures/`, written by a Rust test through
    `crate::tests::golden::check` and read by a UI test through `fixture("<name>")`. `UNSHARED_BASELINE` does not grow.
  - A new `*.test.mjs` runs only when `ui-tests/index.mjs` imports it. A module that registers an Alpine component is listed in
    `src/tests/shell_modules.rs` (`SHELL_FAMILY`), in `ui-tests/harness-components.mjs` and has `ui-tests/<module>.test.mjs`.
  - ADE markup holds bindings only: one member read or one call, no ternary, no comment. A part is named once per page, and a
    part cannot name another part. Types come through `import type`; no `any`, no `as unknown as`.
  - A wide field list (a new `Verb`, a new field of `RouterDependencies`, `SessionInfo` or `mux::Ctx`) breaks literals in other
    files. Those one-line edits are consequences: make them and list them under `Deviations`.
  - Load-flaky tests pass alone and fail under load, on `main` too: the mux flood test, `fleet_console::peer_free_console`,
    `cloud_sender`, and the UI tests of `wb-console-checkout`, `wb-console-frames` and `wb-setup-bar`. Run a red one alone
    before you blame the stage, and name it in the report.
  - Text a user reads never cites an ADR or an issue, is one short line with a 1 to 3 word button, and says "container", not
    "engine container". The phase adds one `changelog.d/<issue>.md` (one sentence, at most 140 characters).
  - Write files with LF line endings and the editor tool; a Bash heredoc breaks backslashes. Judge a command by its exit code,
    never through `| tail`. In Bash, `unset GH_TOKEN` before `gh`.
- Invariants: `ralphy-containers` is the only crate that names `bollard` or builds a `docker`, `podman` or `wslc` command line,
  and it depends on no workspace crate but `ralphy-proc-util`. With no subscriber and no open view, a daemon starts no process,
  opens no engine connection and reads nothing. A failure to reach an engine is a state with a reason, never an empty list. No
  answer, log line or audit line holds a value outside the field list of ADR-0105 D17. No test reaches a real engine; a
  real-engine check is the one `#[ignore]` test of the crate's `tests/probe.rs`. English only, with the words of CONTEXT.md.
  Where the mockup or an issue differs from ADR-0105, the ADR wins, unless `## Context` records a decision.
- Branch: `feat/1439-containers-images`. The parent creates it at Stage 0 with `git switch -c`, in this tree, from the closing
  commit of phase E.
- Worktree setup: one tree for the whole program, `C:/Dev/ralphy/.claude/worktrees/containers-1426`, so the incremental build stays warm. Every shell runs
  with `CARGO_TARGET_DIR` unset and `CARGO_BUILD_JOBS=4` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is stopped
  through its handle. Real engines are shared with the operator: every object a check makes has the label
  `ralphy.check=1426` and a name that starts with `ralphy-check-`, and is removed by its ID. Never touch another container,
  image, volume or network, never restart Docker Desktop, never run `wsl --shutdown`.
- Machine: never stop a process by its name; the operator's own daemon runs here. Never run `scripts/update-ralphy.ps1`,
  never restart the WSL peer daemon, never run `cargo clean`. Never print the environment: it holds real secrets.
- Commit style: one commit per stage, holding the code and its report
  `containers-1426-f-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.

## Procedures
### ADE part
1. Read `docs/WORKBENCH-BUILD-GUIDE.md` and the DESIGN-SYSTEM.md sections of the components you use. Write the entry of a new
   component first (`docs/design-system/<name>.md` and its row in DESIGN-SYSTEM.md), then its code.
2. Look at the mockup image the stage names with the Read tool. It shows layout and states, not pixels or exact text.
3. Pure functions (grouping, filters, texts) go in a module with no Alpine; the component calls them. The markup calls the
   component.
4. Test through the real markup: `partMarkup`, `valueIn`, `runIn`, a golden `fixture(...)` and the socket fakes of
   `ui-tests/wb-daemon-fixture.mjs`. The model is `ui-tests/wb-resources-ports.test.mjs`.
5. Wire what is new, once: `main.ts`, `globals.d.ts`, `shell_modules.rs`, `harness-components.mjs`, `index.mjs`.

### Browser check
1. Extend `tests/browser/containers/wb_containers_1426.py`: a scratch daemon, the real engines of this machine, objects with the
   check label only. Never select, stop or remove a container without that label.
2. Take each screenshot the stage names at 1440x900 (and 390x844 for the phone) into `.ralphy/screenshots/containers-1426/`.
3. Read each screenshot beside its mockup and write the differences you keep, with the reason, in the stage report.
4. Run it once at the end of the stage. Fix what it shows, then run it again.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Containers F: images, volumes and networks, removal and pull (#1439, #1440, #1441).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/containers-1426-f.md` you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:/Dev/ralphy/.claude/worktrees/containers-1426/AGENTS.md`, `C:/Dev/ralphy/.claude/worktrees/containers-1426/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/containers-1426
Branch: feat/1439-containers-images
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/containers-1426-f-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/containers-1426-f-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/logs/containers-1426-f-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-containers-1426-f-pre"`; record stash ref in the log + parent summary.
   - integrate-existing: leave changes in place; list them in the log + parent summary.
   - abort-until-clean: abort the plan; user resolves manually.
3. Run every gate (build, lint, tests, etc.) on the resulting baseline.
   `run_gate()` already writes its own per-command log under `docs/plans/logs/`.
4. Red -> abort. Green, with the tree still clean (or matching the
   integrate-existing manifest) -> Stage 1.

## Reviewer gate (only if Reviewer != none)
The repo guard refuses a scratch tree, so the reviewer's fault injection runs in place, on the clean committed tree, and
each file is restored after its fault.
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
`docs/plans/reports/containers-1426-f_reviewer_<seq>.md`, `<seq>` from `001` per run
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
Files that more than one stage changes; every other file has one stage.

- `crates/ralphy-containers/`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/containers.rs`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/containers/`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/routes/api_containers.rs`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/routes/api_containers/`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/dispatch/engine.rs`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/dispatch/verb.rs`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/dispatch/verb/all.rs`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/dispatch/argv.rs`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/dispatch/tests/`: Stage 1, Stage 3
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs`: Stage 1, Stage 3
- `crates/ralphy-daemon/tests/containers/`: Stage 1, Stage 3
- `crates/ralphy-daemon/ui-tests/fixtures/`: Stage 1, Stage 3
- `crates/ralphy-daemon/assets/ui/wb-containers-objects.ts`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/wb-containers-objects.part.html`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/wb-containers-object-detail.part.html`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/wb-containers.part.html`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/index.html`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/main.ts`: Stage 2, Stage 4
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css`: Stage 2, Stage 4
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: Stage 2, Stage 4
- `crates/ralphy-daemon/ui-tests/`: Stage 2, Stage 4
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: Stage 2, Stage 4

## End-to-end verification (after final stage)
First the Final gates, on the clean tree after the last stage: `python -B docs/plans/_containers_checks.py final`. Then
`verify-all`, which reads their logs. Then what no gate proves:

Run the browser check of Stage 4 only if a commit after it changed the ADE. Then compare the lists of `docker ps -a`, `docker
volume ls`, `docker network ls` and `docker images` with those the check wrote at its start: only the objects with the check
label are different. Update the status of ADR-0105 and ADR-0106 to accepted, with the date, when the operator agrees; until then
list it for a person.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The images, volumes and networks of an engine | standard | standard | sonnet | 6/6 | `a7eb0ba51` | integrated | stage-1-report |
| 2 | The Images, Volumes and Networks lists | standard | standard | sonnet | 5/5 | `92c709bea` | integrated | stage-2-report |
| 3 | Removal verbs and the pull console | critical | extended | opus | 9/9 | `3b9d39c7f` | integrated | stage-3-report |
| 4 | The removal and pull dialogs | standard | standard | sonnet | 6/6 | `04614da0a` | integrated | stage-4-report |

Review: `reports/containers-1426-f_reviewer_001.md`, `pass-with-fixes` after a first `fail`; fixes in `c0ac7cf44`, `d693690c3`,
`e32cae5d4` and `ff22b815b`. At `6fdd37013` the Final gates (suite 5945), the doctests, `verify-all` and the browser check (216/216)
are green.

The whole life of a container, with removal and pull, on Docker, `wslc` and Podman 3.4.4: 436/436, two runs in a row. A real Podman
showed that it removes a volume by the start of its name; on the operator's word (2026-12-28) the exact name is looked at right before
and after the call.

Not measured: Windows containers, and Apple container (issue #1574).

<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The images, volumes and networks of an engine
<!-- STAGE 1: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Three more lists through a client, a field list, a route and a join that exist.
<!-- STAGE 1: size -->
**Size:** ~31k tokens (a floor: brief, listed files, `Read also`; ~20k of it is code the stages before this one write)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1439
<!-- STAGE 1: scope -->
**Scope:** the route answers the images, volumes and networks of every host with their detail, and a verb measures volume sizes
**Commit subject:** `feat(daemon): the images, volumes and networks of an engine (#1439)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-containers/` - the three lists, their details, the volume sizes
- `crates/ralphy-daemon/src/containers.rs` - the reads
- `crates/ralphy-daemon/src/containers/` - the same
- `crates/ralphy-daemon/src/routes/api_containers.rs` - `kind`
- `crates/ralphy-daemon/src/routes/api_containers/` - the same
- `crates/ralphy-daemon/src/dispatch/engine.rs` - `engine.volume.size`
- `crates/ralphy-daemon/src/dispatch/verb.rs` - the verb
- `crates/ralphy-daemon/src/dispatch/verb/all.rs` - the verb
- `crates/ralphy-daemon/src/dispatch/argv.rs` - not a spawn
- `crates/ralphy-daemon/src/dispatch/tests/` - the count
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs` - the verb
- `crates/ralphy-daemon/tests/containers/` - the kinds
- `crates/ralphy-daemon/ui-tests/fixtures/` - one golden per kind, and the verb's reply

<!-- STAGE 1: order -->
**Order of operations:**
1. Each list has the containers that use an object. Compute that from the container list of the same read, so the two never
   disagree.
2. Image: tags, size, age, the images built on it. Its detail reuses the layers and the origin of phase E. Volume: driver,
   users, mount point, the compose file that declares it. Network: driver, subnet, each container's address, aliases and ports.
3. Volume options can hold a password (an NFS or CIFS mount): show their names with a mark. 2,000 objects per list, the rest
   counted.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — an image names the containers and images that use it · Proof: `nextest -p ralphy-containers an_image_names_what_uses_it`
- C1.2 — a volume has no size until it is measured · Proof: `nextest -p ralphy-containers a_volume_has_no_size_until_it_is_measured`
- C1.3 — measuring sizes writes one audit line · Proof: `nextest -p ralphy-daemon measuring_volume_sizes_is_audited_once`
- C1.4 — labels and volume options follow the field list · Proof: `nextest -p ralphy-containers object_labels_and_options_are_marked`
- C1.5 — a network gives each container's address · Proof: `nextest -p ralphy-containers a_network_gives_each_containers_address`
- C1.6 — each kind is joined with the peers · Proof: `nextest -p ralphy-daemon each_kind_is_joined_with_the_peers`
Verify script: `docs/plans/containers-1426-f-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The Images, Volumes and Networks lists
<!-- STAGE 2: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Three lists on the pattern of the first, each with its pane.
<!-- STAGE 2: size -->
**Size:** ~36k tokens (a floor: brief, listed files, `Read also`; ~18k of it is code the stages before this one write)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1439
<!-- STAGE 2: scope -->
**Scope:** the view's header switches between four lists with their counts, and each object has a detail
**Commit subject:** `feat(ade): the Images, Volumes and Networks lists (#1439)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-containers.ts` - the list on screen (a child module per list when it grows)
- `crates/ralphy-daemon/assets/ui/wb-containers-objects.ts` - (new) the component of the three lists
- `crates/ralphy-daemon/assets/ui/wb-containers-objects-view.ts` - (new) pure: rows, counts, Unused
- `crates/ralphy-daemon/assets/ui/wb-containers-objects.part.html` - (new) the three lists
- `crates/ralphy-daemon/assets/ui/wb-containers-object-detail.part.html` - (new) their panes
- `crates/ralphy-daemon/assets/ui/wb-containers.part.html` - the switch between the lists
- `crates/ralphy-daemon/assets/ui/index.html` - the markers
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts` - the types
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the kinds
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the verb's reply
- `crates/ralphy-daemon/assets/ui/main.ts` - the component
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css` - the lists
- `crates/ralphy-daemon/src/containers.rs` - the four counts
- `crates/ralphy-daemon/src/containers/` - the same
- `crates/ralphy-daemon/tests/containers/` - the counts
- `crates/ralphy-daemon/ui-tests/fixtures/` - the goldens that change
- `crates/ralphy-containers/` - the aliases of the neighbors
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md` - D17, the mount point
- `crates/ralphy-daemon/assets/ui/` - the component of the pane, the sizes, and what they share with the containers
- `crates/ralphy-daemon/src/routes/api_containers.rs` - `kind=counts`
- `crates/ralphy-daemon/src/routes/api_containers/` - the same
- `tests/browser/containers/` - the three lists
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - `SHELL_FAMILY`
- `crates/ralphy-daemon/ui-tests/` - `wb-containers-objects.test.mjs`, the barrel and the harness lists
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the new hash
- `docs/design-system/container-row.md` - the object row

Read also: `crates/ralphy-daemon/assets/ui/wb-containers-view.ts`, `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts`.

<!-- STAGE 2: order -->
**Order of operations:**
1. Run `ADE part`. Mockups 06, 07 and 08.
2. A list is read when it is first shown and after a dirty frame while it is shown. The four counts come with the containers'
   own read, so the header is right before a list is opened: the containers reply gains four optional counts.
3. "Unused" is for images and volumes; networks have All only. "Measure sizes" asks each engine on screen and shows which one it
   waits for.
4. On a phone each list keeps its name and one number, and its pane covers it, as in phase C.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — the header counts the four lists · Proof: `ui-tests: the header counts the four lists`
- C2.2 — Unused keeps what no container uses · Proof: `ui-tests: Unused keeps what no container uses`
- C2.3 — Measure sizes fills the sizes and nothing else does · Proof: `ui-tests: Measure sizes fills the sizes of each engine`
- C2.4 — an image's detail shows its layers and its users · Proof: `ui-tests: an image shows its layers and what uses it`
- C2.5 — a network's detail shows each container's address · Proof: `ui-tests: a network shows each container's address`
Verify script: `docs/plans/containers-1426-f-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none; Stage 4 runs the browser check.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - Removal verbs and the pull console
<!-- STAGE 3: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** These verbs delete data that nothing brings back: what is offered, what is confirmed and what is removed
must be the same list.
<!-- STAGE 3: size -->
**Size:** ~44k tokens (a floor: brief, listed files, `Read also`; ~24k of it is code the stages before this one write)
**Depends on:** Stage 1, Stage 2
<!-- STAGE 3: items -->
**Items:** #1440, #1441
<!-- STAGE 3: scope -->
**Scope:** the daemon says exactly what a removal takes, removes only what was confirmed, and pulls an image with the operator's
own logins
**Commit subject:** `feat(daemon): remove containers and images, and pull an image (#1440, #1441)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-containers/` - the removal plan, the removal, the reference grammar, the pull's argv
- `crates/ralphy-daemon/src/containers.rs` - the plan and the removal
- `crates/ralphy-daemon/src/containers/` - the same
- `crates/ralphy-daemon/src/routes/api_containers.rs` - the plan's route
- `crates/ralphy-daemon/src/routes/api_containers/` - the same
- `crates/ralphy-daemon/src/dispatch/engine.rs` - the three verbs and their shape
- `crates/ralphy-daemon/src/dispatch/verb.rs` - the verbs
- `crates/ralphy-daemon/src/dispatch/verb/all.rs` - the verbs
- `crates/ralphy-daemon/src/dispatch/argv.rs` - not a spawn
- `crates/ralphy-daemon/src/dispatch/tests/` - the count
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs` - the verbs
- `crates/ralphy-daemon/src/routes/ws_session.rs` - the open's `engine_pull`
- `crates/ralphy-daemon/src/routes/ws_session/console_launch.rs` - its launch
- `crates/ralphy-daemon/src/routes/ws_session/relay.rs` - its fields for a peer
- `crates/ralphy-daemon/tests/containers/` - the verbs and the pull
- `crates/ralphy-daemon/ui-tests/fixtures/` - the plan and the replies

<!-- STAGE 3: order -->
**Order of operations:**
1. The plan: the container; its anonymous volumes (selected); its named volumes (offered, never selected); a network that nobody
   else uses; its image, offered when no other container uses it and never selected. An item that is not offered says why.
2. A volume is anonymous when its name is 64 hexadecimal characters or it has the engine's anonymous label, and no other
   container mounts it.
3. The removal: check each confirmed item again, then containers (stop, remove), networks, volumes, image. No force and no
   `v=1`, which would take volumes the operator did not confirm. Go on after a failure and report each item.
4. A compose project is its label on containers and networks of that engine; its named volumes are offered as above.
5. The reference: the grammar of the image reference (`[host[:port]/]path[:tag][@digest]`), at most 255 characters for the name,
   and no leading `-`. The pull is `docker -H <endpoint> pull <reference>`, or the `podman` or `wslc` form.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — the plan lists exactly what goes · Proof: `nextest -p ralphy-containers a_removal_plan_lists_exactly_what_goes`
- C3.2 — a named volume is never selected, a shared network never offered · Proof: `nextest -p ralphy-containers a_named_volume_is_never_selected`
- C3.3 — an image in use is refused with the containers that use it · Proof: `nextest -p ralphy-containers an_image_in_use_is_refused_with_its_containers`
- C3.4 — a compose project is removed by its labels alone · Proof: `nextest -p ralphy-containers a_compose_project_is_removed_by_its_labels`
- C3.5 — what was not confirmed, or changed since, stays · Proof: `nextest -p ralphy-containers a_removal_takes_only_what_was_confirmed`
- C3.6 — a removal that stops half way says what is gone · Proof: `nextest -p ralphy-containers a_half_done_removal_says_what_is_gone`
- C3.7 — a bad reference starts nothing · Proof: `nextest -p ralphy-daemon a_bad_image_reference_starts_nothing`
- C3.8 — each removal writes one audit line · Proof: `nextest -p ralphy-daemon each_removal_writes_one_audit_line`
- C3.9 — the pull's argv is fixed for each engine · Proof: `nextest -p ralphy-containers the_pull_argv_is_fixed_for_each_engine`
Verify script: `docs/plans/containers-1426-f-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The removal and pull dialogs
<!-- STAGE 4: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** Two dialogs on the existing modal; the plan of the daemon is their content.
<!-- STAGE 4: size -->
**Size:** ~52k tokens (a floor: brief, listed files, `Read also`; ~18k of it is code the stages before this one write)
**Depends on:** Stage 2, Stage 3
<!-- STAGE 4: items -->
**Items:** #1440, #1441
<!-- STAGE 4: scope -->
**Scope:** the operator sees what goes before it goes, and pulls an image by typing its name
**Commit subject:** `feat(ade): remove a container, a project or an image, and pull an image (#1440, #1441)`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-containers-removal.ts` - (new) the removal dialog
- `crates/ralphy-daemon/assets/ui/wb-containers-removal.part.html` - (new) its markup
- `crates/ralphy-daemon/assets/ui/wb-containers-pull.ts` - (new) the pull dialog
- `crates/ralphy-daemon/assets/ui/wb-containers-pull.part.html` - (new) its markup
- `crates/ralphy-daemon/assets/ui/wb-containers-actions.ts` - the "..." menu of a container
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html` - the menu
- `crates/ralphy-daemon/assets/ui/wb-containers.part.html` - the menu of a project row
- `crates/ralphy-daemon/assets/ui/wb-containers-objects.part.html` - Pull image
- `crates/ralphy-daemon/assets/ui/wb-containers-object-detail.part.html` - Pull again, Remove
- `crates/ralphy-daemon/assets/ui/wb-containers-objects.ts` - the read when a pull ends
- `crates/ralphy-daemon/assets/ui/wb-console-ephemeral.ts` - the pull's console and its end
- `crates/ralphy-daemon/assets/ui/wb-session-route.ts` - the `engine_pull` fields (406 lines)
- `crates/ralphy-daemon/assets/ui/index.html` - the markers
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts` - the plan and the replies
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the plan's route
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the replies and the window events
- `crates/ralphy-daemon/assets/ui/main.ts` - the components
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css` - the lists of the dialogs
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - `SHELL_FAMILY`
- `crates/ralphy-daemon/ui-tests/` - `wb-containers-removal.test.mjs`, `wb-containers-pull.test.mjs`, the barrel and the harness
  lists
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the new hash
- `docs/DESIGN-SYSTEM.md` - the two dialogs
- `docs/design-system/modal.md` - the removal list and its danger box
- `docs/ARCHITECTURE.md` - §7 and §9 rows: everything of ADR-0105 is built
- `tests/browser/containers/` - the lists, the dialogs, a removal and a pull
- `changelog.d/1439.md` - (new) the fragment of this phase

Read also: `crates/ralphy-daemon/assets/ui/wb-move-dialog.ts`, `crates/ralphy-daemon/assets/ui/wb-worktrees-removal.ts`.

<!-- STAGE 4: order -->
**Order of operations:**
1. Run `ADE part`. Mockups 13, 14 and 15; `wb-move-dialog.ts` and `wb-worktrees-dialog.ts` are the models.
2. The dialog shows the daemon's plan and sends back the ticked items with their IDs. The last line names what goes, from the
   ticks. Named volumes sit in the danger box. "Remove" is disabled until the plan is there, and Enter does not confirm.
3. The result: all gone closes the dialog; something kept stays on screen with its reason.
4. Pull asks for the engine when there is more than one, and checks the reference on the page with the same rule: one table of
   cases in `ui-tests/fixtures/` that the Rust test and the UI test both read.
5. Run `Browser check`: `images.png` (06), `volumes.png` (07), `networks.png` (08), `remove-container.png` (13),
   `remove-project.png` (14), `pull.png` (15).

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 — the dialog names what goes before the operator confirms · Proof: `ui-tests: the removal dialog names what goes`
- C4.2 — only the ticked items are sent · Proof: `ui-tests: a removal sends only the ticked items`
- C4.3 — an image in use names its containers and offers no Remove · Proof: `ui-tests: an image in use offers no removal`
- C4.4 — a project row removes its whole project · Proof: `ui-tests: a project is removed from its row`
- C4.5 — a mistyped reference is refused in the dialog · Proof: `ui-tests: a mistyped reference is refused in the dialog`
- C4.6 — the images are read again when the pull ends · Proof: `ui-tests: the images are read again when a pull ends`
Verify script: `docs/plans/containers-1426-f-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none
<!-- END STAGE 4 -->
---
