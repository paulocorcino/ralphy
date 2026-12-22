# Resources C (#1452): the CPU and memory meter of the local machine - Staged Execution Plan

<!-- scaffolded 2026-12-22 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/resources-1449-c.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/resources-1449-c-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/resources-1449-c.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/resources-1449-c.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/resources-1449-c-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/resources-1449-c/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/resources-1449-c.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/resources-1449-c.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close resources-1449-c with end-to-end summary`, so the tree ends clean.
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
`chore(plans): land resources-1449-c staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase C of the program `docs/plans/resources-1449.md` (epic #1449, issue #1452, ADR-0107 slice 1a: D1, D2, D5, D6,
D7, D8, D10, D14). It depends on phase A: the daemon's `sampler::Sampler<M>` (`sampler.rs`), with `hold(metric,
every)`, `hold_forever(metric, every)` and one task per instance that calls `Fn(&BTreeSet<M>)` with the metrics due.

The first path from end to end: the header of the local machine in the Projects tree shows two bars, CPU and memory,
with a tooltip of the exact numbers; a click opens the load summary under the header (CPU; memory used of total;
commit on Windows, swap on Linux and macOS). Disks, network and GPU in the summary come in phases F and I; until then
the summary shows only CPU and memory (no "—" rows for parts no phase has built yet). Peers come in phase D: here
the `meter` frame carries one entry, the local daemon.

**Layout this phase fixes** (later phases extend it, never move it):
- `crates/ralphy-machine/` — a leaf crate (D2). `src/lib.rs`: the public API — `Reader` (keeps the previous reading
  of each cumulative counter), `Reader::new()`, `Reader::read(&mut self, parts: Parts) -> Reading`, `Parts { cpu:
  bool, memory: bool }` (later phases add fields), `Reading { at_ms: u64, cpu: Known<Cpu>, memory: Known<Memory> }`,
  `Known<T> = Result<T, Unknown>` with `enum Unknown { NotAllowed, TimedOut, NotSupported, Failed }` (a closed
  set; the daemon maps each to the tooltip text), `describe() -> Machine { logical_cpus, memory_total }`.
  `src/cpu.rs` (CPU times → busy share, total and per core, at most 100 %, D6), `src/memory.rs` (`Memory { used,
  total, commit: Option<(used, limit)>, swap: Option<(used, total)> }`). `src/parse/{linux,macos,windows}.rs` —
  pure parsers and converters compiled on every platform and public (`ralphy_machine::parse::linux::proc_stat(&str)`,
  `meminfo(&str)`; `parse::windows::memory(MemoryStatus, PerformanceInfo)`; `parse::macos::memory(VmStatistics,
  page_size, SwapUsage)` with plain-number input structs). `src/sys/{windows,linux,macos}.rs` — the native calls only,
  each behind `#[cfg(target_os = ...)]`: `GetSystemTimes` and `NtQuerySystemInformation
  (SystemProcessorPerformanceInformation)`, `GlobalMemoryStatusEx` and `GetPerformanceInfo`; `/proc/stat` and
  `/proc/meminfo`; `host_statistics64`, `host_processor_info`, `vm.swapusage`. Recorded data in
  `crates/ralphy-machine/tests/fixtures/{linux,macos,windows}/`; the public-API tests in `tests/readings.rs`; the one
  live probe in `tests/probe.rs`.
- `crates/ralphy-daemon/src/machine.rs` + `machine/` — the daemon's machine module: `Machine` (owns one
  `Sampler<MachineMetric>` with `enum MachineMetric { Load }` and the permanent hold `Load` at 5 s, the latest
  `Reading`, the `History`, and a `tokio::sync::watch` of the latest meter entry), `machine/history.rs` (720 points
  at 5 s; 1,440 minute points with mean and peak; P7), `machine/wire.rs` (the serde shapes of the frames),
  `machine/tests.rs`. The reading source is a parameter: `Machine::start(read: ReadFn)` with `type ReadFn =
  Box<dyn FnMut(Parts) -> Reading + Send>`; production passes `ralphy_machine::Reader`, tests pass a fake.
- `crates/ralphy-daemon/src/mux/kinds/machine.rs` — the `machine` channel kind. Open payload `{"level": "meter"}`
  (phase F adds `"detail"`; any other level is refused). On open it sends the latest entry at once, then one frame
  per new reading (every 5 s). Frame: a command frame, verb `machine.meter`, payload `{"daemons": [Entry]}` where
  `Entry = {"daemon": "<daemon id or 'local'>", "state": "live", "at": <ms>, "cpu": <0..100 or null>, "memory":
  {"used": n, "total": n} or null, "commit": {"used": n, "limit": n} or null, "swap": {"used": n, "total": n} or
  null, "unknown": {"<field>": "<reason word>"}}`. A `null` field has its reason in `unknown`. The shape is pinned
  by the golden fixture `crates/ralphy-daemon/ui-tests/fixtures/machine-meter.json`.
- ADE: `wb-machine-store.ts` (the one meter store per page: Alpine store `machine`, one `machine` channel per page,
  entries by daemon id, pure helpers for the bar level and the tooltip text), `wb-machine-meter.ts` (component
  `wbMachineMeter`: the two bars and the summary's open state), `wb-machine-meter.part.html` (in `.env-group`),
  `wb-machine-summary.part.html` (under the header, in `.env-block`), `styles/14-resources.css` (P8: classes
  `machine-meter-*`, `machine-summary-*`). Bar levels: under 80 % plain; 80 to 94 % `is-warn` (`--warn`); 95 % and
  over `is-high` (`--danger`), as the plan quota ring colors its levels.

**Decisions recorded here:**
- P2 of the program: `machine` opens for any socket the `/ws` guard admits; a `//` comment beside
  `kinds/machine.rs` `open` says the console-token refusal comes with ADR-0076.
- The local header shows always (ADR-0107 D14, user story 3): `WBFleet` builds the local group whenever the daemon
  knows itself, not only when it has peers (`wb-fleet.ts`: "With peers, this computer keeps its header even when it
  has no project"). A ui-test that pins the old rule changes with it; that is the decided behavior, not a weaker
  check.
- The live probe: one `#[ignore]` test, `a_live_reading_has_cpu_and_memory` in `tests/probe.rs`, which later phases
  extend instead of adding new ignored tests. `IGNORED_TESTS` in `crates/xtask/tests/ratchets/skipped_tests.rs`
  goes from 15 to 16, with a comment line that names the probe (the same way the WSL live test raised it to 15).
  Rejected: an `examples/` binary with no assertion — it checks nothing a person can read as pass or fail.
- `wb-daemon.ts` has 500 lines: Stage 4 first moves the `spawn` channel function and its run-verb wiring into
  `wb-daemon-spawn.ts`, in its own commit with no behavior change.

Out of scope: peers (phase D), warnings and the memory state (phase E), the `detail` level, disks, network and the
Resources tab (phase F), GPU (phase I), the Containers headers (#1430, which consumes this `meter` level later).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C3.2 — an open with a level other than `meter` is refused; C1.3 — a short or malformed `/proc` text gives `Unknown::Failed`, never 0
- failure modes: C1.4 — a value the system does not give is `Unknown` and reaches the page as `null` with its reason (C3.3), shown as "—" with a tooltip (C4.4)
- idempotency / retry: not in scope — a missed 5 s tick is skipped by the sampler (phase A), not retried
- authorization: existing: the `/ws` guard admits the socket (`routes/guard.rs`); P2 defers the console-token refusal to ADR-0076
- concurrency / ordering: C2.3 — one read every 5 s whatever the number of channels; each channel gets the latest entry on open (C3.1)
- data lifecycle: C2.1, C2.2 — the history lives in memory, 720 + 1,440 points, lost on restart (D7)
- external-dependency failure: C1.4 — a native call that fails gives `Unknown::Failed` for that value
- state transitions: C4.3 — the summary opens and closes; C4.2 — a bar moves between plain, warn and high
- observability: C5.1 — the cost of the always-on read is measured and written in the research file

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **A new leaf crate `ralphy-machine`** — shape: `crates/ralphy-machine`, used only by `ralphy-daemon`, may use
  `ralphy-proc-util`, checked by `core_and_adapters_keep_their_dependency_edges`. Rejected: a module of
  `ralphy-proc-util` (ADR-0107: every adapter would build bindings it never calls).
- **The `machine` channel and its `meter` frame** — shape: kind `machine`, open `{"level": "meter"}`, frame
  `machine.meter {"daemons": [Entry]}` pinned by `ui-tests/fixtures/machine-meter.json`. Rejected: an HTTP route read
  every 5 s (ADR-0107: each page would read on its own, and a peer could not tell when to stop).
- **`sysinfo` banned** — shape: `deny.toml` `[bans] deny` entry `{ crate = "sysinfo", reason = ... }`. Forced by
  ADR-0107 D3.
- **One more ignored test** — shape: `IGNORED_TESTS` 15 → 16 for `tests/probe.rs`. Rejected: an `examples/` binary
  (no assertion).

## Alternatives considered
- The ADE stage in parallel with Stages 1–3, built against the frame shape in this Context. Rejected: the golden
  fixture that Stage 3 writes is the contract the ui-tests read; a hand-written copy could drift from the daemon.
- History inside `ralphy-machine`. Rejected by P7: the crate holds no state over time beyond the previous reading.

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
  `resources-1449-c-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: phase C runs in its phase tree on branch `feat/1452-local-meter` (the program's `## Context` names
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
You are executing Stage {{N}} of Resources C (#1452): the CPU and memory meter of the local machine.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/resources-1449-plan/docs/plans/resources-1449-c.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/resources-1449-plan
Branch: feat/1452-local-meter
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11 (win32), Git Bash for shell commands  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/resources-1449-c-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/resources-1449-c-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/docs/plans/logs/resources-1449-c-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-resources-1449-c-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/resources-1449-c_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-machine/` (new crate) | 1 |
| `Cargo.toml`, `Cargo.lock` | 1 |
| `crates/xtask/tests/crate_dependencies.rs`, `crates/xtask/tests/ratchets/*` | 1 |
| `crates/ralphy-daemon/Cargo.toml`, `crates/ralphy-daemon/src/lib.rs` | 2 |
| `crates/ralphy-daemon/src/machine.rs`, `machine/*` | 2, 3 |
| `crates/ralphy-daemon/src/mux/kinds.rs`, `routes/presence.rs`, `routes/shared.rs`, `routes.rs` | 3 |
| `crates/ralphy-daemon/assets/ui/*` (channels, subscriptions, daemon, fleet, new machine modules) | 4 |
| `docs/DESIGN-SYSTEM.md` | 4 |
| `docs/research/host-resources-0107/windows.md`, `docs/ARCHITECTURE.md`, `changelog.d/1452.md` | 5 |

## End-to-end verification (after final stage)
- Manual: run the daemon from this branch with a scratch store (`RALPHY_DAEMON_DIR` set to a temp dir, port 0) and
  open its page: the local header shows two bars and the tooltip; a click opens the summary; compare with
  `docs/design-system/resources/01-header-meters.png` and `02-summary.png`. A screenshot goes to
  `.ralphy/screenshots/resources-1449-c/`.
- Manual, before the pull request: `gh workflow run release.yml --ref feat/1452-local-meter` (the Linux and macOS
  suites), and the probe on the operator's Mac (macOS 12, Intel) and the Ubuntu 20.04 peer:
  `cargo test -p ralphy-machine --test probe -- --ignored --nocapture`.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The ralphy-machine crate reads CPU and memory on three systems | judgment | extended | opus | 8/8 | 3486ebdff | green | stage-1 report |
| 2 | The daemon machine module and the 24-hour history | standard | extended | sonnet | 4/4 | 4f1d137a7 | green | stage-2 report |
| 3 | The machine channel and its meter level | judgment | extended | opus | 5/5 | 9603f0586, 0f007c18f | green | stage-3 report |
| 4 | The header meter and the load summary in the ADE | standard | extended | opus | 6/6 | ae13cb711, bd0eb8727, 57bf133df | green | stage-4 report |
| 5 | The idle cost measured and the changelog | mechanical | standard | haiku | 2/2 | 2117a44b3 | green | stage-5 report |

Run serially in the session tree (operator ruling of 2026-12-22). Parent rulings: Stage 3 gained the
channel-frame rule of the shared-reply ratchet and one fixture reader; Stage 4 has no `wbMachineMeter` component
(the `machine` store holds the view methods, as `markup_bindings` forbids a component reading outer `x-for` names).
Reviewer (deep): `pass-with-fixes`, `docs/plans/reports/resources-1449-c_reviewer_001.md`; fix `baacbc4b0` (no
swap reads as no swap). Final gates at `baacbc4b0`: Stage 1 verify with `gate --fast` 17/17, Windows suite 5098
passed, doctests ok, `changelog --check` ok, `verify-all` 5/5. Browser check (debug build, scratch store): bars,
tooltip `CPU 25 % · Memory 23.5 of 31.9 GB`, summary with commit opens and closes; screenshots in
`.ralphy/screenshots/resources-1449-c/`; the bars are very small at 1x next to the mockup's squares. Left for a
person: `gh workflow run release.yml --ref feat/1452-local-meter`, and the probe on the Mac and the Ubuntu 20.04
peer (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`).

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The ralphy-machine crate reads CPU and memory on three systems
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** New crate with FFI on three systems, two of them only linted from Windows; the public API shape is
  a one-way door every later phase extends.
<!-- STAGE 1: size -->
**Size:** ~26k tokens (manifests, `deny.toml`, the xtask dependency and ignore ratchets, `pid.rs`, CPU and memory research)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1452 (crate part)
<!-- STAGE 1: scope -->
**Scope:** `ralphy-machine` reads CPU (total and per core) and memory on Windows, Linux and macOS, turns two readings
  into a busy share, and is fenced by the dependency, `sysinfo` and no-spawn ratchets.
**Commit subject:** `feat(machine): the ralphy-machine crate reads CPU and memory (#1452)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-machine/Cargo.toml` - (new) deps: `ralphy-proc-util`, `libc` 0.2 (unix), `windows-sys` with
  `workspace = true` (phase A stage 2; features it needs: `Win32_System_SystemInformation`, `Win32_System_ProcessStatus`, `Win32_System_Threading`,
  `Wdk_System_SystemInformation`); dev: `serde_json`
- `crates/ralphy-machine/src/lib.rs` - (new) the public API in this plan's Context
- `crates/ralphy-machine/src/cpu.rs` - (new) busy share from two CPU-time readings, total and per core, at most 100 %
- `crates/ralphy-machine/src/memory.rs` - (new) `Memory` and its unknown parts
- `crates/ralphy-machine/src/parse/*` - (new) `linux.rs`, `macos.rs`, `windows.rs`: pure parsers, every platform
- `crates/ralphy-machine/src/sys/*` - (new) the native calls, one file per system, each behind `#[cfg]`
- `crates/ralphy-machine/tests/readings.rs` - (new) public-API tests on recorded data
- `crates/ralphy-machine/tests/probe.rs` - (new) the one `#[ignore]` live probe
- `crates/ralphy-machine/tests/fixtures/` - (new) recorded `/proc/stat`, `/proc/meminfo`, macOS and Windows values
- `Cargo.toml` - workspace member and `ralphy-machine` in `[workspace.dependencies]`
- `Cargo.lock` - the new package
- `deny.toml` - `sysinfo` in `[bans] deny` with its reason
- `crates/xtask/tests/crate_dependencies.rs` - two rules: `ralphy-machine` may use only `ralphy-proc-util`; only
  `ralphy-daemon` depends on it; rows in `each_forbidden_edge_is_reported` and the module doc
- `crates/xtask/tests/ratchets/machine_reads.rs` - (new) no `Command::new` and no `cmdline`, `environ`,
  `KERN_PROCARGS2`, `ProcessCommandLineInformation` under `crates/ralphy-machine/src`
- `crates/xtask/tests/ratchets/main.rs` - `mod machine_reads;`
- `crates/xtask/tests/ratchets/skipped_tests.rs` - `IGNORED_TESTS` 15 → 16 with the probe named
- `docs/ARCHITECTURE.md` - the §5 row of `ralphy-machine` names its two checks instead of "None yet"

<!-- STAGE 1: order -->
**Order of operations:**
1. Write `tests/readings.rs` and the fixtures from the checks (recorded `/proc/stat` with 4 cores, `/proc/meminfo` of
   the WSL machine, a macOS `vm_statistics64` and `vm.swapusage`, a Windows `MEMORYSTATUSEX`/`PERFORMANCE_INFORMATION`
   pair); see them fail to build.
2. Write `lib.rs`, `cpu.rs`, `memory.rs`, `parse/*` until C1.1–C1.4 pass.
3. Write `sys/*` (FFI in the `ralphy-proc-util` style: `#[expect(unsafe_code, reason)]` and a `// SAFETY:` line) and
   `tests/probe.rs`; run the probe once on Windows with `--ignored` and paste its output in the report.
4. Add the workspace entries, the `deny.toml` line, the two dependency rules, `machine_reads.rs` and the
   `IGNORED_TESTS` change; run `cargo deny check bans` and the xtask suite.
5. Run the macOS clippy of the crate (Stage gates) and fix what it finds.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(linux_cpu_busy_share_of_two_readings)'`
Claim: two recorded `/proc/stat` readings 5 s apart give total busy 25.0 % and core 2 busy 100.0 %
- C1.2 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(windows_memory_and_commit_from_recorded_values)'`
Claim: the recorded Windows memory pair gives used = total − available and commit used/limit from the page counts
    times the page size
- C1.3 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(meminfo_without_available_is_unknown)'`
Claim: a `/proc/meminfo` with no `MemAvailable` line gives `Unknown::Failed` for memory, not 0
- C1.4 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(macos_memory_and_swap_from_recorded_values)'`
Claim: the recorded macOS values give used memory and swap used of total
- C1.5 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_first_reading_has_no_cpu_rate)'`
Claim: the first reading of a `Reader` has no CPU busy share (`None`, never 0) and the second reading has one
- C1.6 · Proof: `cargo nextest run -p xtask --locked --retries 2 -E 'test(each_forbidden_edge_is_reported)'`
Claim: a graph where another crate depends on `ralphy-machine`, or it depends on a crate other than
    `ralphy-proc-util`, is reported
- C1.7 · Proof: `cargo nextest run -p xtask --locked --retries 2 -E 'test(the_machine_crate_spawns_nothing_and_reads_no_command_line)'`
Claim: a planted `Command::new` and a planted `cmdline` under a `ralphy-machine/src` are each reported, and the real
    crate has none
- C1.8 · Proof: `V.assert_grep_nonzero(r'crate = "sysinfo"', ['deny.toml'])`
Claim: `deny.toml` bans `sysinfo`
Verify script: `docs/plans/resources-1449-c-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** the probe on the operator's Mac and on the Ubuntu 20.04 peer (`cargo test -p
  ralphy-machine --test probe -- --ignored --nocapture`), before the pull request; record both outputs in the phase's
  PR text
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The daemon machine module and the 24-hour history
<!-- STAGE 2: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** New daemon module on phase A's sampler with a permanent hold and a downsampling history; time
  arithmetic under a fake clock is easy to get wrong by one.
<!-- STAGE 2: size -->
**Size:** ~12k tokens (`sampler.rs`, `ralphy-machine/src/lib.rs`, `process_registry/observers.rs`, `lib.rs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1452 (history)
<!-- STAGE 2: scope -->
**Scope:** The daemon's machine module reads CPU and memory every 5 s with no reader and keeps the last hour at 5 s
  and the last 24 hours at one minute with mean and peak.
**Commit subject:** `feat(daemon): the machine module reads CPU and memory every 5 s and keeps 24 hours (#1452)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/machine.rs` - (new) `Machine::start(read)`, the permanent hold, the latest reading,
  `subscribe()` of the latest meter entry
- `crates/ralphy-daemon/src/machine/history.rs` - (new) the two rings: 720 points at 5 s, 1,440 minute points (mean,
  peak)
- `crates/ralphy-daemon/src/machine/wire.rs` - (new) the serde shape of a meter entry (`Entry` in this Context)
- `crates/ralphy-daemon/src/machine/tests.rs` - (new) proofs C2.x with a fake reading source
- `crates/ralphy-daemon/src/lib.rs` - `mod machine;`
- `crates/ralphy-daemon/Cargo.toml` - `ralphy-machine.workspace = true`
- `Cargo.lock` - the new edge

<!-- STAGE 2: order -->
**Order of operations:**
1. Write `machine/tests.rs` from the checks, with a fake `ReadFn` that counts calls and returns set values, and paused
   tokio time; see them fail.
2. Write `history.rs`, then `machine.rs` and `wire.rs`, until they pass.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_hour_holds_720_points_at_5_s)'`
Claim: after 2 hours of 5 s points the hour ring holds exactly 720 points, the last at the newest reading
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_day_holds_1440_minutes_with_mean_and_peak)'`
Claim: a day of points through a fake clock gives 1,440 minute points; a minute with readings 10, 90, 20 has mean 40
    and peak 90
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(cpu_and_memory_are_read_every_5_s_with_no_reader)'`
Claim: with no subscriber, the fake source is read 12 times in 60 s of paused time
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(an_unknown_value_is_null_with_its_reason)'`
Claim: an `Unknown` memory reading gives `memory: null` and `unknown.memory` = its reason word in the meter entry
Verify script: `docs/plans/resources-1449-c-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The machine channel and its meter level
<!-- STAGE 3: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** A new socket channel kind is a wire contract the page and later the peers read; every exhaustive
  match over `ChannelKind` and the `Ctx` construction sites change.
<!-- STAGE 3: size -->
**Size:** ~30k tokens (`mux/kinds.rs` and two kinds, `presence.rs`, `shared.rs`, `routes.rs`, socket tests, `tests/mux/support.rs`)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1452 (channel)
<!-- STAGE 3: scope -->
**Scope:** A page opens a `machine` channel with `{"level": "meter"}` and gets the local daemon's CPU and memory at
  once and then every 5 s.
**Commit subject:** `feat(daemon): the machine socket channel sends the meter of this daemon (#1452)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/mux/kinds.rs` - `ChannelKind::Machine`, `parse` ("machine"), `queue_depth`, `open`, the
  `Ctx` field `machine`, and the row in `every_kind_is_read_from_its_name`
- `crates/ralphy-daemon/src/mux/kinds/machine.rs` - (new) the kind: level check, first entry at once, one frame per
  reading; the P2 `//` comment
- `crates/ralphy-daemon/src/routes/presence.rs` - `PageShared.machine` and its copy into `mux::Ctx`
- `crates/ralphy-daemon/src/routes/shared.rs` - `RouterShared.machine: Arc<crate::machine::Machine>`
- `crates/ralphy-daemon/src/routes.rs` - one line: `machine: crate::machine::Machine::start_native()` (484 lines;
  stays under 500)
- `crates/ralphy-daemon/src/mux/socket/tests.rs` - the `page()` helper builds the new `Ctx` field
- `crates/ralphy-daemon/tests/mux/machine.rs` - (new) `/ws` tests of the kind
- `crates/ralphy-daemon/tests/mux/main.rs` - `mod machine;`
- `crates/ralphy-daemon/ui-tests/fixtures/machine-meter.json` - (new) the golden meter frame, written by
  `golden::check("machine-meter", ...)`
- `crates/xtask/tests/ui_contract/shared_replies.rs` - (parent ruling 2026-12-22) a fourth source of message
  types: channel frames, the verb literal of `send_command_on(.., "<verb>", ..)` in the production text of
  `src/mux/kinds/`, named with `.` as `-` (the pinned fixture name `machine-meter`); its scan test gains a row;
  `UNSHARED_BASELINE` does not move (the one new type is covered)
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` - (parent ruling) one test reads
  `fixture("machine-meter")` and asserts its shape (one entry, `daemon` "local", `state` "live", numbers for
  `cpu` and `memory`), so the fixture has a reader before Stage 4

<!-- STAGE 3: order -->
**Order of operations:**
1. Write `tests/mux/machine.rs` from the checks with the helpers of `tests/mux/support.rs` (`serve`, `connect`,
   `open`, `next_inner`, `next_closed`); see them fail (kind refused).
2. Add the variant and its arms in `mux/kinds.rs` (grep `ChannelKind::` for every match), the kind file, and the
   `Ctx`/`PageShared`/`RouterShared` field; build the fixture with `UPDATE_GOLDEN=1`.
3. Run the daemon's whole suite: the `Ctx` literal sites the grep finds are consequences.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_meter_channel_gets_the_local_entry_at_once)'`
Claim: a `machine` open with `{"level": "meter"}` gets a `machine.meter` frame within 1 s whose `daemons` has one
    entry with `daemon` = "local" and `state` = "live"
- C3.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_machine_open_with_an_unknown_level_is_refused)'`
Claim: a `machine` open with `{"level": "other"}` ends with `channel.closed` reason "refused"
- C3.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_meter_frame_keeps_its_shape)'`
Claim: the meter frame matches the golden fixture `machine-meter.json` (its keys and value types)
- C3.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(every_kind_is_read_from_its_name)'`
Claim: "machine" parses to `ChannelKind::Machine` in the kinds table
- C3.5 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_meter_channel_gets_a_frame_per_reading)'`
Claim: a second frame arrives 5 s after the first with a newer `at`
Verify script: `docs/plans/resources-1449-c-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The header meter and the load summary in the ADE
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** Several ADE modules, a split of a 500-line file first, new design-system entries, and the
  local-header rule change; the frame contract is fixed by Stage 3's fixture.
<!-- STAGE 4: size -->
**Size:** ~50k tokens (channels, subscriptions, `wb-daemon.ts`, fleet, projects store, `main.ts`, header markup, harness, pins)
**Depends on:** Stage 3
<!-- STAGE 4: items -->
**Items:** #1452 (ADE)
<!-- STAGE 4: scope -->
**Scope:** Each machine header the page knows of the local daemon shows two bars with a tooltip, and a click opens and
  closes the load summary with CPU and memory.
**Commit subject:** `feat(ade): the header meter and the load summary of the local machine (#1452)`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-daemon.ts` - split first (500 lines): the `spawn` channel function moves to
  `wb-daemon-spawn.ts`; then `subscribeMachine` is exposed
- `crates/ralphy-daemon/assets/ui/wb-daemon-spawn.ts` - (new, by the split) the `spawn` channel and its run-verb
  wiring
- `crates/ralphy-daemon/assets/ui/wb-channels.ts` - `ChannelKind` gains "machine"
- `crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts` - `channelSubscription` takes an open payload; new
  `subscribeMachine(level, onMeter)`
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` - (new) the meter store, bar level and tooltip helpers
- `crates/ralphy-daemon/assets/ui/wb-machine-meter.ts` - (new) component `wbMachineMeter`
- `crates/ralphy-daemon/assets/ui/wb-machine-meter.part.html` - (new) the two bars, bindings only
- `crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html` - (new) the summary panel, bindings only
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css` - (new) `machine-meter-*`, `machine-summary-*`
- `crates/ralphy-daemon/assets/ui/index.html` - the two part markers in the header and the stylesheet link
- `crates/ralphy-daemon/assets/ui/main.ts` - register the store and the component
- `crates/ralphy-daemon/assets/ui/wb-fleet.ts` - the local group is built whenever `self` is known
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the `machine` store type, if the store is read by name
- `crates/ralphy-daemon/ui-tests/wb-machine-meter.test.mjs` - (new) proofs C4.x
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file
- `crates/ralphy-daemon/ui-tests/harness-components.mjs` - `wbMachineMeter` in `MODULE_COMPONENTS`
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - the source pins of the new modules
- `docs/DESIGN-SYSTEM.md` - entries for the header meter and the load summary, before the code
- `docs/design-system/machine-meter.md` - (new) the meter and summary page, levels and tokens

<!-- STAGE 4: order -->
**Order of operations:**
1. Split `wb-daemon.ts`: move `spawn` and its run-verb wiring into `wb-daemon-spawn.ts`; run the UI suite; commit
   `refactor(ade): split wb-daemon.ts by the spawn channel` with no behavior change.
2. Write the design-system entries (`DESIGN-SYSTEM.md` row + `design-system/machine-meter.md`).
3. Write `wb-machine-meter.test.mjs` from the checks, fed with the golden `machine-meter.json` frame through
   `wb-daemon-fixture.mjs`; see it fail.
4. Write the store, component, parts, CSS and the `wb-fleet.ts` rule until the proofs pass; update the fleet test that
   pinned the old local-header rule.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `node --test --test-reporter=spec --test-name-pattern "a meter frame sets the two bars and the tooltip" crates/ralphy-daemon/ui-tests`
Claim: a meter frame with cpu 37 and memory 6 of 16 GiB sets the CPU bar to 37 % and the memory bar to 38 %, with
    tooltip "CPU 37 % · Memory 6.0 of 16.0 GB"
- C4.2 · Proof: `node --test --test-reporter=spec --test-name-pattern "a high value colors its bar" crates/ralphy-daemon/ui-tests`
Claim: cpu 85 gives `is-warn` and cpu 96 gives `is-high` on the CPU bar
- C4.3 · Proof: `node --test --test-reporter=spec --test-name-pattern "a click on the meter opens and closes the load summary" crates/ralphy-daemon/ui-tests`
Claim: a click on the meter opens the summary under the header and a second click closes it
- C4.4 · Proof: `node --test --test-reporter=spec --test-name-pattern "an unknown value shows a dash with its reason" crates/ralphy-daemon/ui-tests`
Claim: `memory: null` with `unknown.memory` = "not-allowed" shows "—" with a tooltip that says why
- C4.5 · Proof: `node --test --test-reporter=spec --test-name-pattern "one meter channel per page sends its level" crates/ralphy-daemon/ui-tests`
Claim: the page opens one `machine` channel with payload `{level: "meter"}` for two headers
- C4.6 · Proof: `node --test --test-reporter=spec --test-name-pattern "the local header shows with no project and no peer" crates/ralphy-daemon/ui-tests`
Claim: a daemon with no project and no peer shows its local header
Verify script: `docs/plans/resources-1449-c-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** the browser check of `## End-to-end verification` with the mockup
<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - The idle cost measured and the changelog
<!-- STAGE 5: tier-effort -->
**Tier:** mechanical
**Effort:** standard
<!-- STAGE 5: tier-rationale -->
**Tier rationale:** A measurement with a set method and three doc edits; no design choice.
<!-- STAGE 5: size -->
**Size:** ~6k tokens (`tests/probe.rs`, the CPU part of `windows.md`, `changelog.d/README.md`, two rows of `ARCHITECTURE.md`)
**Depends on:** Stage 4
<!-- STAGE 5: items -->
**Items:** #1452 (budget, changelog)
<!-- STAGE 5: scope -->
**Scope:** The cost of the always-on CPU and memory read is measured on Windows and written down, and the phase has
  its changelog fragment.
**Commit subject:** `docs(machine): the measured cost of the always-on read (#1452)`

<!-- STAGE 5: files -->
**Files:**
- `crates/ralphy-machine/tests/probe.rs` - the probe also times 1,000 `Reader::read(cpu+memory)` calls and prints the
  mean and the share of one core at one read per 5 s
- `docs/research/host-resources-0107/windows.md` - a line `Measured idle cost (2026-MM-DD, build 26300): <share> % of
  one core` under the CPU section, with the method
- `docs/ARCHITECTURE.md` - the two rows of the machine load drop "(planned)" for CPU and memory
- `changelog.d/1452.md` - (new) `kind: feature`: the CPU and memory meter in each machine header

<!-- STAGE 5: order -->
**Order of operations:**
1. Extend the probe; run it on Windows: `cargo test -p ralphy-machine --release --test probe -- --ignored
   --nocapture`; share = mean read time ÷ 5 s.
2. Write the measured line, with the method in one sentence, into `windows.md`; write the fragment; check it with
   `cargo run -q -p xtask -- changelog --check`.

<!-- STAGE 5: checks -->
**Checks:**
- C5.1 · Proof: `V.assert_grep_nonzero(r'Measured idle cost .*: 0\.00\d+ % of one core', ['docs/research/host-resources-0107/windows.md'])`
Claim: `windows.md` records the measured idle cost under 0.01 % of one core
- C5.2 · Proof: `V.assert_grep_nonzero(r'kind: feature', ['changelog.d/1452.md'])`
Claim: the changelog fragment of #1452 is a `feature`
Verify script: `docs/plans/resources-1449-c-verify-stage-5.py`

<!-- STAGE 5: manual -->
**Manual verification (if any):** none
<!-- END STAGE 5 -->
---
