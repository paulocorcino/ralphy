# Containers A: read the container engines of this machine (#1427, #1428) - Staged Execution Plan

<!-- scaffolded 2026-12-26 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/containers-1426-a.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/containers-1426-a-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/containers-1426-a.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/containers-1426-a.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/containers-1426-a-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/containers-1426-a/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/containers-1426-a.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/containers-1426-a.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close containers-1426-a with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # a new leaf crate and the list of fields that keeps secrets out of the page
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
`chore(plans): land containers-1426-a staged plan + verify scripts`: the plan, `_verify.py`,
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
Issues #1427 and #1428: a **Containers** rail item opens a canvas tab with the container engines of this machine, their
containers grouped by engine and compose project, and a state with a reason for each engine that cannot be read. Read first:
ADR-0105 D1 to D9, D17, D21 to D23 (`docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`) and
`docs/research/containers-spike-0105.md`.

Out of scope here: live updates, load, WSL containers (phase B), the detail pane (C), peers (D).

What the investigation found, and what this phase does about it:
- **The bounded spawn exists.** ADR-0105 D1 asks for a spawn with a timeout and an output cap in `ralphy-proc-util`;
  `output_within` (`src/output.rs`) is it, with tests. Nothing is added. The criterion of #1427 is met by it.
- **The 1 MiB cap is for details.** #1427 says "1 MiB per answer"; ADR-0105 D21 caps a history or a detail answer. A list of
  2,000 containers is larger than 1 MiB raw, so the list is capped by its count and the detail (phase C) by its size.
- **The program-name ratchet needs three exceptions, not one:** the version probe in `ralphy-core/src/environment.rs`, and
  `ralphy-machine/src/cgroup.rs` and `ralphy-machine/src/ports/system.rs`, which hold labels and start nothing. Stage 1 corrects
  the Compliance text of ADR-0105.
- **No console token and no MCP server exist in the daemon** (ADR-0076 is proposed). D12 is built as far as it can be tested: a
  caller with an `Authorization` header reads only `?local=1`, which is what a peer sends. The refusal of a console token comes
  with ADR-0076; a `//` comment beside the check says so, as `mux/kinds/machine.rs` does.
- **The switch is local.** "Turns the view off for that daemon" (D22): the page switches the daemon it is connected to, as the
  plan quota does. A peer is switched in its own ADE, and shows "off" in the list.
- **The connector of the engine tunnel is built here,** because the fake engine of the tests needs the same transport. Phase B
  adds WSL containers on top of it. Stage 1 therefore takes the measurements that must come before it.
- **Ruling on D15 (parent, after the first run of Stage 1).** An exec as user 0 cannot read the environment of a process of another
  user, and still ends with 0. A `Privileged` exec is rejected: it runs the `sh` of an image nobody checked with full rights over
  the host. The cleanup is one exec with no extra privilege, as the user the shell runs as (no `User` field, so the engine's
  default, as `exec -it` uses). It finds the processes that hold the token, keeps their session IDs, sends the hang-up, and 2 s
  later kills each process that holds the token or is in one of those sessions. It never takes session 0 or the session of PID 1.
  It prints how many are left, and a number above 0 or a failed exec is "the shell may still run". A process that left the session
  and changed its user can stay; the ADR states this limit.
- **Ruling on D4 (parent).** The sweep stays, once per daemon start, as a second protection: a killed daemon left no tunnel. The
  marker ID is new at each start. It may end a tunnel of a second live daemon of the account, which opens a new one at its next call.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: endpoints are checked by shape: C3.3; the first query with an ID is in phase C (C1.7)
- failure modes: C2.4, C3.1, C3.4
- idempotency / retry: a dead tunnel is replaced at the next call: C2.5; a search is reused for 60 s: C3.6
- authorization: C3.9; the console token waits for ADR-0076 (Context)
- concurrency / ordering: two pages that open the view at once share one search: C3.6
- data lifecycle: not in scope — nothing is persisted but the switch, in `daemon.toml`: C3.8
- external-dependency failure: a hung engine and a missing one: C3.1, C3.4
- state transitions: the switch goes off while a page is open: the next read answers "off": C3.8
- observability: a search logs each endpoint and its state once, with no value of a container

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **`bollard = "=0.22.0"`** with its default features, only in `ralphy-containers`. Rejected: driving the CLIs; one process per
  read, and two JSON shapes (ADR-0105, Considered options).
- **The transport enum** — `Transport::{Socket(Endpoint), EngineTunnel(TunnelCommand)}`; `TunnelCommand` is a program and a
  fixed argv. Rejected: a trait per engine; the engines are a closed list with one consumer.
- **The reply of `GET /api/containers`** — `{ "daemons": [{ "daemon", "state": "on" | "off", "engines": [{ "id", "kind",
  "state", "reason"?, "version", "cpus", "memory", "experimental", "limited", "containers": [...], "more" }] }] }`. `daemons` is
  a list from the start, with one row until phase D. Rejected: a flat engine list; it cannot express a host that did not answer.
  Every field a later phase adds is optional, so `PEER_PROTOCOL_VERSION` stays 7.
- **The switch** — key `containers` in `daemon.toml`, absent = on; verb `containers.enable`, modeled on `quota.enable`.
- **The fake in the daemon** — `crates/ralphy-daemon/src/bin/daemon_engine_test_child.rs` includes the code of
  `crates/ralphy-containers/src/bin/engine_test_child.rs` with `#[path]`. Rejected: an environment variable read by production
  code; the issue forbids a test hook.
- **`router_with_engines`** — one more public constructor beside `router_with_neighbor_ports`, for the integration tests.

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
- Branch: `feat/1427-containers-read`. The parent creates it at Stage 0 with `git switch -c`, in this tree, from the landing
  commit on `feat/containers-1426`.
- Worktree setup: one tree for the whole program, `C:/Dev/ralphy/.claude/worktrees/containers-1426`, so the incremental build stays warm. Every shell runs
  with `CARGO_TARGET_DIR` unset and `CARGO_BUILD_JOBS=4` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is stopped
  through its handle. Real engines are shared with the operator: every object a check makes has the label
  `ralphy.check=1426` and a name that starts with `ralphy-check-`, and is removed by its ID. Never touch another container,
  image, volume or network, never restart Docker Desktop, never run `wsl --shutdown`.
- Machine: never stop a process by its name; the operator's own daemon runs here. Never run `scripts/update-ralphy.ps1`,
  never restart the WSL peer daemon, never run `cargo clean`. Never print the environment: it holds real secrets.
- Commit style: one commit per stage, holding the code and its report
  `containers-1426-a-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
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
You are executing Stage {{N}} of Containers A: read the container engines of this machine (#1427, #1428).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/containers-1426-a.md` you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:/Dev/ralphy/.claude/worktrees/containers-1426/AGENTS.md`, `C:/Dev/ralphy/.claude/worktrees/containers-1426/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/containers-1426
Branch: feat/1427-containers-read
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/containers-1426-a-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/containers-1426-a-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/logs/containers-1426-a-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-containers-1426-a-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/containers-1426-a_reviewer_<seq>.md`, `<seq>` from `001` per run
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

- `Cargo.lock`: Stage 2, Stage 3
- `crates/ralphy-containers/`: Stage 2, Stage 3
- `docs/ARCHITECTURE.md`: Stage 2, Stage 3

## End-to-end verification (after final stage)
First the Final gates, on the clean tree after the last stage: `python -B docs/plans/_containers_checks.py final`. Then
`verify-all`, which reads their logs. Then what no gate proves:

Run the browser check of Stage 4 only if a commit after it changed the ADE. Read `containers-read.png` beside the mockup
`docs/design-system/containers/01-containers-overview.png` (the list only).

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Measure what the decision left open | judgment | standard | opus | 5/5 | `6a66c9a73` | integrated | stage-1-report |
| 2 | The crate: one client, two transports | critical | extended | opus | 8/8 | `2e33a483c` | integrated | stage-2-report |
| 3 | Discovery, states, the route and the switch | judgment | extended | opus | 9/9 | `3182c873d` | integrated | stage-3-report |
| 4 | The Containers tab and its setting | standard | standard | sonnet | 6/6 | `734631e04` | integrated | stage-4-report |

Review: `reports/containers-1426-a_reviewer_001.md`, `pass-with-fixes`, fixes in `0761bb706`. At that commit the Final gates, the
doctests, `verify-all` and the browser check with real Docker engines are green.

Stage 1 ran twice: its first run stopped on D15, and the ruling is in `## Context`.

<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Measure what the decision left open
<!-- STAGE 1: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** An answer that differs from the expected one changes D4 or D15, so the measurement decides; no code depends
on taste.
<!-- STAGE 1: size -->
**Size:** ~10k tokens (a floor: brief, listed files, `Read also`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1432, #1435 (the measurements each asks for before its code)
<!-- STAGE 1: scope -->
**Scope:** the engine tunnels left after a kill, the pool's idle timer and the cleanup of a shell are measured and written down
**Commit subject:** `docs(containers): measure the tunnels, the idle timer and the shell cleanup (#1432, #1435)`

<!-- STAGE 1: files -->
**Files:**
- `docs/research/containers-spike-0105.md` - three new sections (T6 tunnels after a kill, T7 idle timer, D8 shell cleanup) and
  the answers
- `docs/research/containers-spike-0105/M-1426-results.log` - (new) the `RESULT` lines and their raw output
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md` - "Not measured" and Compliance: what is now measured, the stale
  "CLI fallback", three ratchet exceptions, D1's spawn

<!-- STAGE 1: order -->
**Order of operations:**
1. Build the probe from the spike code in `C:/Dev/ralphy/.ralphy/spikes/containers-probe` (ignored by git, read by absolute
   path; it has its own `target/`). Add the modes you need there; nothing of it enters the repo.
2. Tunnels: with the marker `RALPHY_ENGINE_TUNNEL=<id>` in the argv of D4, hold an event stream, end the probe by its PID, and
   count the `dial-stdio` processes in the session after 1, 5 and 30 s. Then run the sweep of D4 from another ID, and check that
   a tunnel with the current ID survives it.
3. Idle timer: add `pool_timer(TokioTimer)`; find an idle time and a cap on idle connections that close a tunnel with no later
   request.
4. Shell cleanup, on Docker and on `wslc`: start `exec -it -e RALPHY_SHELL=<token> <id> sh` in a ConPTY with a child `sleep`,
   end the client, then run the cleanup of `## Context` § Ruling on D15. Try `busybox` and `debian` as root, `debian` as user 1000,
   and a root shell with a child that runs as user 1000. `RESULT shell-cleanup <engine> left=0` is written only when all four leave 0.
5. Write each answer as one line `RESULT <name> <engine> <key>=<value>` in the log and as prose in the document. When a value is
   not the one its check names, STOP and return the fact: D4 or D15 needs a ruling before Stage 2.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — a tunnel left by a dead daemon is ended by the sweep · Proof: `grep "RESULT tunnel-sweep wslc left=0" M-1426-results.log`
- C1.2 — the pool closes an idle tunnel with no later request · Proof: `grep "RESULT idle-timer wslc closed=yes" M-1426-results.log`
- C1.3 — the cleanup leaves no process of the shell on Docker · Proof: `grep "RESULT shell-cleanup docker left=0" M-1426-results.log`
- C1.4 — the cleanup leaves no process of the shell on WSL containers · Proof: `grep "RESULT shell-cleanup wslc left=0" M-1426-results.log`
- C1.5 — the ADR names no fallback that is not there · Proof: `grep zero "the CLI fallback of D2 covers" 0105-the-ade-shows-the-containers-of-each-host.md`
Verify script: `docs/plans/containers-1426-a-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none; the probe uses the real engines of this machine, under the rules of `Shared runtime`.
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The crate: one client, two transports, the field list and the fake engine
<!-- STAGE 2: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** The field list is the barrier that keeps secrets out of every later answer, and the public API of the crate
is what six phases call.
<!-- STAGE 2: size -->
**Size:** ~34k tokens (a floor: brief, listed files, `Read also`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1427
<!-- STAGE 2: scope -->
**Scope:** `ralphy-containers` lists the containers of an engine through one client over either transport, with only the fields
that may be shown
**Commit subject:** `feat(containers): a crate that reads a container engine (#1427)`

<!-- STAGE 2: files -->
**Files:**
- `Cargo.toml` - the member, its workspace entry, and `bollard = "=0.22.0"`
- `Cargo.lock` - the new crates
- `deny.toml` - only what `cargo deny check` asks for; a `wrappers` ban of `bollard` outside the crate when it fits
- `crates/ralphy-containers/` - (new) the crate: endpoint, transport, tunnel, client, kind, shown fields, list, limits, fake,
  tests, fixtures
- `crates/xtask/tests/crate_dependencies.rs` - the leaf rule, and a new test over the full `cargo metadata` graph
- `crates/xtask/tests/ratchets/engine_programs.rs` - (new) the program names outside the crate, with the three exceptions
- `crates/xtask/tests/ratchets/main.rs` - its `mod` line
- `docs/ARCHITECTURE.md` - §4, §5, §6 rows: no longer planned; §8: the two new checks
- `docs/TESTING.md` - the engine fake: no longer planned

Read also: `crates/ralphy-machine/Cargo.toml`, `crates/ralphy-machine/src/lib.rs`,
`crates/xtask/tests/ratchets/process_walk.rs`, `crates/ralphy-proc-util/src/output.rs`,
`docs/research/containers-spike-0105.md`, `deny.toml`.

<!-- STAGE 2: order -->
**Order of operations:**
1. Create the crate from the pattern of `crates/ralphy-machine`. Enable `process`, `io-util`, `time` and `sync` of `tokio`.
2. Write `engine_test_child`: HTTP/1.1 over standard input and output, answers from a fixture folder, a call log, and arguments
   for a delay, a chosen API version and an early death.
3. Port the connector of the spike (`tunnel.rs`: `Join<ChildStdout, ChildStdin>` behind a pooled `hyper-util` client) and add
   what it lacks: `no_window`, the pool timer and idle cap of Stage 1, a 5 s health check, closing the pipes instead of a kill.
4. One constructor makes a client and negotiates before it returns, so no caller can hold one that has not (D3). It sets the 10
   s call limit. Test it against API 1.44 and 1.49.
5. The answer types are Ralphy's own structs, built field by field from the `bollard` models in one module (`shown`). A value
   that may not be shown becomes `Masked`, a type with no way to its content. Run `Engine test` for each check.
6. Run `cargo deny check` once. Add the two xtask checks with a planted violation for each.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — no call, `ping` included, comes before the negotiation · Proof: `nextest -p ralphy-containers every_engine_is_negotiated_before_its_first_call`
- C2.2 — no value outside the D17 list reaches a list answer · Proof: `nextest -p ralphy-containers a_list_answer_holds_no_value_outside_the_field_list`
- C2.3 — 2,001 containers give 2,000 and `more: 1` · Proof: `nextest -p ralphy-containers the_list_stops_at_2000_and_counts_the_rest`
- C2.4 — a call that hangs ends at its limit · Proof: `nextest -p ralphy-containers a_call_ends_at_its_time_limit`
- C2.5 — a tunnel that died is replaced at the next call · Proof: `nextest -p ralphy-containers a_dead_tunnel_is_replaced_at_the_next_call`
- C2.6 — an idle tunnel closes with no later request · Proof: `nextest -p ralphy-containers an_idle_tunnel_is_closed_by_the_pool_timer`
- C2.7 — no other package depends on `bollard` · Proof: `nextest -p xtask only_the_containers_crate_depends_on_bollard`
- C2.8 — no other crate names an engine program · Proof: `nextest -p xtask engine_programs_are_named_by_the_containers_crate_only`
Verify script: `docs/plans/containers-1426-a-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - Discovery, engine states, the read route and the switch
<!-- STAGE 3: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Which failure is which state decides what the operator is told, and the route's shape is read by peers of
other versions.
<!-- STAGE 3: size -->
**Size:** ~59k tokens (a floor: brief, listed files, `Read also`; ~12k of it is code the stages before this one write)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1427, #1428
<!-- STAGE 3: scope -->
**Scope:** `GET /api/containers` answers every engine of this machine with its containers or its reason, only when asked, and a
switch turns it off
**Commit subject:** `feat(daemon): the containers of this machine as a route (#1427, #1428)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-containers/` - search, engine states, `/info` facts, "experimental" and "limited"
- `crates/ralphy-daemon/src/containers.rs` - (new) the daemon's owner of the crate: one lazy search, its 60 s memory, the switch
- `crates/ralphy-daemon/src/containers/` - (new) its child modules
- `crates/ralphy-daemon/src/routes.rs` - split first (481 lines): move the dependencies struct and its test constructors out;
  then the area
- `crates/ralphy-daemon/src/routes/dependencies.rs` - (new) the split of `routes.rs`
- `crates/ralphy-daemon/src/routes/api_containers.rs` - (new) the route
- `crates/ralphy-daemon/src/routes/shared.rs` - the shared `Containers`
- `crates/ralphy-daemon/src/lib.rs` - `router_with_engines` and the module
- `crates/ralphy-daemon/src/serve.rs` - the search of this machine in the dependencies
- `crates/ralphy-daemon/src/dispatch/verb.rs` - `containers.enable`
- `crates/ralphy-daemon/src/dispatch/verb/all.rs` - the verb
- `crates/ralphy-daemon/src/dispatch/verb/class.rs` - its class
- `crates/ralphy-daemon/src/dispatch/argv.rs` - the verb is not a spawn
- `crates/ralphy-daemon/src/dispatch/tests.rs` - split first (487 lines), then the verb count
- `crates/ralphy-daemon/src/dispatch/tests/` - (new) the split
- `crates/ralphy-daemon/src/routes/ws_command.rs` - split first (499 lines): `file.preview` moves out; then the call of the new
  verb
- `crates/ralphy-daemon/src/routes/ws_command/preview_verb.rs` - (new) the split
- `crates/ralphy-daemon/src/routes/ws_command/containers_verbs.rs` - (new) the switch
- `crates/ralphy-daemon/src/bin/daemon_engine_test_child.rs` - (new) the fake for the daemon's tests
- `crates/ralphy-daemon/Cargo.toml` - the dependency
- `Cargo.lock` - the edge
- `crates/ralphy-daemon/tests/containers/` - (new) the integration tests of the routes
- `crates/ralphy-daemon/ui-tests/fixtures/` - `api-containers.json` and the reply of the switch
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md` - D5: the ID of a Podman engine
- `docs/ARCHITECTURE.md` - §7 and §9 rows: the read route is built

Read also: `crates/ralphy-daemon/src/quota/setting.rs`, `crates/ralphy-daemon/src/routes/ws_command/quota_verbs.rs`,
`crates/ralphy-daemon/tests/quota_peer.rs`, `crates/ralphy-daemon/src/routes/api_quota.rs`.

<!-- STAGE 3: order -->
**Order of operations:**
1. Three split commits, one per file marked `split first`.
2. In the crate: the endpoints of D5 (`tcp://`, `ssh://` and a pipe with a server name are remote; `DOCKER_HOST` and the current
   context read from their files, the platform defaults, both Docker Desktop pipes, the Podman sockets), tried in parallel, 2 s
   each and 3 s in all; engines with one ID are one. **Podman makes a new
   `info.ID` for each call** (measured on 3.4.4), so the ID of a Podman engine, for the search and in the route, is made from
   `Name` and `DockerRootDir`, which are stable. The podman fixture answers a new `info.ID` each time, and C3.2 covers both
   kinds. Write this fact in D5 of the ADR. A closed `EngineState` holds the D7 states and the D6 refusal.
3. "Not installed" shows no row when no other endpoint of that kind is known; a machine with no engine at all gets one line that
   says so. Every other state has a row.
4. In the daemon: nothing starts at boot. The first read searches; two reads at once share the search; a search older than 60 s
   is made again. The switch follows `quota/setting.rs`.
5. Run `Daemon engine test` for each daemon check, and write the goldens.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — a hung endpoint does not hold up the others · Proof: `nextest -p ralphy-containers a_hung_endpoint_ends_the_search_at_its_limit`
- C3.2 — two endpoints with one engine ID give one engine · Proof: `nextest -p ralphy-containers two_endpoints_of_one_engine_are_one_engine`
- C3.3 — a remote endpoint is shown and never called · Proof: `nextest -p ralphy-containers a_remote_endpoint_is_not_supported_and_never_called`
- C3.4 — each failure of D7 gives its own state · Proof: `nextest -p ralphy-containers each_failure_has_its_own_engine_state`
- C3.5 — a Podman engine with the cgroupfs manager is "limited" · Proof: `nextest -p ralphy-containers a_podman_engine_with_cgroupfs_is_limited`
- C3.6 — a second read within 60 s makes no new search · Proof: `nextest -p ralphy-daemon a_search_is_reused_for_60_seconds`
- C3.7 — the route keeps its shape · Proof: `nextest -p ralphy-daemon the_local_route_answers_engines_and_containers`
- C3.8 — with the switch off, no engine is called and the answer says "off" · Proof: `nextest -p ralphy-daemon a_daemon_with_the_view_off_reads_nothing`
- C3.9 — a bearer gets `?local=1` only, and a wrong one gets nothing · Proof: `nextest -p ralphy-daemon a_bearer_reads_only_the_local_list`
Verify script: `docs/plans/containers-1426-a-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The Containers tab and its setting
<!-- STAGE 4: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** A new canvas tab from an existing pattern (Resources, Spend); the judgment is the grouping and the state
texts. It passes 60k because the tab, its switch and the component entries are one outcome, on six existing patterns.
<!-- STAGE 4: size -->
**Size:** ~63k tokens (a floor: brief, listed files, `Read also`)
**Depends on:** Stage 3
<!-- STAGE 4: items -->
**Items:** #1427, #1428
<!-- STAGE 4: scope -->
**Scope:** the rail item opens a tab with the engines and containers of this machine, filtered and grouped, or the reason there
is none
**Commit subject:** `feat(ade): a Containers tab with the engines of this machine (#1427, #1428)`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/index.html` - the rail button under Changes, the part marker, the stylesheet
- `crates/ralphy-daemon/assets/ui/detached.html` - the stylesheet link
- `crates/ralphy-daemon/assets/ui/detached-fence.html` - the stylesheet link
- `crates/ralphy-daemon/assets/ui/detached-resources.html` - the stylesheet link
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css` - (new) the styles of the tab
- `crates/ralphy-daemon/assets/ui/wb-containers.ts` - (new) the component of the tab
- `crates/ralphy-daemon/assets/ui/wb-containers-view.ts` - (new) pure: grouping, filters, state and status texts
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts` - (new) the types of the replies
- `crates/ralphy-daemon/assets/ui/wb-containers.part.html` - (new) the markup
- `crates/ralphy-daemon/assets/ui/wb-containers-setting.ts` - (new) the switch
- `crates/ralphy-daemon/assets/ui/wb-settings.ts` - the section (476 lines: one data row; split first when it passes 495)
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html` - the switch row
- `crates/ralphy-daemon/assets/ui/wb-tabs-panes.ts` - the tab id in `PANELESS_TABS`
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the route
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the window event and the reply of the switch
- `crates/ralphy-daemon/assets/ui/main.ts` - the two components
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - `SHELL_FAMILY`
- `crates/ralphy-daemon/ui-tests/` - `wb-containers.test.mjs`, `wb-containers-setting.test.mjs`, `index.mjs`,
  `harness-components.mjs`
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the reply types a peer writes, and the new hash at version 7
- `docs/DESIGN-SYSTEM.md` - the rows of the new components
- `docs/design-system/container-row.md` - (new) the engine row, the compose group row and the container row
- `tests/browser/containers/` - (new) README and `wb_containers_1426.py`
- `tests/browser/README.md` - the folder's row
- `changelog.d/1427.md` - (new) the fragment of this phase

Read also: `crates/ralphy-daemon/assets/ui/wb-spend-panel.ts`, `crates/ralphy-daemon/assets/ui/wb-quota-setting.ts`,
`crates/ralphy-daemon/assets/ui/wb-resources-ports.ts`, `crates/ralphy-daemon/assets/ui/wb-fleet.ts`,
`crates/ralphy-daemon/assets/ui/styles/14-resources.css`, `crates/ralphy-daemon/ui-tests/wb-quota-setting.test.mjs`,
`crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`.

<!-- STAGE 4: order -->
**Order of operations:**
1. Run `ADE part`. Mockup: `docs/design-system/containers/01-containers-overview.png`, the list on the left; CPU, memory and the
   "Live" mark come in phase B, the pane on the right in phase C.
2. The tab icon is a Bootstrap class (`bi bi-box`); the rail icon is Lucide (`container`). The host header is an `.env-group`
   with the texts of `$store.projects` (`groupLabel`, `osOf`), so it reads like the Projects sidebar.
3. Rows: name, ports, status with health, exit code and time through `wb-time.ts`. Groups fold. "Running / All" is a segmented
   control; the text filter matches name, image, port and project.
4. With the switch off, the tab says so with one button that opens the setting, and the rail item's title says why.
5. Run `Browser check` for `containers-read.png` (mockup 01).

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 — the list groups by host, engine, compose project and "Single containers" · Proof: `ui-tests: containers group by host, engine and compose project`
- C4.2 — each engine state has its text · Proof: `ui-tests: an engine that cannot be read says why`
- C4.3 — the filters narrow the list · Proof: `ui-tests: Running and the text filter narrow the list`
- C4.4 — an exited container shows its code and when it ended · Proof: `ui-tests: an exited container shows its code and its time`
- C4.5 — with the view off the tab names the setting · Proof: `ui-tests: a view that is off says where to turn it on`
- C4.6 — the switch writes the setting of this daemon · Proof: `ui-tests: the containers switch turns the view off`
Verify script: `docs/plans/containers-1426-a-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none for the stage; the operator can look with the Podman of the WSL distro after phase D.
<!-- END STAGE 4 -->
---
