# Containers C: the detail pane, the Engine verbs and the shell (#1431, #1434, #1435) - Staged Execution Plan

<!-- scaffolded 2026-12-26 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/containers-1426-c.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/containers-1426-c-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/containers-1426-c.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/containers-1426-c.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/containers-1426-c-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/containers-1426-c/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/containers-1426-c.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/containers-1426-c.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close containers-1426-c with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # five stages, a new class of verbs that changes an engine, and a process run
  inside a container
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
`chore(plans): land containers-1426-c staged plan + verify scripts`: the plan, `_verify.py`,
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
Issues #1431, #1434 and #1435: a selected container shows its detail and its logs, the operator starts, stops and restarts it,
and opens a shell in it. Read first: ADR-0105 D10, D12, D15, D17, D21
(`docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`), ADR-0036 §2, ADR-0050, and the shell cleanup section that phase
A wrote in `docs/research/containers-spike-0105.md`. Builds on phases A and B.

Out of scope here: Stats, Origin and Network tabs and "Show values" (phase E), peers (D), removal and pull (F). "Open :port" and
the "..." menu of the mockup's header come with E and F.

What the investigation found, and what this phase does about it:
- **The mockup shows values that D17 masks:** the arguments of the command, the health check command and the source of a bind
  mount. The ADR wins. Overview shows the program and a mark, the health check's interval and last result, the name of a volume
  and a mark for a bind source. "Show values" (phase E) shows them.
- **Engine is the seventh class in the code,** not the fifth: `EffectClass` also has `Native` and `Write`. The name stays.
- **An operation can take longer than a read.** `docker stop` waits 10 s for a program that ignores the signal (spike W4), so
  the 10 s call limit of D21 would cut a normal stop. Stop and restart get the engine's grace time plus 10 s: a constant of
  their own. `REPLY_DEADLINE` (60 s) covers it.
- **The process registry is in memory only.** The token of a shell must outlive the daemon, so it goes into the custody record
  (`<store>/consoles/custody.json`), as an optional field. At start the record drops each entry without a desk record: the
  tokens are taken out before that step.
- **A free console's command goes through a shell** (`shell_command_args`). A container shell needs a fixed argv, so the console
  open gets a second shape.
- **The page adopts each live session that has no desk record** (`wb-desk-restore.ts`). An ephemeral console is excluded there.
- **A free console is never suspended already** (`deactivation()` asks for an agent), so nothing changes in `auto_sleep`.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.7, C3.2; the shell is one of a closed list, never text from the page
- failure modes: C3.6, C4.6, C4.7
- idempotency / retry: start on a running container and stop on a stopped one answer ok (the engine's 304): C3.5
- authorization: C3.3; the console token waits for ADR-0076
- concurrency / ordering: the client ends before the cleanup: C4.4; a second click while an operation runs does nothing: C3.6
- data lifecycle: the token leaves the custody record when its cleanup ends: C4.5; log lines on the page are bounded: C2.5
- external-dependency failure: the CLI is missing: C4.7; the engine dies during a follow: phase B, C3.5, sent as
  `containers.log.end`
- state transitions: a container removed while its detail is open shows "removed", and its follow ends: C2.1
- observability: one audit line per operation: C3.4; the launch and the end of a shell use the console lines that exist

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Detail reads take a query, not a path** — `GET /api/containers/detail?daemon=&engine=&id=`, as every `/api` route does.
  Rejected: `/api/containers/<id>`; no route of the page has a path parameter, and the fixture ratchet names a file per route.
- **The logs level** — open `{ "level": "logs", "engine", "id", "timestamps" }`; frames `containers.log { "lines": [{ "stream",
  "at"?, "text" }] }`, at most 64 KiB each, then `containers.log.end { "reason" }`. Another container is another channel.
- **`EffectClass::Engine`** and the verbs `engine.container.start`, `.stop`, `.restart` — payload `{ "daemon"?, "engine", "id"
  }`. Later verbs (`engine.container.reveal`, `.remove`, ...) are rows of the same module.
- **The audit line of an operation** gains two optional fields: `engine` and `target` (the container's name). Never a value.
- **The console open of a shell** — `{ "console": 1, "engine_shell": { "engine", "container" } }`; the daemon makes the argv,
  the token and the choice of shell. Rejected: an argv from the page; it would be a second way to run any command.
- **`SessionInfo.ephemeral`** — a boolean the page reads, absent = false. Rejected: a third `kind`; many readers compare `kind`
  with `console`.
- **Custody entry** — optional `shell: { "engine", "container", "token" }`, `#[serde(default)]`; the file version stays 1.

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
- Branch: `feat/1431-containers-detail`. The parent creates it at Stage 0 with `git switch -c`, in this tree, from the closing
  commit of phase B.
- Worktree setup: one tree for the whole program, `C:/Dev/ralphy/.claude/worktrees/containers-1426`, so the incremental build stays warm. Every shell runs
  with `CARGO_TARGET_DIR` unset and `CARGO_BUILD_JOBS=4` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is stopped
  through its handle. Real engines are shared with the operator: every object a check makes has the label
  `ralphy.check=1426` and a name that starts with `ralphy-check-`, and is removed by its ID. Never touch another container,
  image, volume or network, never restart Docker Desktop, never run `wsl --shutdown`.
- Machine: never stop a process by its name; the operator's own daemon runs here. Never run `scripts/update-ralphy.ps1`,
  never restart the WSL peer daemon, never run `cargo clean`. Never print the environment: it holds real secrets.
- Commit style: one commit per stage, holding the code and its report
  `containers-1426-c-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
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
You are executing Stage {{N}} of Containers C: the detail pane, the Engine verbs and the shell (#1431, #1434, #1435).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/containers-1426-c.md` you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:/Dev/ralphy/.claude/worktrees/containers-1426/AGENTS.md`, `C:/Dev/ralphy/.claude/worktrees/containers-1426/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/containers-1426
Branch: feat/1431-containers-detail
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/containers-1426-c-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/containers-1426-c-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/logs/containers-1426-c-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-containers-1426-c-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/containers-1426-c_reviewer_<seq>.md`, `<seq>` from `001` per run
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

- `crates/ralphy-containers/`: Stage 1, Stage 3, Stage 4
- `crates/ralphy-daemon/src/containers.rs`: Stage 1, Stage 4
- `crates/ralphy-daemon/src/containers/`: Stage 1, Stage 4
- `crates/ralphy-daemon/tests/containers/`: Stage 1, Stage 3, Stage 4
- `crates/ralphy-daemon/ui-tests/fixtures/`: Stage 1, Stage 4
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts`: Stage 2, Stage 3
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html`: Stage 2, Stage 3, Stage 5
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: Stage 2, Stage 3, Stage 5
- `crates/ralphy-daemon/ui-tests/`: Stage 2, Stage 3, Stage 5
- `crates/xtask/tests/ratchets/peer_reply_pin.rs`: Stage 2, Stage 3
- `crates/ralphy-daemon/assets/ui/wb-containers-actions.ts`: Stage 3, Stage 5

## End-to-end verification (after final stage)
First the Final gates, on the clean tree after the last stage: `python -B docs/plans/_containers_checks.py final`. Then
`verify-all`, which reads their logs. Then what no gate proves:

Run the browser check of Stage 5 only if a commit after it changed the ADE. Then, by hand with the check's container: open a
shell, run `sleep 777`, close the tab, and read with `docker exec <id> ps` that neither the shell nor the sleep is left. Do the
same in a WSL container. Write both outputs in the summary.

Then with a real Podman (asked by the operator): Podman 3.4.4, rootless, in the WSL distro `Ubuntu-22.04`, socket
`/run/user/1000/podman/podman.sock`, API 1.40. A scratch daemon built in the distro (its own `RALPHY_DAEMON_DIR` and port, never
the operator's peer) with a container that has the check label: the engine shows once and keeps its ID over two searches; the
list, start, stop and restart work; the logs work, also of a container that prints nothing for 20 s;
a shell opens, and after its close no process of it is left, for a root container
and for one with `--user 1000`. Write each result in the summary. A failure is a finding to fix in this phase.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The detail route and the log follow | critical | extended | opus | 7/7 | `f3b7a7d1d` | integrated | stage-1-report |
| 2 | The detail pane: Overview, Logs and the phone layout | standard | standard | sonnet | 7/7 | `cf593c6e8` | integrated | stage-2-report |
| 3 | Start, stop and restart: the Engine verbs | critical | extended | opus | 6/6 | `e844a3ed0` | integrated | stage-3-report |
| 4 | The ephemeral console and its cleanup in the daemon | critical | extended | opus | 8/8 | `e4f31a7a3` | integrated | stage-4-report |
| 5 | Shell opens a tab that the desk does not keep | judgment | standard | opus | 5/5 | `991b3679c` | integrated | stage-5-report |

Review: `reports/containers-1426-c_reviewer_001.md`, `pass-with-fixes` after a first `fail`; fixes in `1d8c8ea74`, `6d5ecaca6`,
`bb5179183`, `7b27e4fee` and `7eb84413d`. At the last one the Final gates (suite 5791), the doctests and `verify-all` are green. The
browser check with Docker and `wslc` (94/94) ran on the code of `7b27e4fee`; after it only a test helper and a comment changed.

Real Podman 3.4.4 (WSL, rootless): the list, the detail, the logs, the operations and ten shell closes, all clean.

Added on the operator's word (2026-12-27): "More detail" on an error, and "View logs" after an end with an error code.

Not measured: Windows containers. No engine for them runs on this machine.

<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The detail route and the log follow
<!-- STAGE 1: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** An inspect document holds most of the operator's secrets; this stage decides field by field what leaves the
host.
<!-- STAGE 1: size -->
**Size:** ~34k tokens (a floor: brief, listed files, `Read also`; ~20k of it is code the stages before this one write)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1431
<!-- STAGE 1: scope -->
**Scope:** the daemon answers the detail of one container with marks in place of values, and follows its logs on the channel
**Commit subject:** `feat(daemon): the detail and the logs of a container (#1431)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-containers/` - the detail type and its marks, the log follow, the caps
- `crates/ralphy-daemon/src/containers.rs` - the two reads
- `crates/ralphy-daemon/src/containers/` - the shape checks of an engine ID and an object ID, shared by routes, verbs and
  channel
- `crates/ralphy-daemon/src/routes/api_containers.rs` - the detail route
- `crates/ralphy-daemon/src/mux/kinds/containers.rs` - split the levels when it grows
- `crates/ralphy-daemon/src/mux/kinds/containers/` - (new) the logs level
- `crates/ralphy-daemon/tests/containers/` - the route and the level
- `crates/ralphy-daemon/ui-tests/fixtures/` - `api-containers-detail.json`, `containers-log.json`, `containers-log-end.json`

Read also: `crates/ralphy-daemon/src/mux/kinds/machine/detail.rs`, `crates/ralphy-daemon/src/protocol/channel.rs`.

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the known-value fixture first: an inspect document with a distinct word in every field D17 forbids (environment,
   arguments of `Cmd` and `Entrypoint`, health check, label values, bind sources). The test searches the whole answer.
2. The detail: state, health with its last result, image, program, created, restart policy, limits, mounts, environment names,
   label keys, ports, networks. Cut at 1 MiB with `truncated: true`, by dropping whole list items.
3. The follow starts at the last 500 lines and sends what it has every 100 ms or at 64 KiB. Decode bytes that are not UTF-8 with
   the replacement character. A page that reads slowly slows the follow; it never fills memory.
4. The end of the container ends the follow with a reason; the page's close ends the engine stream.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — no forbidden value reaches the detail · Proof: `nextest -p ralphy-containers a_detail_answer_masks_every_value_outside_the_list`
- C1.2 — a detail answer is cut at 1 MiB and says so · Proof: `nextest -p ralphy-containers a_detail_answer_is_cut_at_1_mib`
- C1.3 — a follow starts at the last 500 lines · Proof: `nextest -p ralphy-containers a_log_follow_starts_at_the_last_500_lines`
- C1.4 — a log frame holds at most 64 KiB · Proof: `nextest -p ralphy-daemon a_log_frame_holds_at_most_64_kib`
- C1.5 — closing the channel ends the engine's stream · Proof: `nextest -p ralphy-daemon closing_the_channel_ends_the_log_follow`
- C1.6 — the detail keeps its shape · Proof: `nextest -p ralphy-daemon the_detail_reply_keeps_its_shape`
- C1.7 — a malformed ID never reaches the engine · Proof: `nextest -p ralphy-daemon a_malformed_id_is_refused_before_the_engine`
Verify script: `docs/plans/containers-1426-c-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The detail pane: Overview, Logs and the phone layout
<!-- STAGE 2: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** New markup over a settled contract; the phone layout copies the board drawer.
<!-- STAGE 2: size -->
**Size:** ~52k tokens (a floor: brief, listed files, `Read also`; ~10k of it is code the stages before this one write)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1431
<!-- STAGE 2: scope -->
**Scope:** selecting a container shows Overview and Logs beside the list, or in its place on a phone
**Commit subject:** `feat(ade): a container's Overview and Logs (#1431)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-containers.ts` - the selection and the pane's host
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts` - (new) the pane: header, tabs, Overview
- `crates/ralphy-daemon/assets/ui/wb-containers-logs.ts` - (new) the Logs tab
- `crates/ralphy-daemon/assets/ui/wb-containers-log-lines.ts` - (new) pure: the ring of lines and the error filter
- `crates/ralphy-daemon/assets/ui/wb-containers.part.html` - the selected row and the marker of the pane
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html` - (new) the pane
- `crates/ralphy-daemon/assets/ui/index.html` - the marker of the new part
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts` - the detail and the log frames
- `crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts` - the logs level
- `crates/ralphy-daemon/assets/ui/wb-daemon.ts` - its export
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the detail route
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the member of `WBDaemon`
- `crates/ralphy-daemon/assets/ui/main.ts` - the components
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css` - the pane, the log, the container query
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - `SHELL_FAMILY`
- `crates/ralphy-daemon/ui-tests/` - `wb-containers-detail.test.mjs`, `wb-containers-logs.test.mjs`, the barrel and the harness
  lists
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the detail type and the new hash
- `docs/DESIGN-SYSTEM.md` - the rows
- `docs/design-system/detail-pane.md` - (new) the pane, the key and value list, the masked value, the log
- `docs/design-system/segmented-control.md` - five values are allowed when they fit

Read also: `crates/ralphy-daemon/assets/ui/wb-containers-view.ts`, `crates/ralphy-daemon/assets/ui/styles/10-kanban.css`,
`crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`.

<!-- STAGE 2: order -->
**Order of operations:**
1. Run `ADE part`. Mockups 01 (the pane), 02 (Logs), 09 and 10 (the phone). Show only the tabs that exist: Overview and Logs.
2. The pane is a container query on the tab's width. Narrow: the pane covers the list and its close button becomes a back arrow,
   as `.kanban-detail` does.
3. Logs: keep the last 5,000 lines on the page. "Errors" keeps the lines from stderr and those with a word of a short list
   (`error`, `fatal`, `panic`, `exception`, ...), and the control says which. Following stops when the operator scrolls up and
   starts again at the end. Text goes in through `x-text` or a text node, never markup.
4. The timestamps switch opens the channel again with the other value, because only the engine knows the times.
5. Say nothing about secrets in Logs (D17). The masked value is the dots of the mockup, with a fixed length.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — selecting a container opens its detail, and its removal is told · Proof: `ui-tests: selecting a container opens its detail`
- C2.2 — an environment name shows with a mark of fixed length · Proof: `ui-tests: an environment value is a mark of one length`
- C2.3 — the error filter keeps the lines that report an error · Proof: `ui-tests: the error filter keeps the lines that report an error`
- C2.4 — the timestamp switch opens the log again with times · Proof: `ui-tests: the timestamp switch reads the log again`
- C2.5 — the page keeps the last 5,000 lines · Proof: `ui-tests: the log keeps its last 5000 lines`
- C2.6 — leaving Logs closes its channel · Proof: `ui-tests: a log channel closes with its tab`
- C2.7 — on a phone the detail takes the place of the list, and Back returns · Proof: `ui-tests: Back returns from the detail to the list`
Verify script: `docs/plans/containers-1426-c-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none; Stage 5 runs the browser check.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - Start, stop and restart: the Engine verbs
<!-- STAGE 3: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** The first verbs that change an engine: who may call them, what is checked and what is audited are fixed here
for all later ones. It passes 60k because the first verb of a class touches every place that lists verbs; half of it would ship
a class nobody can call.
<!-- STAGE 3: size -->
**Size:** ~70k tokens (a floor: brief, listed files, `Read also`; ~14k of it is code the stages before this one write)
**Depends on:** Stage 1, Stage 2
<!-- STAGE 3: items -->
**Items:** #1434
<!-- STAGE 3: scope -->
**Scope:** the detail header starts, stops and restarts a container through audited verbs that only an operator session can call
**Commit subject:** `feat(daemon): start, stop and restart a container (#1434)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-containers/` - the three operations with their own time limit
- `crates/ralphy-daemon/src/dispatch/engine.rs` - (new) the family: `is_engine`, the shape of a target
- `crates/ralphy-daemon/src/dispatch/verb.rs` - the class and the verbs (361 lines)
- `crates/ralphy-daemon/src/dispatch/verb/all.rs` - the verbs
- `crates/ralphy-daemon/src/dispatch/verb/class.rs` - the class
- `crates/ralphy-daemon/src/dispatch/argv.rs` - not a spawn
- `crates/ralphy-daemon/src/dispatch/tests/` - the name space and the count
- `crates/ralphy-daemon/src/routes/ws_command.rs` - the family is answered before repo routing (phase A split this file)
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs` - (new) the refusal of a bearer, the call, the reply
- `crates/ralphy-daemon/src/routes/ws_command/oneshot.rs` - the class
- `crates/ralphy-daemon/src/routes/audit_layer/` - (new) the split
- `crates/ralphy-daemon/src/routes/audit_layer.rs` - split first (453 lines): the target of a verb moves to a child module
- `crates/ralphy-daemon/src/audit/event.rs` - `engine` and `target`
- `crates/ralphy-daemon/src/wording.rs` - the failures
- `assets/wording/daemon.json` - their texts
- `crates/ralphy-daemon/tests/containers/` - the verbs
- `crates/ralphy-daemon/ui-tests/` - fixtures, `wb-containers-actions.test.mjs`, the barrel
- `crates/ralphy-daemon/assets/ui/wb-containers-actions.ts` - (new) which operations a state offers, the call, its progress
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts` - the header's buttons
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html` - the buttons and the error line
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the replies
- `crates/ralphy-daemon/assets/ui/wb-fail.ts` - only when a failure needs a row
- `crates/xtask/tests/ui_contract/reply_fields.rs` - the flat replies
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the new hash
- `docs/ARCHITECTURE.md` - §5 and §7: the Engine class is built

Read also: `crates/ralphy-daemon/src/dispatch/registry.rs`, `crates/ralphy-daemon/src/vault/access.rs`,
`crates/ralphy-daemon/src/routes/ws_command/registry_verbs.rs`, `crates/ralphy-daemon/tests/command_audit.rs`.

<!-- STAGE 3: order -->
**Order of operations:**
1. Class and verbs first; let the compiler list the matches to extend. A verb of the class is under `engine.`, and no other verb
   is.
2. `engine_verbs` refuses `Actor::Bearer` before anything else, as `vault/access.rs` refuses one; the console token's refusal is
   a `//` comment that names ADR-0076.
3. Check the engine ID and the object ID with the functions of Stage 1. The audit line is written once, by the daemon that runs
   the operation, with the container's name from the daemon's last list.
4. The buttons: Start when it is stopped; Restart and Stop when it runs. A running operation disables all three and shows which;
   the engine's error text shows under the header until the next operation or selection.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — every Engine verb is under `engine.` and nothing else is · Proof: `nextest -p ralphy-daemon every_engine_verb_is_under_the_engine_name_space`
- C3.2 — a malformed target never reaches the engine · Proof: `nextest -p ralphy-daemon a_malformed_target_never_reaches_the_engine`
- C3.3 — a bearer is refused every Engine verb, and an operator is not · Proof: `nextest -p ralphy-daemon a_bearer_is_refused_every_engine_verb`
- C3.4 — an operation writes one audit line that names its container · Proof: `nextest -p ralphy-daemon an_engine_operation_writes_one_audit_line`
- C3.5 — start, stop and restart reach the engine, and "already so" is ok · Proof: `nextest -p ralphy-containers start_stop_and_restart_reach_the_engine`
- C3.6 — an operation shows its progress and its error · Proof: `ui-tests: an operation shows its progress and its error`
Verify script: `docs/plans/containers-1426-c-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The ephemeral console and its cleanup in the daemon
<!-- STAGE 4: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** A process that runs inside a container as the operator, and an exec that kills: both must hit
exactly the shell they are for. It passes 60k because the console code it extends is large; the launch without its cleanup would
leave processes behind.
<!-- STAGE 4: size -->
**Size:** ~67k tokens (a floor: brief, listed files, `Read also`; ~10k of it is code the stages before this one write)
**Depends on:** Stage 3
<!-- STAGE 4: items -->
**Items:** #1435
<!-- STAGE 4: scope -->
**Scope:** the daemon opens a shell in a container as a console that ends with its page and leaves no process behind
**Commit subject:** `feat(daemon): a shell in a container that ends with its page (#1435)`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-containers/` - the choice of shell, the argv, whether the CLI is there, the cleanup exec
- `crates/ralphy-daemon/src/session/manager/custody.rs` - split first (490 lines), then the optional `shell` of an entry
- `crates/ralphy-daemon/src/session/manager/custody/` - the split and its tests
- `crates/ralphy-daemon/src/session/manager/ephemeral.rs` - (new) the 15-minute clock, the end hook, the sweep after a restart
- `crates/ralphy-daemon/src/session/manager.rs` - split first (499 lines), then the module and the close path
- `crates/ralphy-daemon/src/session/manager/` - the split; `pump.rs` and `attachment.rs`: the end and the last detach
- `crates/ralphy-daemon/src/session/spec/console.rs` - a spec from a fixed argv
- `crates/ralphy-daemon/src/session.rs` - `SessionInfo.ephemeral` (479 lines: one field, no split)
- `crates/ralphy-daemon/src/routes/ws_session.rs` - the open's `engine_shell`
- `crates/ralphy-daemon/src/routes/ws_session/console_launch.rs` - the launch; no desk record
- `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs` - only the branch (471 lines, no split)
- `crates/ralphy-daemon/src/routes/api_sessions.rs` - the flag in the list (454 lines, no split)
- `crates/ralphy-daemon/src/containers.rs` - whether a shell can be opened, per engine
- `crates/ralphy-daemon/src/containers/` - the cleanup call for the session manager
- `crates/ralphy-daemon/src/bin/session_test_child.rs` - a client that reports how it ended
- `crates/ralphy-daemon/tests/containers/` - the shell
- `crates/ralphy-daemon/ui-tests/fixtures/` - the changed replies

Read also: `crates/ralphy-daemon/src/session/manager/unattended.rs`,
`crates/ralphy-daemon/tests/sessions/console_command_ws.rs`.

<!-- STAGE 4: order -->
**Order of operations:**
1. Two split commits.
2. Crate: the argv is `docker -H <endpoint> exec -it -e RALPHY_SHELL=<token> <id> <shell>`, or the `podman` or `wslc` form. The
   shell is chosen before the launch by one API exec of `bash -c "exit 0"` (Windows: `powershell`, then `cmd`). The cleanup is
   the script that phase A measured; the token is an argument, never part of the script's text. It runs as
   the shell's own user, never `Privileged` (ADR-0105 D15, the ruling of phase A). The program is the resolved `docker.exe`: the
   bare name `docker` picks a shell script beside it and fails with OS error 193.
3. The token: 128 random bits. It is written to custody before the client starts, and removed after its cleanup succeeds.
4. The end, whatever ends it (the close route, the 15 minutes, the client's own exit, the daemon's stop): end the client, type
   nothing, then clean up. The manager does not know the crate: it gets the cleanup as an injected function.
5. The clock starts when the last page detaches and stops when one attaches. A daemon restart: take the shells out of custody
   before it drops the entries without a record, then clean each up when its engine first answers.
6. A failed cleanup sends one line to the attached page, if any, and one warning to the log: "The shell may still run in the
   container."

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 — the argv of a shell is fixed for each engine · Proof: `nextest -p ralphy-containers the_shell_argv_is_fixed_for_each_engine`
- C4.2 — `bash` is taken when the container has it, else `sh` · Proof: `nextest -p ralphy-containers bash_is_taken_before_sh`
- C4.3 — a shell with no page ends after its time, and a returning page keeps it · Proof: `nextest -p ralphy-daemon a_shell_with_no_page_ends_after_its_time`
- C4.4 — the client ends before the cleanup, and nothing is typed · Proof: `nextest -p ralphy-daemon the_client_ends_before_the_cleanup`
- C4.5 — a token left by a dead daemon is cleaned up at the next start · Proof: `nextest -p ralphy-daemon a_shell_left_by_a_dead_daemon_is_cleaned_up`
- C4.6 — a failed cleanup is told to the page · Proof: `nextest -p ralphy-daemon a_failed_cleanup_is_told_to_the_page`
- C4.7 — an engine with no command-line program gives the reason · Proof: `nextest -p ralphy-daemon an_engine_without_its_program_offers_no_shell`
- C4.8 — the cleanup hits only the shell of its token · Proof: `nextest -p ralphy-containers the_cleanup_names_its_token_as_an_argument`
Verify script: `docs/plans/containers-1426-c-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none for the stage; the real cleanup is in End-to-end verification.
<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - Shell opens a tab that the desk does not keep
<!-- STAGE 5: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 5: tier-rationale -->
**Tier rationale:** The desk adopts, records and restores each session in several modules; one missed path brings a dead shell
back. It passes 60k because the desk keeps sessions in seven modules, and all of them must agree.
<!-- STAGE 5: size -->
**Size:** ~71k tokens (a floor: brief, listed files, `Read also`; ~10k of it is code the stages before this one write)
**Depends on:** Stage 2, Stage 4
<!-- STAGE 5: items -->
**Items:** #1435
<!-- STAGE 5: scope -->
**Scope:** the Shell button opens a console tab that ends when it closes and never becomes a desk window
**Commit subject:** `feat(ade): open a shell in a container (#1435)`

<!-- STAGE 5: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-containers-actions.ts` - Shell and its reason when it is not there
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html` - the button
- `crates/ralphy-daemon/assets/ui/wb-console-ephemeral.ts` - (new) the open, the tab, the close, the reload
- `crates/ralphy-daemon/assets/ui/wb-console-api.ts` - the member of `WBConsole`
- `crates/ralphy-daemon/assets/ui/wb-session-route.ts` - the `engine_shell` fields (406 lines)
- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts` - a launch with no record (399 lines)
- `crates/ralphy-daemon/assets/ui/wb-console-spawn-records.ts` - no birth record
- `crates/ralphy-daemon/assets/ui/wb-desk-restore.ts` - no adoption; back into a tab
- `crates/ralphy-daemon/assets/ui/wb-desk-folds.ts` - only when it reads the same list
- `crates/ralphy-daemon/assets/ui/wb-tabs-store.ts` - split first (467 lines), then the close that ends the session
- `crates/ralphy-daemon/assets/ui/wb-tabs-store-close.ts` - (new) the split
- `crates/ralphy-daemon/assets/ui/globals-sessions.d.ts` - the flag
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the member
- `crates/ralphy-daemon/src/tests/families.rs` - `CONSOLE_FAMILY`
- `crates/ralphy-daemon/ui-tests/` - `wb-console-ephemeral.test.mjs`, `wb-api-members.test.mjs`, the barrel
- `docs/design-system/tab.md` - the tab of a shell
- `tests/browser/containers/` - detail, logs, phone, operations and shell
- `changelog.d/1431.md` - (new) the fragment of this phase

Read also: `crates/ralphy-daemon/assets/ui/wb-vault-command.ts`, `crates/ralphy-daemon/assets/ui/wb-console-close.ts`,
`crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs`.

<!-- STAGE 5: order -->
**Order of operations:**
1. One split commit.
2. Write one predicate for "this session is ephemeral" and use it in adoption, birth, records and folds. List with `grep` each
   reader of the session list and each writer of a desk record, and put that list in the report.
3. Shell opens `<container> · shell` in a tab. Closing the tab ends the session. A page that loads and finds a live ephemeral
   session shows it in a tab again, so a phone that reloads keeps its shell; it is never a window of the desk.
4. An ended shell offers no start again. Without the engine's program, the button is disabled and its title says which program.
5. `WBConsole` gains one member: a design change that `wb-api-members.test.mjs` records.
6. Run `Browser check`: `containers-detail.png` (01), `containers-logs.png` (02), `phone-list.png` (09), `phone-logs.png` (10),
   `shell-tab.png` (11).

<!-- STAGE 5: checks -->
**Checks:**
- C5.1 — Shell opens a tab on a session with no desk record · Proof: `ui-tests: Shell opens a tab with no desk record`
- C5.2 — a reload shows the shell in a tab and adopts nothing · Proof: `ui-tests: a reload keeps the shell out of the desk`
- C5.3 — closing the tab ends the session · Proof: `ui-tests: closing the shell tab ends its session`
- C5.4 — Shell is disabled with its reason · Proof: `ui-tests: Shell says which program is missing`
- C5.5 — an ended shell offers no start again · Proof: `ui-tests: an ended shell offers no start again`
Verify script: `docs/plans/containers-1426-c-verify-stage-5.py`

<!-- STAGE 5: manual -->
**Manual verification (if any):** none
<!-- END STAGE 5 -->
---
