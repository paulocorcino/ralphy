# Resources A (#1450): the sampler type with an interval per metric - Staged Execution Plan

<!-- scaffolded 2026-12-22 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/resources-1449-a.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/resources-1449-a-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/resources-1449-a.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/resources-1449-a.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/resources-1449-a-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/resources-1449-a/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/resources-1449-a.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/resources-1449-a.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close resources-1449-a with end-to-end summary`, so the tree ends clean.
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
`chore(plans): land resources-1449-a staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase A of the program `docs/plans/resources-1449.md` (epic #1449, ADR-0107 D8). A refactor with no change of
behavior for the console survey, done first so the machine module of phase C can own a sampler of its own.

Today `process_registry/observers.rs` (139 lines) runs ONE tokio task at the smallest interval any observer asked
for, with the union of all metrics (`replan`). D8 wants a type in its own daemon module: a reader holds a metric at
an interval, and each metric runs at the smallest interval held for **it**. A hold can be permanent (phase C holds
CPU and memory at 5 s with no reader; phase E holds free disk space at 60 s).

Design (settled here, so the stage builds it):
- `crates/ralphy-daemon/src/sampler.rs`: `Sampler<M>` where `M: Copy + Ord + Send + Sync + 'static` is the metric
  key (a small `enum` per owner). `Sampler::new(sample: Arc<dyn Fn(&BTreeSet<M>) + Send + Sync>) -> Arc<Self>`;
  `hold(&Arc<Self>, metric: M, every: Duration) -> Hold<M>` (released on drop); `hold_forever(metric, every)`
  (a permanent hold, never released). One tokio task per instance runs while any hold lives; it sleeps until the
  earliest metric is due, then calls `sample` once with the set of every metric due at that instant, on
  `spawn_blocking`, and plans each metric's next instant from its own smallest held interval. With no hold, no task
  runs and nothing is read. Without a tokio runtime, it logs once and reads nothing (today's rule).
- The registry keeps its crate-private API: `Metrics`, `Observer`, `ObserverGuard`, `Registry::observe`, the
  `observers` field and the `#[cfg(test)] running()` accessor that `observers/survey.rs` reads, so
  `observers/survey.rs` and its test do not change. `observers.rs` becomes the registry's adapter: an `Observer
  {every, metrics}` becomes one hold per metric it names (`enum RegistryMetric { Totals, PerProcess }`), and the
  sample callback turns the due set back into a `Metrics` value for `sample_all`.
- `running()` keeps its signature for the survey test: `Some(Observer)` whose `every` is the smallest held
  interval and whose `metrics` is the set held, `None` with no hold.

The one test that changes meaning is `the_sampler_runs_at_the_smallest_interval` (`process_registry/tests.rs`): it
asserts the old rule (every metric at 2 s). It is replaced by the per-metric rule, as issue #1450 asks; this is the
behavior change D8 decides, not a weakened check. `the_first_observer_starts_sampling_and_the_last_stops_it` stays
unchanged.

Stage 2 (asked by the operator on 2026-12-22): `windows-sys` is declared once. Today six `[dependencies]`
entries in five crates (`ralphy-cli` twice, `ralphy-core`, `ralphy-daemon`, `ralphy-proc-util`, `ralphy-tray`) each
pin `version = "0.101"`; phase C adds a seventh in `ralphy-machine`. The root `Cargo.toml` gains
`[workspace.dependencies] windows-sys = "0.101"`, each crate keeps its own `features` list with `workspace = true`,
and a ratchet keeps it so. `Cargo.lock` does not change. The other `windows-sys` versions of the lock (0.52 from
`ring`, 0.59 from `alacritty_terminal`, 0.60 from `file-id`, 0.61 from 26 third-party crates such as `tokio` and
`mio`) come from third parties and stay, as the `deny.toml` skips already record: going down to 0.61 would not remove
0.101, which `async-signal` and `dirs-sys` also bring. The `windows` crate of `ralphy-daemon` (COM) is not touched.

Out of scope: the resync rhythm (`events.rs`, 60 s), the job-event wait (1 s) and the ADR-0105 containers load
sampler, which stay their own (ADR-0107 D8). No machine metric is added here; phase C adds the first.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: not in scope — no input from outside; the holds come from daemon code
- failure modes: C1.5 — no tokio runtime reads nothing (existing rule, kept); a sample that panics is logged by the `spawn_blocking` join, as today
- idempotency / retry: not in scope — a missed tick is skipped (`MissedTickBehavior::Skip` today), not retried
- authorization: not in scope — no route or channel changes
- concurrency / ordering: C1.2 — metrics due at one instant are read in one call; holds added and dropped from many tasks go through one mutex, as today
- data lifecycle: not in scope — nothing is stored
- external-dependency failure: not in scope — the sample function owns its reads
- state transitions: C1.1, C1.3, C1.4 — no hold → running → last hold dropped → stopped; a permanent hold never stops
- observability: existing: `tracing::warn!` when a sample fails or no runtime exists (`observers.rs`)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **A sampler type in its own module** — shape: `sampler::Sampler<M>`, `hold(metric, every)`, `hold_forever`, one
  task per instance. Rejected: one task per metric — the machine module would run several timers (D8 wants one).
- **`windows-sys` from the workspace** — shape: root `[workspace.dependencies] windows-sys = "0.101"`; each crate
  `windows-sys = { workspace = true, features = [...] }`. Rejected: one pin per crate — seven places to move in step.
- **Due metrics read in one call** — shape: `Fn(&BTreeSet<M>)`. Rejected: one call per metric — it splits today's
  one registry read of totals and per-process facts into two walks.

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
  `resources-1449-a-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: phase A runs in its phase tree on branch `feat/1450-sampler-type` (the program's `## Context` names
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
You are executing Stage {{N}} of Resources A (#1450): the sampler type with an interval per metric.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/resources-1449-plan/docs/plans/resources-1449-a.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/resources-1449-plan
Branch: feat/1450-sampler-type
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11 (win32), Git Bash for shell commands  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/resources-1449-a-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/resources-1449-a-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/docs/plans/logs/resources-1449-a-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-resources-1449-a-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/resources-1449-a_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/sampler.rs` (new) | 1 |
| `crates/ralphy-daemon/src/process_registry/observers.rs` | 1 |
| `crates/ralphy-daemon/src/process_registry/tests.rs` | 1 |
| `Cargo.toml`, `crates/{ralphy-cli,ralphy-core,ralphy-daemon,ralphy-proc-util,ralphy-tray}/Cargo.toml` | 2 |
| `crates/xtask/tests/crate_dependencies.rs` | 2 (and phase C stage 1, after) |

## End-to-end verification (after final stage)
- `git diff main --stat -- crates/ralphy-daemon/src/process_registry/observers/survey.rs` is empty: the survey did
  not change (the Stage 1 scope check already refuses the file; this is the reader's one-line confirmation).

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The sampler leaves the registry and holds one interval per metric | judgment | extended | opus | 8/8 | 5552eecb7 | green | `resources-1449-a-stage-1-report.md` |
| 2 | windows-sys is declared once in the workspace | mechanical | minimal | haiku | 3/3 | 6b1f976ac | green | `resources-1449-a-stage-2-report.md` |

Run on the operator's ruling of 2026-12-22: serial, in the session tree, concurrency 1. Baseline: one plan typo
fixed in dc7f47b29. Final gates at 6b1f976ac: `gate --fast` green (stage 2 stamp), Windows suite 5080 passed,
doctests ok, `changelog --check` ok, `survey.rs` unchanged since `main`. Reviewer (deep): `pass-with-notes`,
`docs/plans/reports/resources-1449-a_reviewer_001.md`. Note for the operator: the first read of a held metric
comes one interval after the hold, so with the survey on, its first minute after `survey on` or a restart has no
sample (finding F1).

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The sampler leaves the registry and holds one interval per metric
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A timing refactor with a non-obvious scheduling invariant (one task, per-metric next instants,
  permanent holds) under paused tokio time; the survey must not move.
<!-- STAGE 1: size -->
**Size:** ~16k tokens (`process_registry.rs`, `observers.rs`, `tests.rs`, `survey.rs`: 38 KB / 2.5)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1450
<!-- STAGE 1: scope -->
**Scope:** The observer sampler becomes `sampler::Sampler<M>` with one interval per metric and permanent holds; the
  process registry owns one instance and the console survey keeps its rhythm.
**Commit subject:** `refactor(daemon): the sampler holds one interval per metric (#1450)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/sampler.rs` - (new) `Sampler<M>`, `Hold<M>`, `hold`, `hold_forever`, one task per instance
- `crates/ralphy-daemon/src/sampler/tests.rs` - (new) proofs C1.1–C1.5 against `Sampler` with a counting sample
  function
- `crates/ralphy-daemon/src/lib.rs` - `mod sampler;`
- `crates/ralphy-daemon/src/process_registry.rs` - `observe` builds the registry's `Sampler<RegistryMetric>`
- `crates/ralphy-daemon/src/process_registry/observers.rs` - becomes the adapter: `Observer` → holds; due set →
  `Metrics`; `running()` keeps its signature
- `crates/ralphy-daemon/src/process_registry/tests.rs` - `the_sampler_runs_at_the_smallest_interval` is replaced by
  `each_registry_metric_runs_at_its_own_interval`
- `changelog.d/1450.md` - (new) `kind: internal`

<!-- STAGE 1: order -->
**Order of operations:**
1. Write `sampler/tests.rs` from the checks (paused tokio time, a sample function that records each due set with
   `tokio::time::Instant`); see each fail to build (no module).
2. Write `sampler.rs` until C1.1–C1.5 pass.
3. Rewrite `observers.rs` over `Sampler<RegistryMetric>`; keep `Metrics`, `Observer`, `ObserverGuard`,
   `Observers::acquire` and `#[cfg(test)] running()` with their signatures.
4. Replace `the_sampler_runs_at_the_smallest_interval` with `each_registry_metric_runs_at_its_own_interval` (C1.6);
   run the whole registry and survey tests.
5. Add the changelog fragment.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(no_hold_reads_nothing)'`
Claim: with no hold, nothing is read for 60 s of paused time
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(each_metric_runs_at_its_own_interval)'`
Claim: metric A held at 2 s and metric B at 10 s: in 20 s A is read 10 times and B 2 times, and the reads at 10 s and
    20 s carry both in one call
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_metric_runs_at_its_smallest_held_interval)'`
Claim: two holds of one metric at 2 s and 10 s run it at 2 s; after the 2 s hold drops, at 10 s
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_permanent_hold_runs_with_no_reader)'`
Claim: a permanent hold at 5 s keeps its metric read 12 times in 60 s with no other hold
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_last_dropped_hold_stops_the_reads)'`
Claim: after the last hold drops, no read happens in the next 60 s
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(each_registry_metric_runs_at_its_own_interval)'`
Claim: the registry samples totals at 60 s and per-process facts at 2 s when two observers hold them
- C1.7 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_survey_holds_an_observer_while_on)'`
Claim: the survey still holds a totals observer while on and none while off (test unchanged)
- C1.8 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_first_observer_starts_sampling_and_the_last_stops_it)'`
Claim: the first observer starts sampling and the last stops it (test unchanged)
Verify script: `docs/plans/resources-1449-a-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - windows-sys is declared once in the workspace
<!-- STAGE 2: tier-effort -->
**Tier:** mechanical
**Effort:** minimal
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Six literal edits of a version key into `workspace = true` plus one text ratchet; no code changes.
<!-- STAGE 2: size -->
**Size:** ~15k tokens (root and five crate `Cargo.toml`, `crate_dependencies.rs`: 37 KB / 2.5)
**Depends on:** none
<!-- STAGE 2: items -->
**Items:** #1450 (operator's request of 2026-12-22)
<!-- STAGE 2: scope -->
**Scope:** `windows-sys` 0.101 is pinned once in the root `[workspace.dependencies]`; every crate inherits it, and a
  ratchet refuses a crate that pins it again.
**Commit subject:** `build: windows-sys is declared once in the workspace`

<!-- STAGE 2: files -->
**Files:**
- `Cargo.toml` - `[workspace.dependencies]` with `windows-sys = "0.101"` (no features)
- `crates/ralphy-cli/Cargo.toml` - two entries (dependencies and dev-dependencies) take `workspace = true`
- `crates/ralphy-core/Cargo.toml` - `workspace = true`, features kept
- `crates/ralphy-daemon/Cargo.toml` - `workspace = true`, features kept; the `windows` entry is not touched
- `crates/ralphy-proc-util/Cargo.toml` - `workspace = true`, features kept
- `crates/ralphy-tray/Cargo.toml` - `workspace = true`, features kept
- `crates/xtask/tests/crate_dependencies.rs` - new test `windows_sys_comes_from_the_workspace`: every `windows-sys`
  line of `crates/*/Cargo.toml` carries `workspace = true`; the module doc gains one line

<!-- STAGE 2: order -->
**Order of operations:**
1. Write `windows_sys_comes_from_the_workspace` (text scan of `crates/*/Cargo.toml`, it names the file and line of
   each pin); see it fail on today's six pins.
2. Add the root entry and turn the six crate entries into `workspace = true` with their `features` lists.
3. Run `cargo metadata --locked --format-version 1` (it fails if the lock would change) and the xtask suite.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p xtask --locked -E 'test(windows_sys_comes_from_the_workspace)'`
Claim: a crate `Cargo.toml` with `windows-sys = { version = ... }` fails the ratchet, and none is left
- C2.2 · Proof: `V.assert_grep_nonzero(r'^windows-sys = "0\.101"', ['Cargo.toml'])`
Claim: the root `Cargo.toml` pins `windows-sys = "0.101"` under `[workspace.dependencies]`
- C2.3 · Proof: `git diff --exit-code 0088e1609 HEAD -- Cargo.lock`
Claim: `Cargo.lock` is the same as at the landing commit 0088e1609
Verify script: `docs/plans/resources-1449-a-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---
