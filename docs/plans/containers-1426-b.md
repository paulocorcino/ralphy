# Containers B: the live list, the load and WSL containers (#1429, #1430, #1432) - Staged Execution Plan

<!-- scaffolded 2026-12-26 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/containers-1426-b.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/containers-1426-b-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/containers-1426-b.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/containers-1426-b.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/containers-1426-b-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/containers-1426-b/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/containers-1426-b.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/containers-1426-b.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close containers-1426-b with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # a new socket channel kind and a reader that must cost nothing with no page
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
`chore(plans): land containers-1426-b staged plan + verify scripts`: the plan, `_verify.py`,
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
Issues #1429, #1430 and #1432: the list changes by itself, rows and host headers show CPU and memory, and the engine of WSL
containers is read with the same detail as Docker. Read first: ADR-0105 D2 to D5, D13, D14, and the T, W and B sections of
`docs/research/containers-spike-0105.md`. Builds on phase A: the crate, `daemon/src/containers.rs`, the route and the tab.

Out of scope here: logs on the channel (phase C), a peer's channel (D), charts and sparklines (E). The load frame already
carries the network, disk and process numbers that the Stats tab of phase E shows, so the wire changes once.

What the investigation found, and what this phase does about it:
- **The machine's load exists.** `ralphy-machine` and the `meter` level of the `machine` channel are built (ADR-0107). The host
  header reads `$store.machine`; this phase adds no machine reader.
- **`Sampler<M>`** (`daemon/src/sampler.rs`) holds a metric while someone needs it. The load sampler uses it.
- **The host header shows numbers,** as the mockup does ("CPU 18% Mem 3.1/32 GB"), from the same store as the Projects meter.
- **One ignored test.** `IGNORED_TESTS` goes from 16 to 17 in Stage 3: `crates/ralphy-containers/tests/probe.rs` holds the one
  real-engine test of the program, and later phases extend it. This is the only ratchet the program raises.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: existing: a channel payload that does not parse is refused, as for `machine`; the level is a closed enum
- failure modes: C1.4, C1.5, C3.2, C3.5
- idempotency / retry: a stream that ends is opened again and the list is read again: C1.4
- authorization: existing: the `/ws` guard; the console token waits for ADR-0076 (phase A, Context)
- concurrency / ordering: two pages share one reader and one sampler: C1.3
- data lifecycle: not in scope — the previous sample lives in memory while a container is watched
- external-dependency failure: a silent engine and a dead tunnel: C1.5, C3.5
- state transitions: the page hides, shows, loses its socket: C2.1, C2.6
- observability: the reader logs its start, its end and each reconnect at debug level

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The channel kind `containers`** — open `{ "level": "list" }`; frames `containers.dirty { "daemon", "engine" }` and
  `containers.load { "daemon", "at_ms", "engines": [{ "id", "containers": [{ "id", "cpu", "memory", "memory_limit", "net_in",
  "net_out", "disk_read", "disk_write", "pids" }] }] }`. Bytes are totals; the page makes the rates. Phase C adds `"level":
  "logs"`. `own: true` is what a main daemon sends (phase D). Rejected: one channel per engine; the page would open a channel
  for an engine it has not heard of.
- **An added kind raises no version:** a daemon that does not know it answers `refused`, as with `machine`.
- **`cpu` is a percent of one core** (150 = one and a half cores), as `docker stats` prints it. Rejected: a share of the
  machine; the engine's CPU count is not the machine's on Docker Desktop.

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
- Branch: `feat/1429-containers-live`. The parent creates it at Stage 0 with `git switch -c`, in this tree, from the closing
  commit of phase A.
- Worktree setup: one tree for the whole program, `C:/Dev/ralphy/.claude/worktrees/containers-1426`, so the incremental build stays warm. Every shell runs
  with `CARGO_TARGET_DIR` unset and `CARGO_BUILD_JOBS=4` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is stopped
  through its handle. Real engines are shared with the operator: every object a check makes has the label
  `ralphy.check=1426` and a name that starts with `ralphy-check-`, and is removed by its ID. Never touch another container,
  image, volume or network, never restart Docker Desktop, never run `wsl --shutdown`.
- Machine: never stop a process by its name; the operator's own daemon runs here. Never run `scripts/update-ralphy.ps1`,
  never restart the WSL peer daemon, never run `cargo clean`. Never print the environment: it holds real secrets.
- Commit style: one commit per stage, holding the code and its report
  `containers-1426-b-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.

## Procedures
### Engine test
1. Record the answer: take the shape from `docs/research/containers-spike-0105/*.log` or from the read-only API of the
   real engine, replace every name, path and value with invented ones, and store it under
   `crates/ralphy-containers/tests/fixtures/`.
2. Write the test in `crates/ralphy-containers/tests/engine/`, through the crate's public API, with `engine_test_child` behind
   the `EngineTunnel` transport. The child serves the fixture folder it gets as an argument and writes each request line to
   its call log; "nothing was called" is read from that log, after a control call that does appear in it.
3. Times and caps are parameters with a production constant; the test passes short ones.
4. See it fail, implement, see it pass, then mutate once (red line in the commit body).

### Daemon engine test
1. Start the router through `router_with_engines`, with a search that names only the daemon's own fake
   (`CARGO_BIN_EXE_daemon_engine_test_child`), in `crates/ralphy-daemon/tests/containers/`.
2. Read the route, the verb or the channel as a page does. The golden of a new reply is written by a unit test in `src/`.
3. A peer is a second real router with `AuthPolicy::Bearer` and a descriptor in the first one's store, as in
   `tests/mux/machine_fleet.rs`.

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
You are executing Stage {{N}} of Containers B: the live list, the load and WSL containers (#1429, #1430, #1432).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/containers-1426-b.md` you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:/Dev/ralphy/.claude/worktrees/containers-1426/AGENTS.md`, `C:/Dev/ralphy/.claude/worktrees/containers-1426/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/containers-1426
Branch: feat/1429-containers-live
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/containers-1426-b-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/containers-1426-b-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/logs/containers-1426-b-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-containers-1426-b-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/containers-1426-b_reviewer_<seq>.md`, `<seq>` from `001` per run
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

## End-to-end verification (after final stage)
First the Final gates, on the clean tree after the last stage: `python -B docs/plans/_containers_checks.py final`. Then
`verify-all`, which reads their logs. Then what no gate proves:

Run the browser check of Stage 3 only if a commit after it changed the ADE. With the check's containers running and the tab
closed, the daemon's log at debug level shows the end of the reader: write that line in the summary.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Events and load samples on a socket channel | judgment | extended | opus | 8/8 | `841125ba7` | integrated | stage-1-report |
| 2 | The list lives: updates, CPU and memory | standard | standard | sonnet | 6/6 | `5e441b1ec` | integrated | stage-2-report |
| 3 | WSL containers through the engine tunnel | judgment | extended | opus | 7/7 | `684154528` | integrated | stage-3-report |

Review: `reports/containers-1426-b_reviewer_001.md`, `pass-with-fixes`, fixes in `b7c5fd4cc`. At that commit the Final gates, the
doctests, `verify-all` and the browser check with Docker and `wslc` (24/24) are green.

Load budget with 30 busy containers: 0.10 % of one core on Docker, 0.08 % on `wslc`; the limit is 1 %.

The end of the reader in the debug log is asserted by `the_log_tells_the_life_of_a_watch_at_debug_level`; it was not read by hand.

<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Events and load samples on a containers socket channel
<!-- STAGE 1: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** The reader's life follows the subscribers; a mistake leaves the daemon reading for nobody, or a page with an
old list.
<!-- STAGE 1: size -->
**Size:** ~51k tokens (a floor: brief, listed files, `Read also`; ~18k of it is code the stages before this one write)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1429, #1430
<!-- STAGE 1: scope -->
**Scope:** a page that subscribes gets a dirty frame when an engine changes and a load frame every 5 s; with no page nothing is
read
**Commit subject:** `feat(daemon): a containers channel with events and load samples (#1429, #1430)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-containers/` - the event stream, the load sample, the CPU percent from two samples
- `crates/ralphy-daemon/src/containers.rs` - the reader and the sampler, held by subscribers
- `crates/ralphy-daemon/src/containers/` - the feed: grouping, ping, reconnect, the limited engine's timer
- `crates/ralphy-daemon/src/mux/kinds.rs` - the kind (439 lines: only the enum, its name, its queue and its open)
- `crates/ralphy-daemon/src/mux/kinds/containers.rs` - (new) the channel
- `crates/ralphy-daemon/src/routes/presence.rs` - the context of a page socket
- `crates/ralphy-daemon/src/mux/socket/tests.rs` - the context literal
- `crates/ralphy-daemon/src/mux/socket/read/tests.rs` - the context literal
- `crates/ralphy-daemon/tests/containers/` - the channel, through a real socket
- `crates/ralphy-daemon/ui-tests/fixtures/` - `containers-dirty.json`, `containers-load.json`
- `docs/ARCHITECTURE.md` - §7 row: the channel is built

Read also: `crates/ralphy-daemon/src/sampler.rs`, `crates/ralphy-daemon/src/mux/kinds/machine.rs`,
`crates/ralphy-daemon/src/mux/kinds/changes.rs`, `crates/ralphy-daemon/tests/mux/support.rs`,
`crates/ralphy-daemon/tests/mux/machine.rs`.

<!-- STAGE 1: order -->
**Order of operations:**
1. Crate first: an engine's events as a stream of "something changed" (container, image, volume, network), and one load sample
   of at most 50 running containers. The previous sample is an argument, not a state of the crate.
2. Daemon: a hold counts subscribers. The first hold starts one reader per engine that answers and one sampler (5 s, through
   `Sampler`); the last drop ends both.
3. Group events for 250 ms. Check a watched engine with a `ping` every 60 s; on a failure reconnect its stream and send one
   dirty frame. Read a limited engine again every 30 s and take no sample of it.
4. Add the kind as commit `9603f0586` added `machine`. The level is a closed enum; the payload shapes are in One-way doors.
5. Run `Engine test` and `Daemon engine test`; inject 250 ms, 5 s, 30 s and 60 s as short times.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — events within the window make one frame · Proof: `nextest -p ralphy-daemon events_within_the_window_make_one_dirty_frame`
- C1.2 — with no page, the engine gets no call · Proof: `nextest -p ralphy-daemon with_no_page_the_engine_gets_no_call`
- C1.3 — two pages share one reader and one sampler · Proof: `nextest -p ralphy-daemon two_pages_share_one_reader`
- C1.4 — a stream that ends is opened again and marks the list dirty · Proof: `nextest -p ralphy-daemon a_reconnected_stream_marks_the_list_dirty`
- C1.5 — an engine that stops answering its ping is reconnected · Proof: `nextest -p ralphy-daemon a_silent_engine_is_reconnected`
- C1.6 — the CPU percent comes from two samples · Proof: `nextest -p ralphy-containers cpu_percent_comes_from_two_samples`
- C1.7 — a load sample reads at most 50 containers · Proof: `nextest -p ralphy-containers a_load_sample_reads_at_most_50_containers`
- C1.8 — a limited engine is read again on its timer and never sampled · Proof: `nextest -p ralphy-daemon a_limited_engine_is_read_again_and_never_sampled`
Verify script: `docs/plans/containers-1426-b-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The list lives: updates, CPU and memory, the machine meter
<!-- STAGE 2: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** An existing subscription pattern and an existing store; the care is in when the channel opens and closes.
<!-- STAGE 2: size -->
**Size:** ~49k tokens (a floor: brief, listed files, `Read also`; ~8k of it is code the stages before this one write)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1429, #1430
<!-- STAGE 2: scope -->
**Scope:** the open tab follows the engines, and rows and the host header show CPU and memory
**Commit subject:** `feat(ade): the Containers list follows its engines and shows load (#1429, #1430)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-channels.ts` - the kind
- `crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts` - `subscribeContainers`
- `crates/ralphy-daemon/assets/ui/wb-daemon.ts` - its export
- `crates/ralphy-daemon/assets/ui/wb-containers.ts` - the subscription and the read on a dirty frame
- `crates/ralphy-daemon/assets/ui/wb-containers-view.ts` - CPU, memory and host texts
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts` - the frames
- `crates/ralphy-daemon/assets/ui/wb-containers.part.html` - the two columns, the host load, the Live mark
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the member of `WBDaemon`
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css` - the columns, and what a narrow tab hides
- `crates/ralphy-daemon/ui-tests/` - `wb-containers-live.test.mjs` and `index.mjs`
- `docs/design-system/container-row.md` - the load columns
- `changelog.d/1429.md` - (new) the fragment of this phase

Read also: `crates/ralphy-daemon/assets/ui/wb-resources.ts`, `crates/ralphy-daemon/assets/ui/wb-machine-store.ts`,
`crates/ralphy-daemon/assets/ui/wb-machine-load.ts`, `crates/ralphy-daemon/assets/ui/wb-machine-meter.part.html`,
`crates/ralphy-daemon/ui-tests/wb-daemon-fixture.mjs`, `crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`.

<!-- STAGE 2: order -->
**Order of operations:**
1. Run `ADE part`. Mockup 01: the CPU and Memory columns, the host header, the Live mark.
2. The tab holds one channel while it is the active tab and the page is visible. Hidden for a moment is not closed: use the rule
   the Resources tab uses for its `detail` channel.
3. A dirty frame reads the list again; reads never overlap, and a frame that comes during a read makes one more read. Keep the
   selection and the folds.
4. The host header shows `cpuPercent` and `gigabytes` of `$store.machine.entryOf(g)`. A WSL host's title says that the load is
   the WSL virtual machine's; `summaryTitle` has the words.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — the tab holds one channel, closed when it hides · Proof: `ui-tests: the tab opens one containers channel and closes it when it hides`
- C2.2 — a dirty frame reads the list again, never twice at once · Proof: `ui-tests: a dirty frame reads the list again`
- C2.3 — a row shows CPU and memory of the last load frame · Proof: `ui-tests: a row shows the CPU and memory of the last frame`
- C2.4 — the host header shows the machine's load · Proof: `ui-tests: the host header shows the load of the machine, not a sum`
- C2.5 — a WSL host says whose load it is · Proof: `ui-tests: a WSL host says its load is the virtual machine's`
- C2.6 — each open of the channel, the first and a later one, reads the list · Proof: `ui-tests: each open of the channel reads the list`
Verify script: `docs/plans/containers-1426-b-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none; Stage 3 runs the browser check.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - WSL containers through the engine tunnel
<!-- STAGE 3: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** An undocumented path into another virtual machine: health, cleanup and error reading must hold when `wslc`
misbehaves.
<!-- STAGE 3: size -->
**Size:** ~32k tokens (a floor: brief, listed files, `Read also`; ~20k of it is code the stages before this one write)
**Depends on:** Stage 1, Stage 2
<!-- STAGE 3: items -->
**Items:** #1432
<!-- STAGE 3: scope -->
**Scope:** the view lists the WSL containers engine with its events and load, and leaves no tunnel behind
**Commit subject:** `feat(containers): read WSL containers through the engine tunnel (#1432)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-containers/` - the `wslc` tunnel command, its health, its error codes, the sweep, `tests/probe.rs`
- `crates/ralphy-daemon/src/containers.rs` - the daemon ID for the marker; the sweep at the first view open
- `crates/ralphy-daemon/src/containers/` - the same
- `crates/xtask/tests/ratchets/skipped_tests.rs` - `IGNORED_TESTS` 16 to 17 (Context)
- `docs/research/containers-spike-0105.md` - the budget with busy containers on both transports
- `docs/research/containers-spike-0105/B2-1426-busy.log` - (new) its raw lines
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md` - "Not measured": the budget is measured; Status stays
- `tests/browser/containers/` - the WSL engine and the load columns

Read also: `crates/ralphy-daemon/src/containers.rs`.

<!-- STAGE 3: order -->
**Order of operations:**
1. Add the tunnel of D4 to the search when `wslc` is on the `PATH`: argv `system session run env RALPHY_ENGINE_TUNNEL=<daemon
   id> docker system dial-stdio`. Healthy = negotiated and `ping` answered within 5 s; else "engine API not reachable" with the
   code (`WSLC_E_*`, `ERROR_*`) or the exit code, never the localized text.
   The first `wslc` read of a cold session took 3.9 s (measured), past the 3 s of the search: the search answers without it, the
   tunnel goes on to its own 5 s, and its result reaches the page with no second open. No false "not reachable" in between.
2. The engine's kind is WSL containers because of its transport, not of what `/info` says: the engine calls itself Docker.
3. The sweep runs once per daemon life, at the first view open, as Stage 1 of phase A measured it.
4. Events and later logs hold a connection, so each gets its own tunnel from the pool: prove it with the call log.
5. Measure the budget with the crate's own client: `tests/probe.rs`, 30 busy containers (check label), 60 s, a release build, on
   Docker and on `wslc`. Write `RESULT load-budget <engine> percent=<n>` and the prose. Over 1 % is a STOP.
6. Run `Browser check` for `containers-live.png` (mockup 01) and `containers-wslc.png` (the WSL engine's rows).

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — the tunnel's argv is the one of D4 · Proof: `nextest -p ralphy-containers the_wslc_tunnel_argv_is_fixed`
- C3.2 — a tunnel that does not answer is "engine API not reachable" · Proof: `nextest -p ralphy-containers an_unhealthy_tunnel_is_engine_api_not_reachable`
- C3.3 — a `wslc` failure is read by its code, in any language · Proof: `nextest -p ralphy-containers a_wslc_failure_is_read_by_its_code`
- C3.4 — the sweep ends the tunnels of another daemon only · Proof: `nextest -p ralphy-containers the_sweep_ends_the_tunnels_of_another_daemon_only`
- C3.5 — a stream whose tunnel dies ends with an error · Proof: `nextest -p ralphy-containers a_dead_stream_ends_with_an_error`
- C3.6 — 30 busy containers on Docker cost at most 1 % of one core · Proof: `grep "RESULT load-budget docker percent=" B2-1426-busy.log`
- C3.7 — 30 busy WSL containers cost at most 1 % of one core · Proof: `grep "RESULT load-budget wslc percent=" B2-1426-busy.log`
Verify script: `docs/plans/containers-1426-b-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none for the stage. The operator can restart the WSL containers session with the tab open: the
list comes back alone.
<!-- END STAGE 3 -->
---
