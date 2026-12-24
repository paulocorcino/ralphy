# Resources I (#1458): GPU on Windows, Linux and macOS - Staged Execution Plan

<!-- scaffolded 2026-12-22 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/resources-1449-i.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/resources-1449-i-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/resources-1449-i.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/resources-1449-i.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/resources-1449-i-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/resources-1449-i/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/resources-1449-i.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/resources-1449-i.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close resources-1449-i with end-to-end summary`, so the tree ends clean.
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
`chore(plans): land resources-1449-i staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase I of the program `docs/plans/resources-1449.md` (epic #1449, issue #1458, ADR-0107 D5, D14, D15). Each GPU
shows in the Performance items, the large chart (60 s and 5 min only: the 1 h and 24 h ranges are for CPU and
memory, D7) and the load summary: how busy it is and its memory. On Windows the Top consumers table gains a GPU
column per process. No GPU temperature; an Intel GPU on Linux is not shown (it needs `CAP_PERFMON`).

It builds on phases C (the crate `ralphy-machine`, the daemon's machine module), F (the time-limited read off the
sampler's thread, the `detail` level, the Performance item list and the large chart through `wb-chart.ts`, the
load summary's GPU slot) and G (the Top consumers rows and table). Those phases were planned in parallel with this
one. **Before launching Stage 1, the parent re-reads the final layout of C, F and G** (`git ls-files
crates/ralphy-machine crates/ralphy-daemon/src/machine* crates/ralphy-daemon/assets/ui | grep -i -e machine -e
resources`) and corrects the paths of this plan's `Files:` lists to it. A file name that drifted is a consequence,
not a design choice; a missing piece (no time-limited read, no Performance item list) is a STOP.

Sources (ADR-0107 D5; measured in `docs/research/host-resources-0107/`):
- Windows: PDH `\GPU Engine(*)\Utilization Percentage` (780 instances, about 0.6 ms) and `\GPU Adapter
  Memory(*)\Dedicated Usage` (0.04 ms), added with `PdhAddEnglishCounterW` so a translated Windows reads the same
  names. One instance name holds the PID, the adapter LUID and the engine type. The GPU busy % of an adapter is the
  busiest engine type, each type summed over its processes, as Task Manager shows it; a process's GPU % is its
  busiest engine. The first query costs about 0.5 s, so the PDH query is opened on a blocking thread under the
  time limit of phase F and then kept open. The memory total of an adapter comes from `D3DKMTEnumAdapters2` and
  `D3DKMTQueryAdapterInfo` with `KMTQAITYPE_GETSEGMENTSIZE` (`D3DKMT_SEGMENTSIZEINFO.DedicatedVideoMemorySize`),
  through the workspace's `windows-sys` 0.101 (feature `Wdk_Graphics_Direct3D`; checked present in 0.101.0 on
  2026-12-22), so `ralphy-machine` has one Windows binding crate; if it cannot be read, the total is "—" with a
  reason.
- Linux, NVIDIA: `nvml-wrapper` 0.13 (MIT or Apache-2.0). NVML is loaded at run time from a fixed list of absolute
  system paths only (`/usr/lib/x86_64-linux-gnu/libnvidia-ml.so.1`, `/usr/lib64/libnvidia-ml.so.1`,
  `/usr/lib/libnvidia-ml.so.1`, `/usr/lib/wsl/lib/libnvidia-ml.so.1`), never by a bare name the loader would
  search for in `LD_LIBRARY_PATH` (D5). `nvmlInit` (about 46 ms) runs off the sampler's thread under the time
  limit. No driver, or an init error, means no NVIDIA item, never an error. Inside WSL NVML gives the totals; the
  per-process lists are empty (measured), so no process column outside Windows.
- Linux, AMD: `/sys/class/drm/card*/device/` with `vendor` `0x1002`: `gpu_busy_percent`, `mem_info_vram_used`,
  `mem_info_vram_total`. Vendor `0x8086` (Intel) is skipped.
- macOS: IOKit `IOAccelerator` services, each one's `PerformanceStatistics` dictionary: `Device Utilization %`
  (fallback `GPU Activity(%)`), `inUseSysMemoryBytes` or `In use system memory` for the memory in use. A key that is
  missing gives "—". The dictionary of the operator's Intel Mac is recorded in `C:/Dev/ralphy/.ralphy/spikes/host-resources-probe-macos/mac-probe.out`
  (IntelAccelerator); its
  values are copied unchanged into the fixture. Values are read as `u64` (the recorded dictionary holds values
  above `i64::MAX`).

Program decision P6 names `nvml-wrapper` and `objc2-io-kit`, and `deny.toml` denies a second version of any crate
(`multiple-versions = "deny"`, a skip list that may only shrink). So Stage 1 is a spike: it adds the dependencies
and runs `cargo deny`. `nvml-wrapper` 0.13 brings `thiserror` 1 (already skipped for `portable-pty`), `bitflags` 2,
`libloading` 0.8 and `wrapcenum-derive` 0.4. **A red Stage 1 halts the phase before any reader:** a duplicate that
only a new `skip` entry would allow is a change to `deny.toml` the task does not own, so it goes to a person, with
the duplicate, its chain (`cargo tree -d`) and a recommendation (a vendored minimal NVML binding through
`libloading` alone, or sysfs only).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C2.2, C3.3 — a PDH instance name or a sysfs value that does not parse is skipped, never a panic
- failure modes: C1.4, C3.4, C5.3 — no supported GPU gives no item and "—" in the summary; a load or init error is no item
- idempotency / retry: not in scope — each read is fresh; a failed NVML init is tried again at the next read held by a viewer
- authorization: existing: the `machine` channel's open rule (program decision P2); NVML loads from absolute system paths only (C3.1)
- concurrency / ordering: C5.2 — the first PDH query and `nvmlInit` run off the sampler's thread under the time limit of phase F
- data lifecycle: not in scope — GPU values are not kept in the history (D7: CPU and memory only)
- external-dependency failure: C1.1, C1.2 (the crates), C3.4 (no NVIDIA driver), C5.3 (no GPU)
- state transitions: C5.1 — GPU is read only while the summary (5 s) or Performance (1 s) holds it
- observability: existing: the machine module's `tracing` warning for a failed read (phase C)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **`nvml-wrapper` 0.13, Linux only** — shape: `[target.'cfg(target_os = "linux")'.dependencies]`, NVML loaded with
  `Nvml::builder().lib_path(<absolute system path>)`. Rejected: Linux and Windows (ADR-0107 Consequences) — the D5
  table reads every Windows GPU, NVIDIA included, through PDH, so the crate would be dead code there.
- **`objc2-io-kit` 0.3 with `objc2-core-foundation` 0.3, macOS only** — shape: the `objc2` 0.6 family of
  `ralphy-tray`, one version in `Cargo.lock`. Rejected: `io-kit-sys` + `core-foundation-sys` — a second binding
  family beside the one the workspace already has.
- **GPU memory total through D3DKMT in `windows-sys`** — shape: `D3DKMTEnumAdapters2` +
  `D3DKMTQueryAdapterInfo(KMTQAITYPE_GETSEGMENTSIZE)`, feature `Wdk_Graphics_Direct3D`, matched to the PDH instance by
  the adapter LUID. Rejected: the `windows` crate with DXGI (`IDXGIAdapter1::GetDesc1`) — a second Windows binding
  crate in `ralphy-machine` for one number (operator's request of 2026-12-22: one `windows-sys`); and
  `D3DKMTQueryStatistics` — marked "reserved for system use" by Microsoft.
- **A cargo-machete ignore list while the readers land** — shape: `[package.metadata.cargo-machete] ignored`
  for the crates Stage 1 adds; Stage 5 deletes the block. Rejected: one stage that adds each crate with its
  reader — three stages would edit `Cargo.toml` and `Cargo.lock`, and the deny risk would surface late.

## Alternatives considered
- The daemon wiring and the ADE in one stage: rejected — about 80k tokens of reading (the machine module, the
  `detail` level, the Performance tab and the Top consumers table).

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
  `resources-1449-i-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: phase I runs in its phase tree on branch `feat/1458-gpu` (the program's `## Context` names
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
You are executing Stage {{N}} of Resources I (#1458): GPU on Windows, Linux and macOS.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/resources-1449-plan/docs/plans/resources-1449-i.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/resources-1449-plan
Branch: feat/1458-gpu
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11 (win32), Git Bash for shell commands  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/resources-1449-i-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/resources-1449-i-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/docs/plans/logs/resources-1449-i-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-resources-1449-i-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/resources-1449-i_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-machine/Cargo.toml`, `Cargo.lock` | 1, 5 |
| `crates/ralphy-machine/src/gpu.rs` (new) | 1 |
| `crates/ralphy-machine/src/gpu/windows.rs` | 1, 2 |
| `crates/ralphy-machine/src/gpu/linux.rs` | 1, 3 |
| `crates/ralphy-machine/src/gpu/macos.rs` | 1, 4 |
| `crates/ralphy-daemon/src/machine/gpu.rs` (new) | 5 |
| `crates/ralphy-daemon/assets/ui/wb-resources-gpu.ts` (new) | 6 |

## End-to-end verification (after final stage)
- Manual, by a person before the pull request: on Windows with the NVIDIA card, the GPU busy % in the large chart
  follows Task Manager's GPU graph within 5 points over one minute of a GPU load; in WSL with NVIDIA, the WSL
  peer's summary shows the GPU; on the operator's Mac, the IntelAccelerator shows in Performance; a manual run of
  the release workflow (`gh workflow run release.yml --ref feat/1458-gpu`) is green on Linux and macOS.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Spike: the GPU crates pass cargo deny, and the GPU seam | judgment | standard | opus | 4/4 | d491f05bc | integrated | stage-1 report |
| 2 | GPU on Windows through PDH | judgment | extended | opus | 4/4 | 311e341a0 | integrated | stage-2 report |
| 3 | GPU on Linux: NVIDIA and AMD | standard | extended | opus | 5/5 | 04f431cb9 | integrated | stage-3 report |
| 4 | GPU on macOS through IOAccelerator | standard | extended | opus | 3/3 | 98fe32950 | integrated | stage-4 report |
| 5 | The GPU in the machine channel | standard | standard | sonnet | 5/5 | 344565be7 | integrated | stage-5 report |
| 6 | GPU items, summary and column in the ADE | standard | standard | sonnet | 4/4 | 9050b0bbd | integrated | stage-6 report |
| review | Deep reviewer fail -> pass-with-fixes; F5, F7, R3 open | - | - | opus | - | 721404820..fb494df31 | closed | i_reviewer_001.md |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Spike: the GPU crates pass cargo deny, and the GPU seam
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** standard
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Go or no-go for the phase: a duplicate crate version would need a `deny.toml` change that goes to
  a person; the seam itself is small.
<!-- STAGE 1: size -->
**Size:** ~14k tokens (deny.toml 2k, two Cargo.toml 1k, research GPU sections 6k, `ralphy-machine` lib 4k)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1458
<!-- STAGE 1: scope -->
**Scope:** The GPU crates are dependencies of `ralphy-machine` and `cargo deny` passes; `gpu::read()` exists and gives
  no GPU on every system until Stages 2–4 fill it.
**Commit subject:** `build(machine): the GPU crates pass cargo deny (#1458)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-machine/Cargo.toml` - `nvml-wrapper` 0.13 (Linux), `objc2-io-kit` 0.3 and `objc2-core-foundation` 0.3
  (macOS), `windows-sys` features `Win32_System_Performance` and `Wdk_Graphics_Direct3D` (Windows), and the
  cargo-machete ignore list (hotspot accepted: one more stage reading Cargo.toml / Stage 5 deletes the list)
- `Cargo.lock` - the new crates
- `crates/ralphy-machine/src/gpu.rs` - (new) `Gpu {name, busy, memory_used, memory_total}` with an unknown reason per
  value; `read()` dispatches by platform
- `crates/ralphy-machine/src/gpu/windows.rs` - (new) a stub: no GPU, reason "not read on this system yet"
- `crates/ralphy-machine/src/gpu/linux.rs` - (new) the same stub
- `crates/ralphy-machine/src/gpu/macos.rs` - (new) the same stub
- `crates/ralphy-machine/src/gpu/tests.rs` - (new) C1.4
- `crates/ralphy-machine/src/lib.rs` - `pub mod gpu;`

<!-- STAGE 1: order -->
**Order of operations:**
1. Add the dependencies; run `cargo deny --all-features check bans licenses` and `cargo tree -d`. A red result: stop,
   write the duplicate and its chain in the report, and return red (the parent halts the phase on human stakes).
2. Write C1.4, then the seam and the stubs.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo deny --all-features check bans && echo PASS gpu_crates_pass_bans`
Claim: `cargo deny check bans` passes with the GPU crates in the tree
- C1.2 · Proof: `cargo deny --all-features check licenses && echo PASS gpu_crates_pass_licenses`
Claim: `cargo deny check licenses` passes with the GPU crates in the tree
- C1.3 · Proof: `cargo tree --locked -i objc2 --target x86_64-apple-darwin && echo PASS one_objc2_version`
Claim: `Cargo.lock` holds one `objc2` version (`cargo tree -i objc2` is not ambiguous)
- C1.4 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(/^gpu::/)'`
Claim: (parent ruling 2026-12-23: the stub test `the_gpu_seam_gives_no_gpu_yet` was deleted in Stage 4, when every
    system read a real GPU) every reader behind the seam passes its tests, the Windows adapters included
Verify script: `docs/plans/resources-1449-i-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - GPU on Windows through PDH
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** PDH and D3DKMT FFI with a stateful query, and the Task Manager rule (busiest engine type, summed
  over processes) that must match what the operator sees.
<!-- STAGE 2: size -->
**Size:** ~22k tokens (research Windows GPU 6k, `gpu.rs` and stubs 3k, phase F time-limited read 6k, ADR-0107 D5/D15 4k)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1458
<!-- STAGE 2: scope -->
**Scope:** `ralphy-machine` reads each Windows GPU's busy % and memory, and each process's GPU %, from PDH by English
  counter names, with the memory total from D3DKMT.
**Commit subject:** `feat(machine): read the GPU on Windows (#1458)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-machine/src/gpu/windows.rs` - the PDH query (opened once, kept), D3DKMT totals, and the pure parser of
  (instance name, value) pairs compiled everywhere
- `crates/ralphy-machine/src/gpu/windows_tests.rs` - (new) C2.1–C2.4
- `crates/ralphy-machine/tests/fixtures/gpu/windows/` - PDH instance values recorded on this machine by a
  throwaway test that is never committed
- `crates/ralphy-machine/tests/probe.rs` - (parent ruling 2026-12-23, program P11) the one ignored test of the crate calls a plain helper
  `probe_gpu_on_this_machine`; no new `#[ignore]` test, `IGNORED_TESTS` stays 16

<!-- STAGE 2: order -->
**Order of operations:**
1. Record the fixture with a throwaway test, never committed, while a GPU load runs (parent ruling
   2026-12-23: program P11 and privacy). Replace every `pid_<n>` with a made-up PID and every LUID with a
   made-up one, consistently, keeping the values; keep no process or adapter name; the report says so.
2. Write C2.1–C2.4 from the checks; see them fail against the stub.
3. Write the reader until they pass.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(an_adapter_is_as_busy_as_its_busiest_engine_type)'`
Claim: for one adapter with engines 3D 40 % (pid 10) + 3D 15 % (pid 20) and Copy 30 %, the adapter is 55 % busy
- C2.2 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_malformed_pdh_instance_is_skipped)'`
Claim: an instance name with no `pid_` or `luid_` part is skipped and the others are read
- C2.3 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_process_gpu_is_its_busiest_engine)'`
Claim: pid 10 with 3D 40 % and Copy 5 % has a GPU % of 40
- C2.4 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(recorded_pdh_values_give_each_adapter)'`
Claim: the recorded fixture gives one adapter per LUID with its dedicated memory in use
Verify script: `docs/plans/resources-1449-i-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** The one ignored probe of the crate
  (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`, helper `probe_gpu_on_this_machine`)
  prints the NVIDIA
  adapter, and its first call returns within the time limit of phase F.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - GPU on Linux: NVIDIA and AMD
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** A run-time library load with a security rule (absolute system paths only) and a sysfs reader; both
  follow patterns the research measured.
<!-- STAGE 3: size -->
**Size:** ~18k tokens (research Linux GPU 5k, `nvml-wrapper` builder docs 4k, `gpu.rs` 3k, ADR-0107 D5 4k)
**Depends on:** Stage 1
<!-- STAGE 3: items -->
**Items:** #1458
<!-- STAGE 3: scope -->
**Scope:** `ralphy-machine` reads NVIDIA GPUs through NVML loaded from an absolute system path, and AMD GPUs from
  sysfs, on Linux and in WSL.
**Commit subject:** `feat(machine): read NVIDIA and AMD GPUs on Linux (#1458)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-machine/src/gpu/linux.rs` - NVML through `nvml-wrapper` (cfg linux), the AMD sysfs reader over a root
  path, the candidate paths; the sample → `Gpu` mapping is pure
- `crates/ralphy-machine/src/gpu/linux_tests.rs` - (new) C3.1–C3.5
- `crates/ralphy-machine/tests/fixtures/gpu/linux/` - an AMD card and an Intel card as sysfs trees

<!-- STAGE 3: order -->
**Order of operations:**
1. Write C3.1–C3.5 from the checks; see them fail against the stub.
2. Write the reader until they pass; run the one ignored probe in WSL (`cargo test -p ralphy-machine --test
   probe -- --ignored --nocapture`, with a scratch target dir inside WSL), never restarting the WSL peer.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(nvml_loads_from_absolute_system_paths_only)'`
Claim: every NVML candidate path is absolute and the list holds `/usr/lib/wsl/lib/libnvidia-ml.so.1`
- C3.2 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(an_nvml_sample_gives_busy_and_memory)'`
Claim: an NVML sample of 22 % and 2441 of 12288 MiB gives busy 22 and those bytes
- C3.3 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(amd_sysfs_gives_busy_and_vram)'`
Claim: the AMD fixture (vendor 0x1002, busy 37) gives one GPU at 37 % with its VRAM used and total
- C3.4 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(an_intel_card_alone_gives_no_gpu)'`
Claim: a tree with only an Intel card (vendor 0x8086) and no NVML path gives no GPU
- C3.5 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(an_unreadable_busy_value_is_unknown)'`
Claim: a `gpu_busy_percent` of `abc` gives busy unknown, not 0
Verify script: `docs/plans/resources-1449-i-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** In WSL with the NVIDIA driver, the one ignored probe
  (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`, helper `probe_gpu_on_this_machine`)
  prints the card's name and memory.
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - GPU on macOS through IOAccelerator
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** IOKit and CoreFoundation glue through `objc2-io-kit`; the mapping of undocumented keys is a pure
  function over the recorded dictionary.
<!-- STAGE 4: size -->
**Size:** ~16k tokens (research macOS GPU 4k, the recorded probe 4k, `gpu.rs` 3k, ADR-0107 D5 4k)
**Depends on:** Stage 1
<!-- STAGE 4: items -->
**Items:** #1458
<!-- STAGE 4: scope -->
**Scope:** `ralphy-machine` reads each macOS GPU's busy % and memory in use from the `PerformanceStatistics` of its
  `IOAccelerator` service.
**Commit subject:** `feat(machine): read the GPU on macOS (#1458)`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-machine/src/gpu/macos.rs` - the IOKit walk (cfg macos) and the pure key mapping compiled everywhere
- `crates/ralphy-machine/src/gpu/macos_tests.rs` - (new) C4.1–C4.3
- `crates/ralphy-machine/tests/fixtures/gpu/macos/` - the IntelAccelerator dictionary of
  `C:/Dev/ralphy/.ralphy/spikes/host-resources-probe-macos/mac-probe.out` as JSON, values unchanged

<!-- STAGE 4: order -->
**Order of operations:**
1. Copy the recorded `PerformanceStatistics` dictionary into the JSON fixture (keys and values unchanged);
   leave out registry ids, paths and any serial or name of the Mac (parent ruling 2026-12-23, privacy).
2. Write C4.1–C4.3 from the checks; see them fail against the stub.
3. Write the reader until they pass.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_recorded_intel_accelerator_gives_busy_and_memory)'`
Claim: the recorded IntelAccelerator dictionary gives busy 0 % and 134963200 bytes in use
- C4.2 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(gpu_activity_is_the_fallback_busy_key)'`
Claim: a dictionary with only `GPU Activity(%)` = 12 gives busy 12
- C4.3 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_missing_memory_key_is_unknown)'`
Claim: a dictionary with no memory key gives memory in use unknown, not 0
Verify script: `docs/plans/resources-1449-i-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** On the operator's Mac, the one ignored probe
  (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`, helper `probe_gpu_on_this_machine`)
  prints
  the IntelAccelerator.
<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - The GPU in the machine channel
<!-- STAGE 5: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 5: tier-rationale -->
**Tier rationale:** Wiring a new metric into conventions phases C and F set (a sampler metric, the time-limited read,
  the `detail` frame); no new rule.
<!-- STAGE 5: size -->
**Size:** ~38k tokens (estimate: phase C, F and G daemon files)
**Depends on:** Stage 2, Stage 3, Stage 4
<!-- STAGE 5: items -->
**Items:** #1458
<!-- STAGE 5: scope -->
**Scope:** The load summary and Performance carry each GPU, and Top consumers rows carry a GPU % on Windows; the GPU
  is read only while one of them is on screen.
**Commit subject:** `feat(daemon): the machine channel carries the GPU (#1458)`

<!-- STAGE 5: files -->
**Files:**
- `crates/ralphy-daemon/src/machine/gpu.rs` - (new) the GPU metric: held by the summary at 5 s and Performance at 1 s,
  read through the time-limited read
- `crates/ralphy-daemon/src/machine/gpu_tests.rs` - (new) C5.1–C5.4 with a fake reading source
- `crates/ralphy-daemon/src/machine.rs` - `mod gpu;` and the metric in the machine sampler's metric enum
- `crates/ralphy-daemon/src/machine/detail.rs` - the frames of summary and Performance gain `gpus`; Top consumers rows
  gain `gpu` on Windows (phase F/G file; its name may differ)
- `crates/ralphy-machine/Cargo.toml` - delete the cargo-machete ignore list of Stage 1
- `Cargo.lock` - only if `cargo` rewrites it

<!-- STAGE 5: order -->
**Order of operations:**
1. Write C5.1–C5.4 from the checks; see them fail.
2. Add the metric and the frame fields; delete the machete list and run the `machete` gate row.

<!-- STAGE 5: checks -->
**Checks:**
- C5.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_gpu_is_not_read_without_a_viewer)'`
Claim: with no summary or Performance open, the GPU source is read 0 times in 60 s of paused time
- C5.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_blocked_gpu_read_gives_unknown_for_that_read)'`
Claim: a GPU source that blocks past the time limit gives `gpus` unknown for that read and the CPU of the same frame
    is sent
- C5.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(no_gpu_sends_an_empty_list_and_a_reason)'`
Claim: a machine with no GPU sends `gpus: []` and the reason "no supported GPU"
- C5.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(only_windows_rows_carry_a_process_gpu)'`
Claim: on a fake Windows reading, the Top consumers row of pid 10 carries `gpu: 40`; on a fake Linux reading the field
    is absent
- C5.5 · Proof: `V.assert_grep_zero(r'cargo-machete', ['crates/ralphy-machine/Cargo.toml'])`
Claim: the `Cargo.toml` of `ralphy-machine` holds no cargo-machete ignore list
Verify script: `docs/plans/resources-1449-i-verify-stage-5.py`

<!-- STAGE 5: manual -->
**Manual verification (if any):** none
<!-- END STAGE 5 -->
---

<!-- BEGIN STAGE 6 -->
## Stage 6 - GPU items, summary and column in the ADE
<!-- STAGE 6: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 6: tier-rationale -->
**Tier rationale:** ADE work inside the components of phases C, F and G (item list, summary slot, table column); the
  design-system entries exist from F and G.
<!-- STAGE 6: size -->
**Size:** ~42k tokens (estimate: phase C, F and G ADE files)
**Depends on:** Stage 5
<!-- STAGE 6: items -->
**Items:** #1458
<!-- STAGE 6: scope -->
**Scope:** Each GPU shows as a Performance item with its small and large chart and in the load summary, and the Top
  consumers table shows a GPU column only when the rows carry one.
**Commit subject:** `feat(ade): the Resources view shows each GPU (#1458)`

<!-- STAGE 6: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-resources-gpu.ts` - (new) the GPU item and summary values from the frame
- `crates/ralphy-daemon/assets/ui/wb-resources.part.html` - the GPU item and the column, bindings only (phase F file)
- `crates/ralphy-daemon/assets/ui/main.ts` - registers the component when it is one
- `crates/ralphy-daemon/ui-tests/wb-resources-gpu.test.mjs` - (new) C6.1–C6.4
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new test
- `crates/ralphy-daemon/ui-tests/harness-components.mjs` - lists the component
- `changelog.d/1458.md` - (new) one sentence: the Resources view shows each GPU

<!-- STAGE 6: order -->
**Order of operations:**
1. Write C6.1–C6.4 in the harness from the checks (fake `detail` frames); see them fail.
2. Write the module and markup until they pass; compare with `03-performance.png` and `05-top-consumers.png` on a
   scratch daemon.

<!-- STAGE 6: checks -->
**Checks:**
- C6.1 · Proof: `node --test --test-name-pattern="each gpu is a performance item" crates/ralphy-daemon/ui-tests/wb-resources-gpu.test.mjs`
Claim: a frame with two GPUs gives two Performance items named after them
- C6.2 · Proof: `node --test --test-name-pattern="a gpu chart has the short ranges only" crates/ralphy-daemon/ui-tests/wb-resources-gpu.test.mjs`
Claim: the large chart of a GPU item offers the ranges 60 s and 5 min and not 1 h or 24 h
- C6.3 · Proof: `node --test --test-name-pattern="no gpu shows a dash with its reason" crates/ralphy-daemon/ui-tests/wb-resources-gpu.test.mjs`
Claim: a frame with `gpus: []` shows "—" in the summary with the frame's reason as tooltip
- C6.4 · Proof: `node --test --test-name-pattern="the gpu column follows the rows" crates/ralphy-daemon/ui-tests/wb-resources-gpu.test.mjs`
Claim: Top consumers shows the GPU column when the rows carry `gpu` and hides it when they do not
Verify script: `docs/plans/resources-1449-i-verify-stage-6.py`

<!-- STAGE 6: manual -->
**Manual verification (if any):** Manual Playwright check in `tests/browser/resources/` on a scratch daemon, with
  screenshots compared to `03-performance.png` and `05-top-consumers.png` (saved under `.ralphy/screenshots`).
<!-- END STAGE 6 -->
---
