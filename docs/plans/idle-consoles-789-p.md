# Idle consoles prep: ADRs accepted and the session table split (epic #789, phase P) - Staged Execution Plan

<!-- scaffolded 2026-12-17 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Staged subagent execution over a dependency graph: parallel work, serial
integration, gate checks at every integration. Do NOT run as one linear task.
Run it as written — each stage in its own fresh subagent, the reviewer gate
as configured — whoever the parent is (a person's session or an agent running
it for its caller). Whether staging pays off was settled when the plan was
approved; a track that looks small still runs this way.

0. **Pre-execution gate** (mandatory, before launching any stage). Run:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/idle-consoles-789-p.md
   ```
   (Use `python` where `python3` is absent, common on Windows.) It checks
   placeholders, the stage graph, one proof per check, stage sizes, that the
   parent's part and every brief fit one read, and that no line passes 160
   characters; it ends with the stage index. If non-zero, abort and surface the offending lines. Fix or delete
   the flagged blocks; do NOT bypass. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/idle-consoles-789-p-run.md` is the parent's memory of the
   run. Append one line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/idle-consoles-789-p.md <N> <event> "<detail>"
   ```
   Events: `queued` (ready, waiting for a free slot), `launched` (tree, branch,
   brief path, and the executor's handle for the subagent — its id or output
   file), `returned`, `verifying` (integration gates started), `integrated`
   (SHA, once every gate is green), `red`, `stalled` (launched, then silent past
   the window), `retry`, `halted`. After a compaction, a resume, or any doubt
   about what is in flight, read the run log and `git worktree list` before
   the next action; a conversation summary is not a source.
2. Run Stage 0 (Pre-flight) yourself — it is mechanical and needs no
   subagent. If any gate is red on the baseline, abort.
3. **Launch the frontier.** A stage is *ready* when every stage its
   `Depends on:` names is integrated green. Launch ready stages longest
   `chain` first (the gate's stage index), then in plan order, never more in flight than `Concurrency` (`## Execution policy`), each as a
   fresh subagent (see `## Executor adapter`), and log `launched` (a ready
   stage with no free slot logs `queued`):
   - prompt: the one line printed by
     `python3 -B docs/plans/_verify.py brief docs/plans/idle-consoles-789-p.md <N>`, passed
     verbatim. The command writes the stage's brief (`## Hand-off prompt`
     filled, the stage block, the plan sections the stage works under) to
     `docs/plans/logs/idle-consoles-789-p-stage-<N>-brief.md` (a retry gets `-brief-2.md`, and
     so on: one record per attempt); the line tells the subagent to read it
     in one read
   - description: the stage title
   - `model` selected per Tier/Effort (see `## Executor adapter` mapping table)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/idle-consoles-789-p/stage-N` when you create it; whatever name the
     executor's isolation option reports otherwise — record it), under
     `## Execution policy` § Worktree root. Run `## Global conventions`
     § Worktree setup there first, and write the brief with
     `--workdir <worktree path>`.
   Before the first isolated launch, add a Worktree root inside the repo to
   `.git/info/exclude` unless `.gitignore` already ignores it, so the
   clean-tree checks keep meaning something.
   The gate in step 0 guarantees two ready stages never declare the same file:
   a shared file forces a dependency between them.
4. On each return, **integrate** — one stage at a time, in plan order among
   the stages that have returned:
   - isolated: `git cherry-pick <stage SHA>` onto the main working tree. A conflict means
     the stage touched a file outside its list: `git cherry-pick --abort` and
     treat it as a scope violation.
   - then log `verifying` and verify **independently** at the integrated `HEAD` — the subagent's
     reported results are a claim, not evidence. Re-run the stage's proofs
     yourself — its verify script, or every `Proof:` of its `**Checks:**` list
     run as its own command, never folded into one file-level run — and
     confirm each named test appears in the output as run — a filter
     matching nothing exits 0 on several runners. Then: build + every gate of
     `## Global conventions` clean (this is what catches two stages that edit
     different files but break each other), commit present in `git log`,
     post-stage report written, scope respected (only declared files touched).
     The bar holds: the test count is at least the previous integration's, and
     every limit and ratchet is where the plan set it. A drop or a raise is a
     ruling — yours, with its cause in the run log — never the stage's.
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
   - **stalled:** a stage is running only while its record shows activity —
     the executor's handle (transcript or output file) or its tree
     (`git log`, `git status`) changed within the `Stall window` of
     `## Execution policy`. Check both before reporting a stage as running.
     A parent that ends its turn to wait keeps a wake-up armed — a background
     command that ends after the window (`sleep 1200`, or the executor's
     timer), re-armed at each wake — so a silent stage still wakes it. Once no
     stage is in flight, stop the wake-up: left running, it holds the session
     open until the window ends.
     Past the window with no return, the stage is stalled: log `stalled` with
     its tree's new commits and `git diff --stat`, stop the subagent if the
     executor can, and treat the stage as red. Its uncommitted edits go with
     its worktree. When its commits pass the stage's gates at their tip, the
     retry starts from that tip; otherwise from the current `HEAD`. The retry
     prompt carries the partial report and the diff stat as
     `Tried and abandoned`.
5. Green -> Mode handling:
   - autonomous: recompute the ready stages and launch them (step 3).
   - semi-autonomous: Concurrency is 1. Post the post-stage summary +
     `Resume? [y / edit / abort]` and wait. `y` -> launch the next ready
     stage; `edit` -> user adjusts the next stage's block (its brief is written from it at launch) then `y`; `abort` -> stop
     (committed work is preserved).
   Red -> log `red`, then apply the `## Execution policy` retry rule (log
   `retry` at each relaunch, `halted` when execution stops for a human). A red stage holds only
   the stages that descend from it through `Depends on:`; the others keep
   launching.
6. After the final stage, stop any wake-up still armed, run `## End-to-end verification`, run the
   `## Reviewer gate` if not `none`, and fill `## End-to-end summary` (the
   `Commit SHA` column is the integrated SHA). Commit the filled plan and the
   reviewer output together as the closing commit
   `docs(plans): close idle-consoles-789-p with end-to-end summary`, so the tree ends
   clean. Then list any externally-blocked items still open (with reopen criteria) and,
   if the working-tree policy was `stash-authorized`, remind the user to
   `git stash pop` (name the stash ref).

Parent responsibilities (not delegable): launching ready stages, integrating
them one at a time, verifying green at every integration, running end-to-end
verification, running the reviewer gate if configured, producing the summary.
The parent alone writes to the main working tree while isolated stages run.

Resuming after a red stage or a lost session: read the run log first. Each
hand-off prompt only assumes prior commits exist in `git log`, not that they
came from subagents. If Stage K was fixed manually, its dependents become
ready unchanged. Never re-run integrated stages; remove the leftover worktrees
and branches of unintegrated stages (`git worktree list`) before relaunching.

### Resource selection vocabulary (read before launching each stage)

Each stage declares `Tier:` (cognitive load) and `Effort:` (reasoning budget).
The executor at runtime maps these to the cheapest viable resource on its
platform that meets BOTH dimensions. The plan does NOT name models — that is
the executor's responsibility (it knows its own lineup and pricing).

**Tier:**
- `mechanical` — literal execution of a well-specified hand-off (rename, move,
  apply pattern from list). Smallest model that can follow the instruction.
- `standard` — typical coding within the declared file list, light judgment.
- `judgment` — scope decisions, semantic synthesis, non-obvious refactors.
- `critical` — security, public contract, data migration, irreversible changes.

**Effort:**
- `minimal` — no extended reasoning; cheapest setting.
- `standard` — default reasoning budget.
- `extended` — maximum reasoning budget the executor offers.

**Selection rule:** pick the cheapest model × reasoning combo on your platform
that meets or exceeds the declared Tier and Effort. Do NOT auto-promote on
retry — if a `mechanical` stage fails twice, the classification was wrong;
STOP and replan rather than silently escalating to a bigger model.

**Role defaults** (apply when not overridden by a stage block):
- Parent / orchestrator: `standard / standard`
- Stage 0 (pre-flight gates): `mechanical / minimal`
- Reviewer gate: `critical / extended`
- Stage N >= 1: declared per stage; absence defaults to `standard / standard`

## Execution policy (fixed defaults unless user overrode)
- Mode: autonomous
- Concurrency: 3 — at most 3 ready stages in flight; a stage alone in flight runs in place, the
  others each in an isolated worktree. Integration stays one stage at a time.
- Worktree root: `C:/Dev/ralphy/.claude/worktrees/` — the repo keeps its worktrees there (earlier plans,
  `isolation: "worktree"`); add `**/.claude/worktrees/` to `.git/info/exclude` before the first isolated launch
- Commit authorization: per-stage-direct (an isolated stage commits on its worktree branch; the
  parent cherry-picks it)
- On red: auto-retry-up-to-2 — cap of 2 retries; each retry passes the prior failure excerpt plus
  the subagent's `Tried and abandoned` list, and narrows the instruction to the same file list; an
  isolated retry starts from a fresh worktree of the current `HEAD`. NEVER retry on scope
  violations, pre-commit hook rejections, test-weakening, or hook bypass attempts (escalate
  immediately). Never promote the stage's Tier on retry: a `mechanical` stage failing twice means
  the classification was wrong — stop and replan. On exhaustion: stop launching the red stage's
  descendants, keep running and integrating the stages that do not descend from it, and surface once
  nothing else can run.
- Stall window: 20 min — longer than the longest single command an executor runs in the foreground;
  a stage whose record and tree stay unchanged past it is stalled (`## Execution model` step 4).
- Working-tree policy: clean-required — per-state behavior is described inline in `## Stage 0`.
- Reviewer: deep  # one of a program of 18 stages that changes public contracts (peer session list,
  CLI JSON, desk.toml)
- Human-interaction stops: an escalation (scope violation, hook bypass, dirty tree, reviewer
  `fail`/`blocked`) launches nothing new — the stages in flight return and integrate, then execution
  halts; retry exhaustion halts once nothing else can run (see On red). Whenever execution halts
  awaiting a human decision (reviewer verdict `fail`/`blocked` after fix round; retry exhausted;
  scope violation / hook-bypass escalation; dirty-tree mid-run), the executor MUST send a push
  notification BEFORE yielding control (Claude Code: `PushNotification`; otherwise the executor's
  equivalent). Message format: `"Plan <slug>: <reason> — see <report-or-file path>"`, under ~120
  chars. With no notification tool, print the same message inside a `<<HUMAN_REQUIRED>>` ...
  `<<END>>` block so an outer harness can grep for it; an autonomous parent (an agent running this
  plan for its own caller) ends its final message with that block, so the caller sees it.
  `pass-with-pending` is not a stop: the run completes, and the `human-required` items travel in the
  final message. Do NOT notify on normal between-stage transitions or successful completion.

## Plan landing commit (mandatory before Phase 2)
Before launching Stage 1, the planner (NOT a subagent) makes a single commit
that lands this plan and its support artifacts. This is plan setup, not
feature work — isolating it here keeps Stage 0 and Stage 1+ scope-clean.

**Pre-check (mandatory):** before staging anything, inspect `C:\Dev\ralphy/.gitignore`.
The Plan landing commit assumes `docs/plans/` is **trackable**. Two cases:

- If `.gitignore` ignores `docs/plans/` wholesale (e.g. a `docs/plans/` line),
  **narrow the rule to ignore only generated artifacts**: replace that line
  with `docs/plans/logs/` and `docs/plans/__pycache__/`. The plan file,
  `_verify.py`, and verify scripts MUST be versioned; only gate logs and the
  bytecode cache Python writes when a script imports `_verify` are excluded.
  Do NOT use `git add -f` to bypass — the rule itself needs fixing.
- If `.gitignore` does not ignore `docs/plans/`, append `docs/plans/logs/`
  and `docs/plans/__pycache__/` where not already covered — the cache would
  otherwise dirty the tree on the first verify run and fail `clean-required`.
- If `.gitignore` ignores report files (e.g. `docs/plans/*-report.md`) while
  this plan's `Report policy` is `committed`, STOP: re-scaffold with
  `--report-policy gitignored`, or remove the pattern if reports should be
  versioned. A mismatch fails `clean-required` after the first stage.

The landing commit MUST contain:
1. `C:\Dev\ralphy/docs/plans/idle-consoles-789-p.md` — this plan file.
2. `C:\Dev\ralphy/docs/plans/_verify.py` — vendored verify primitives, written by
   `scaffold.py` (a missing or older copy is replaced; stage it even when the
   only change is the refresh). Stage scripts import it via
   `sys.path.insert(0, 'docs/plans'); from _verify import V`.
3. `C:\Dev\ralphy/docs/plans/_report-template.md` — scaffolded alongside the plan;
   subagents copy it as the starting structure for post-stage reports.
4. Every verify script this plan declares: `docs/plans/idle-consoles-789-p-verify-stage-<n>.py`, one per stage.
5. `C:\Dev\ralphy/.gitignore` with the narrowed/added rule from the pre-check above
   (plus the report-ignoring pattern when report-policy = `gitignored`).

Suggested subject:
`chore(plans): land idle-consoles-789-p staged plan + verify scripts`

After this commit, working tree is clean and Phase 2 starts.

## Logs policy
Gate execution logs are written to `C:\Dev\ralphy/docs/plans/logs/<prefix>-<ts>.log`
on every `run_gate()` call. They are **local evidence artifacts, not
versioned**: `docs/plans/logs/` is gitignored via the Plan landing commit.
Reports (committed alongside each stage) capture the deviations and
judgments needed for PR review; raw logs are kept locally for forensics.

## Executor adapter

Each stage runs in a fresh context window via whatever delegated-agent
mechanism the executor provides. Claude Code: `Agent` tool with
`subagent_type: general-purpose`; an isolated stage runs in the background —
launch every ready stage in one message so they run concurrently. When the
Worktree root is `.claude/worktrees/`, where `isolation: "worktree"` places its
trees, add that option and take the path and branch from the tool's result;
under any other root, create the tree as below and launch without it. Codex /
others: the equivalent fresh-window mechanism plus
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

**Model & effort selection:** the plan declares `Tier:` and `Effort:` per stage
(see `## Execution model` § Resource selection vocabulary). The executor maps
those to its own model lineup, picking the cheapest viable combo. The plan
itself names no model — only the executor knows what's available and what it
costs.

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

Do NOT omit `model` (omission inherits the parent's model and defeats the
cost-tiering — every stage would silently run on the parent's model).

**Any other executor:** the same shape over its own lineup — `mechanical` on
its smallest model, `standard` on its middle one, `judgment` and `critical` on
its largest; `Effort` maps to its reasoning-effort setting where it has one.
An executor with a single model runs every stage on it and says so in the run
log at the first launch.

Roles when no stage-level override is present:
- Parent / orchestrator: `standard / standard`
- Stage 0: `mechanical / minimal`
- Reviewer gate: `critical / extended`
- Stage N >= 1: as declared; default `standard / standard`

## Hand-off conventions (apply to every stage)

**Authorization:**
- MAY commit directly after all verifications pass — on the worktree's
  branch when the prompt names a `Working directory:`.
- MAY NOT push.
- MAY NOT write outside your working tree — the worktree, when the prompt
  names one; the main working tree belongs to the parent while stages run in
  parallel.
- MAY NOT modify files outside the stage's declared file list.
- MAY NOT touch pre-existing unrelated working-tree edits.
- MAY NOT skip gates or use --no-verify / bypass hooks.
- MAY NOT spawn nested subagents (no Agent calls inside this stage).
- MAY NOT weaken an assertion, delete a test, skip one, or raise a limit
  (a ratchet's max, a count a check allows) to turn a gate green. The stage's
  `**Checks:**` are the bar you build under, fixed for the whole stage: if a
  check, a limit, or an existing test is genuinely wrong, STOP and report.
  A paragraph that justifies a workaround is that STOP, written as a comment.
- MAY NOT change the machine outside the tree — install or update a
  toolchain, edit global config, start or stop a service: report what you
  need, and the parent provides it. A tool call denied by a permission check
  is the same: stop that line of work and report the exact call and why.

**Checks and proofs:**
- Tests assert what the check says, never what the code happens to do —
  write each new proof from the check, not by reading the implementation.
- A proof that is a new test: write it first and watch it fail for the right
  reason (red), then implement until it passes.
- Every `Proof:` must be seen to run: the named test appears in the runner
  output as executed and passed, not just a green suite.
- Re-run a command only after the code changed since its last green run; a
  repeat on unchanged code adds no information.
- Wait for a long command with one foreground run whose timeout covers it, or
  with its completion notification. The parent reads a record silent past the
  stall window of the run (20 min by default) as a dead stage.

**Scope discipline:**
- If the stage appears to require files outside the declared list, STOP and
  report. Do NOT silently expand scope.
- If pre-existing test/build failure is unrelated to this stage, STOP and
  report. Do NOT fix it.
- Improvements noticed outside the stage: list them under `Noticed, not
  touched` in the report and leave the code as it is.

**One-way doors found mid-stage:** a hard-to-reverse choice the plan's
`## One-way doors` does not cover (persisted schema, a contract someone else
consumes, a new dependency, a pattern the codebase does not have yet) is
yours to decide: record it under `Decisions` in the report — literal shape +
the alternative rejected and the property that disqualified it — **before**
writing the code that closes it. A choice that contradicts a door the plan
already fixed is a STOP.

**Failure protocol:**
- Gate fails within declared scope -> fix within scope and re-run the gate.
- Any STOP condition above -> return to parent with a clear reason.
- Context compacted mid-stage -> re-read your stage block and `git diff`
  before continuing.

**Return to parent:**
- Per-file summary with actual grep-found locations.
- Check results: check id -> proof run -> pass/fail.
- Gate results (pass/fail + snippets).
- Commit SHA + subject.
- Deviations from the plan, if any.
- Tried and abandoned: approaches discarded and why (mandatory on a red
  return — the parent passes it into the retry so the next attempt starts
  past the dead ends).
- Path to the post-stage report written to disk.

## Context
**Why.** Epic #789 delivers ADR-0083 (idle consoles) and, since its amendment of 2026-11-15, ADR-0088 (the process
registry). The program `idle-consoles-789.md` cuts the buildable part in three phases: this one (P), then A (the
registry) and B (on-demand start), which run side by side from P's tip. P holds the two changes both A and B need
before they start: the ADR facts they build on are corrected, and `session/manager.rs` (496 lines, one under the
limit, and edited by both A and B) is split so neither phase has to split it on its own branch.

**ADR status.** `docs/adr/TEMPLATE.md`: "proposed" means not yet built, and the status becomes "accepted" in the
commit that ships the code. So P does not accept an ADR. ADR-0088 becomes accepted in phase A's last stage, when the
registry ships. ADR-0083 stays proposed after this program: its Deactivate, memory trigger and Suspended (slices 1 to
3) are not built here. The operator asked for the ADRs to be accepted first; the repo rule wins (AGENTS.md: the source
document is correct), and the final report says so.

**Stale facts found by the review of 2026-11-11** (issue comments on #755 to #758) and checked on 2026-12-17:
- The Cursor row of ADR-0083 (Context table, and the D7 table of the 2026-11-15 amendment) says the id comes from
  `create-chat`. It does not: `mint_session_id` in `crates/ralphy-agent-cursor/src/command.rs` makes a v4 UUID and
  passes it with `--resume`, which the CLI accepts for an id that never existed (ADR-0042 D10). Measured for the
  headless mode only.
- The Context of ADR-0083 cites `session/manager.rs:121`, `:135` and `session/screen.rs:221`. Those lines moved; the
  text names the symbols instead: `ManagedSession::write`, `ManagedSession::resize`, and the `Event::PtyWrite` arm
  of `session/screen.rs`.

**A decision P records for phase B.** ADR-0083 D6 (as amended 2026-11-15) keeps PIDs in the custody record only in
`process-group` mode. Phase B builds the custody record before phase A has container modes, so B keeps the root's
PID, creation time and executable for every console. In `job` and `cgroup` modes the start-up pass then finds the
root gone (the tree ended with its container) and drops that part of the entry. P writes this into an amendment of
ADR-0083 so B builds to the ADR.

**Glossary.** A and B name three new things. P adds them to `CONTEXT.md` first, so no stage invents a word:
**Custody record**, **Start queue**, **Console survey**.

**Branch and PR.** Branch `docs/789-idle-consoles-prep`, made from local `main` at the landing commit. The parent
pushes it when the phase closes and opens its pull request (base `main`); the operator merges it before A and B.

**Out of scope.** Everything the program does not plan: Deactivate, the process view, the memory trigger, Suspended,
#758. Text a user reads never cites an ADR.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: not in scope — Stage 1 changes documents, Stage 2 moves code without a behaviour change.
- failure modes: C2.2 (every session-manager test passes unchanged after the move).
- idempotency / retry: not in scope — no new operation.
- authorization: not in scope — no route or verb changes.
- concurrency / ordering: existing: the REGISTRATION INVARIANT comments of `attach_as` and `watch` move with the code
  (C2.3 keeps the `sessions` lock held across the slot claim).
- data lifecycle: C1.5 (the custody record keeps the root identity in every mode: the rule phase B builds).
- external-dependency failure: not in scope — no outside call.
- state transitions: not in scope — no state changes.
- observability: not in scope — no log line changes.

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The custody record keeps the root identity in every container mode** — shape: an ADR-0083 amendment sentence;
  phase B builds `root: {pid, created, exe}` into every entry. Rejected: PIDs only in `process-group` mode, as the
  2026-11-15 amendment says — phase B would then wait for phase A's container modes, and the two phases could not run
  side by side. Forced by the program's order.

## Alternatives considered
- Each of A and B splits `manager.rs` on its own branch: rejected — two different splits of one file meet at merge as
  a conflict over the whole file.
- The ADR and glossary edits in phase A's first stage: rejected — phase B names the custody record and the start
  queue too, and would start before A's first stage is merged.

## Global conventions
- Stage gates (each verify script runs its own): Stage 1 runs `npx -y markdownlint-cli2@0.24.2` on the files it
  changed and `typos` on them; Stage 2 runs `cargo fmt --all --check`,
  `cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings`,
  `cargo run -q -p xtask -- oversized --check`, `cargo run -q -p xtask -- complexity --check --base main`, and the
  daemon's session-manager tests in one `cargo nextest run --locked`.
- Final gates (the parent, once, at the phase's last `HEAD`): `cargo run -q -p xtask -- gate --fast` (every row `ok`
  or `skipped`, exit 0; the log of a step is `target/gate/<step>.log`, and its first line reruns that step alone),
  then `cargo nextest run --workspace --locked` and `cargo test --doc --workspace --locked`, then
  `cargo run -q -p xtask -- changelog --check`.
- Known traps:
  - **CARGO_TARGET_DIR.** A parent session may have it set to another worktree's target. Unset it before cargo
    (`unset CARGO_TARGET_DIR`); each verify script drops it itself.
  - **Python.** Python 3.8 or later runs `_verify.py`. On this machine:
    `C:/Users/paulo/AppData/Roaming/uv/python/cpython-3.12-windows-x86_64-none/python.exe` (installed by `uv`).
  - **File size.** At most 500 lines per Rust, TypeScript, HTML and `.mjs` file; at most 100 characters per Rust or
    TypeScript line. A split is its own commit with no behaviour change (ADR-0022).
  - **Plain English**, short literal sentences, in docs, comments and commit messages.
  - **Line endings:** write files with LF (the Write and Edit tools); never a bash heredoc for a script.
  - **Never stop a process by its name**: the operator's own daemon runs on this machine.
  - **Never run `scripts/update-ralphy.ps1`**: it restarts the daemon and ends every console, the parent's too.
- Invariants: English only; text a user reads never cites an ADR; the public API of each crate keeps its paths.
- Commit style: ONE commit per stage that includes BOTH the code changes AND
  the post-stage report file. The report is staged alongside code; there is
  no separate "report commit". Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` — the agent and model
  that wrote the stage, as the executor names itself (its own attribution
  rule wins); an executor that cannot name itself leaves the trailer out.
- Report content: do NOT include the stage's own commit SHA in the report
  body (impossible: the file is part of the commit). The parent emits the
  canonical stage->SHA mapping in the End-to-end summary table.
- Staging: only files the stage declares PLUS the stage's own
  `idle-consoles-789-p-stage-{N}-report.md`, by explicit path; never `git add -A`.
- Worktree setup: none — the checkout alone suffices; any cargo command runs with `CARGO_TARGET_DIR` unset.
- Shared runtime: none — no proof binds a port or a shared file.

## Hand-off prompt
One brief serves every stage. At launch the parent runs
`python3 -B docs/plans/_verify.py brief docs/plans/idle-consoles-789-p.md <N>` (plus
`--workdir` and the worktree path for an isolated stage). It writes the stage's
brief to `docs/plans/logs/` — this prompt with `{{N}}`, `{{TITLE}}` and
`{{ITEMS}}` filled, then the stage block, then the plan sections the stage works
under — and prints the one-line prompt the parent passes to the subagent.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Idle consoles prep: ADR facts and the session table split (epic #789, phase P).
This brief is your whole hand-off, in one document: this prompt, then your stage
block (your authoritative spec), then the sections of the plan
C:/Dev/ralphy/docs/plans/idle-consoles-789-p.md you work under, copied when you were launched. The plan
file itself is the parent's; everything you need from it is below. Then read the
repo's agent instruction files for repo-wide rules, whichever exist:
`C:\Dev\ralphy/AGENTS.md`,
`C:\Dev\ralphy/CLAUDE.md`,
or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: docs/789-idle-consoles-prep
Your working tree is `git rev-parse --show-toplevel` from where you start. When it
differs from the repo root above (or this prompt ends with a `Working directory:`
line), you are in an isolated worktree: that path replaces the repo root everywhere,
and you commit on the branch checked out there.
Platform: Windows 11  (Windows: use bash syntax, forward slashes; Python is the `uv` one in Global conventions)
Before any cargo command: `unset CARGO_TARGET_DIR`. Never stop a process by its name.

Status: every stage your block's `Depends on:` names, and their own prerequisites,
is integrated green at your starting `HEAD` (`none`: you build on the plan landing
commit). Other stages may be integrated or still running elsewhere: build only on what
your dependencies wrote. Prior work is in `git log --oneline` and
`git show --stat <sha>`, in `Critical files` below, and, for a specific surprise or
deviation, in `docs/plans/idle-consoles-789-p-stage-K-report.md`. Git is the source of truth.
Line-number hints in the plan may be stale; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Run your block's Order of operations; a step naming a procedure runs that recipe from
`Procedures` below on the input the step gives. Then every proof of its Checks and
every gate of `Global conventions` passes, and the commit step below closes the stage.
Authorization, scope, failure and return-to-parent: `Hand-off conventions` below.

Commit step: copy `docs/plans/_report-template.md` to
`docs/plans/idle-consoles-789-p-stage-{{N}}-report.md` and fill it (leave the `Commit:` slot as
`_filled by parent_`), then stage the code files AND the report together by explicit
path and commit with the `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` trailer.
One commit per stage.

Begin now.
```
<!-- END HANDOFF TEMPLATE -->

## Stage 0 - Pre-flight (mandatory, no feature work, no commit, no versioned report)
**Tier:** mechanical
**Effort:** minimal
Purpose: record baseline state and apply the working-tree policy so later
failures cannot be blamed on prior repo state. Plan support artifacts
(`_verify.py`, verify scripts, the plan file) are already committed via the
Plan landing commit before Phase 2 began.

**No versioned report:** Stage 0 must NOT write `idle-consoles-789-p-stage-0-report.md`
under `docs/plans/` — that would leave the working tree dirty and conflict
with `clean-required`. Baseline evidence goes to the gitignored logs dir;
the human-readable summary is returned to the parent.

1. Capture `git status` and the current HEAD SHA. Write them to
   `C:\Dev\ralphy/docs/plans/logs/idle-consoles-789-p-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-idle-consoles-789-p-pre"`; record stash ref in the log + parent summary.
   - integrate-existing: leave changes in place; list them in the log + parent summary.
   - abort-until-clean: abort the plan; user resolves manually.
3. Run every gate (build, lint, tests, etc.) on the resulting baseline.
   `run_gate()` already writes its own per-command log under `docs/plans/logs/`.
4. Red -> abort. Green -> working tree must still be clean (or match the
   integrate-existing manifest); proceed to Stage 1.

## Reviewer gate (only if Reviewer != none)
**Tier:** critical
**Effort:** extended
After the final stage commits green, the **parent** dispatches a fresh
reviewer subagent — never a stage subagent, never a child of one — over the
whole plan: diff range `<plan landing commit>..HEAD` and **every** check of
every stage block, whoever wrote them.
- reviewer: light -> accounts for every check: the proof ran green at `HEAD`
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

Reviewer returns a verdict in
`pass | pass-with-notes | fail | blocked`
plus a check table (check id, proof run, `file:line` evidence, result) and a
findings list (each: `file:line`, severity, description).
Reviewer never edits code and never replans.
If a `reviewer` skill is available in the executor, prefer it; otherwise use
an inline QA prompt that takes the plan + diff range as input.

### Arbiter (run only if findings list is non-empty)
**Tier:** critical / **Effort:** standard
Reads the reviewer verdict + findings + diff range. For each finding,
applies this decision tree verbatim:

1. Is this a real defect? (correctness, security, contract, data integrity)
   - No  -> classify `nice-to-have`.
   - Yes -> step 2.
2. Is the fix mechanical (one obvious right answer, no design choice)
   AND fully inside the plan's declared file list?
   - Yes -> classify `must-fix`.
   - No  -> classify `open`.

Arbiter records both answers per finding in the output md (auditable).
Arbiter does NOT edit code and does NOT replan.

### Fix round (run only if any `must-fix` exists; HARD MAX = 1 round)
**Tier:** standard / **Effort:** standard
Fix-subagent receives only the `must-fix` items + their target files.
- Applies fixes within those files only.
- For each item: writes a `fix note` -- what changed, line(s), and one
  sentence linking the change to the original finding.
- If a `must-fix` proves to require out-of-scope work or a design choice,
  reclassify it as `open` and skip it. Do NOT block sibling fixes.
After the round: re-run every declared gate (build/lint/test/etc.). Gate
failure does NOT trigger another fix round -- the failure goes into the
pending list and the verdict degrades.

### Re-review (conditional)
Run a second reviewer pass (same level: light/deep) only if EITHER:
- The plan's Tier was `critical`, OR
- The fix round modified files outside the declared scope of the
  originating `must-fix` finding (scope-creep signal).

Any *new* finding from re-review is resolved as below, in the next sequence
file. Re-review does NOT trigger another fix round.

### Resolve before escalating (parent)
Every `open` finding, and every question the reviewer leaves open, is the
parent's to answer first — the code, the plan, the repo's docs and git
history usually hold the answer. Record each answer with its evidence under
`## Resolved by the parent`; an answer that turns into a mechanical in-scope
fix is applied and re-gated like a fix-round item.
A finding reaches a human only when acting on it risks one of:
- a regression for someone who depends on today's behaviour;
- loss or corruption of data;
- a high-risk or irreversible change (security, public contract, migration);
- context nothing in the repo or plan provides.
Those become `human-required`, each naming its criterion. When unsure, the
cost of a wrong guess decides: one of the four above goes to the human,
anything cheaper to reverse stays with the parent.

### Output file (always written when this gate runs)
Path: `docs/plans/reports/idle-consoles-789-p_reviewer_<seq>.md`
- `<seq>` is a zero-padded 3-digit counter starting at `001`, incremented
  for each run of this gate against the same plan.
- Each sequence file is **immutable** once written. Re-runs produce a
  new file, never overwrite.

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
- `## Pending` -- every `human-required` item. Each entry:
  - `file:line`
  - reviewer's original finding (short quote)
  - the criterion that needs a human (regression / data loss / high-risk /
    missing context) and what the parent already established
  - the decision the human is asked to make

Verdict mapping:
- `pass` / `pass-with-notes` -- reviewer's original verdict, no findings
  needed fixing.
- `pass-with-fixes` -- all `must-fix` corrected, no pending items.
- `pass-with-pending` -- corrections completed (or none needed), but
  `Pending` holds `human-required` items.
- `fail` / `blocked` -- reviewer's verdict was `fail`/`blocked`, OR gates
  failed after the fix round. Parent stops the plan and surfaces (to the
  user, or to its caller when it runs autonomously) the md
  file path to the user.

## Critical files (cross-stage index)
| File | Stages |
|---|---|
| `docs/adr/0083-an-idle-console-is-suspended-then-hibernated.md` | 1 |
| `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md` | 1 |
| `CONTEXT.md` | 1 |
| `crates/ralphy-daemon/src/session/manager.rs` | 2 |
| `crates/ralphy-daemon/src/session/manager/attach.rs` (new) | 2 |
| `changelog.d/789-idle-consoles-prep.md` (new) | 2 |

## End-to-end verification (after final stage)
- `python -B docs/plans/idle-consoles-789-p-verify-stage-1.py` and `...-stage-2.py` at the final `HEAD`.
- The final gates of `## Global conventions`.
- Manual: none.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | ADR facts and glossary terms | standard | standard | sonnet | 8/8 | fd8aef9b3 | green | `idle-consoles-789-p-stage-1-report.md` |
| 2 | Split attach and watch | mechanical | minimal | haiku | 5/5 | 5557e82ed | green (attempt 2, finished by parent) | `idle-consoles-789-p-stage-2-report.md` |

Reviewer: `pass-with-fixes` (`reports/idle-consoles-789-p_reviewer_001.md`), one doc fix in ADR-0083. End-to-end: `gate
--fast` ok, doctests ok, nextest 4890/4895; the 5 failures need a directory symlink, which this Windows machine
refuses (environment). Tests built with `CARGO_PROFILE_DEV_DEBUG=0` (disk space, operator's choice). Branch made from
`main` at d4c159bbf. Not pushed: the operator opens the pull request.
<!-- one row per stage. `Model used` is what the executor actually selected
on its platform for the declared Tier/Effort (the executor fills this — the
plan never prescribes model names). Used post-hoc to audit whether the
platform mapping is well-calibrated. `Checks proven` is `proven/total` from
the parent's independent re-run of the stage's proofs. If <40% of rows are mechanical/standard,
the decomposition is suspect — too many stages classified as judgment/critical
defeats the cost-savings purpose. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Correct the stale facts of ADR-0083 and ADR-0088, and add the glossary terms
**Tier:** standard
**Effort:** standard
**Tier rationale:** documents only, but the amendment must state a rule phase B builds to, in the ADR's own voice.
**Size:** ~66k tokens
**Depends on:** none
**Items:** #789
**Scope:** ADR-0083 states the true Cursor fact, names symbols instead of old line numbers, and has an amendment that
keeps the root identity in every mode; `CONTEXT.md` defines Custody record, Start queue and Console survey.

**Files:**
- `docs/adr/0083-an-idle-console-is-suspended-then-hibernated.md`
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md`
- `CONTEXT.md`

**What changes in each file:**
- `docs/adr/0083-an-idle-console-is-suspended-then-hibernated.md` - fix the Cursor cell of the Context table and of
  the 2026-11-15 D7 table; replace the three stale line references; add the amendment of the run's date.
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md` - its header says ADR-0083 is "(proposed)";
  keep it; add one line under its 2026-11-16 amendment's "Left open" only if a stale fact is found (read it whole).
- `CONTEXT.md` - three new terms, in the block of ADR-0083/0088 terms (after **Work process**).

**Order of operations:**
1. Read both ADRs whole, `crates/ralphy-agent-cursor/src/command.rs` (`mint_session_id`) and `docs/adr/TEMPLATE.md`.
2. In ADR-0083 Context table, Cursor row: "Choose the id at launch" becomes "a v4 UUID that Ralphy makes, passed
   with `--resume` (the CLI accepts an id that never existed; measured headless only)". In the D7 table of the
   2026-11-15 amendment: "chosen (`create-chat`)" becomes "chosen (a UUID passed with `--resume`)".
3. In the Context paragraph that cites line numbers: `session/manager.rs:121`, `:135` become "`ManagedSession::write`
   and `ManagedSession::resize` (`session/manager.rs`)"; `session/screen.rs:221` becomes "the `Event::PtyWrite` arm
   of `session/screen.rs`".
4. Append `## Amendment <YYYY-MM-DD> — the custody record keeps the root in every mode` (the run's date) at the end of
   ADR-0083, in the voice of the other amendments: it changes D6; the record keeps, for each console, its root
   process's PID, creation time and executable in every container mode; in `job` and `cgroup` modes the start-up pass
   finds that root gone and drops it; a process is ended only when all three match. Reason: the start-up work can
   ship before the containers. One `Compliance, added` line (behavior, pinned by the tests of the start-up pass), and
   one line listing the two facts corrected above. Add the new amendment to the header lines at the top (the
   "Amendment of ... below" list).
5. Add to `CONTEXT.md`, each as `**Term**:` + 2-4 lines + `_Avoid_:` + `(ADR-0083)`:
   - **Custody record**: the file under the daemon's store that lists each console the daemon hosts, with its root
     process and its saved screen, so a restarted daemon can end the orphans and show each console as it was.
     Avoid: process registry (the live record), session list.
   - **Start queue**: the one queue in the daemon that every console start waits in; at most two starts run at once,
     and a console the operator clicked goes first. Avoid: launch lock, record claim (that joins a live session).
   - **Console survey**: the observe-only record, one line a minute per console while the operator turns it on, of
     each console's processes, memory and idle time; it is read before the hibernation trigger is built.
     Avoid: telemetry (nothing leaves the machine), metrics.
6. Commit subject: `docs(adr): correct ADR-0083 facts and add the custody, start queue and survey terms`.

**Checks:**
- C1.1 — the Cursor `create-chat` claim is gone from ADR-0083 · Proof:
  `V.assert_grep_zero(r"chosen \(`create-chat`\)|`create-chat` returns a new id", [ADR83])`
- C1.2 — no stale line reference stays in ADR-0083 · Proof:
  `V.assert_grep_zero(r"session/manager\.rs:1[23][15]|session/screen\.rs:221", [ADR83])`
- C1.3 — ADR-0083 ends with the new amendment heading · Proof:
  `V.assert_grep_nonzero(r"^## Amendment \d{4}-\d{2}-\d{2} — the custody record keeps the root in every mode$", [ADR83])`
- C1.4 — ADR-0083 and ADR-0088 both still read `Status: proposed` · Proof:
  `V.run_proof("git grep -c -e '^Status: proposed$' -- docs/adr/0083-*.md docs/adr/0088-*.md", expect=[":1"], check="C1.4")`
- C1.5 — `CONTEXT.md` defines **Custody record** · Proof: `V.assert_grep_nonzero(r"^\*\*Custody record\*\*:", ["CONTEXT.md"])`
- C1.6 — `CONTEXT.md` defines **Start queue** · Proof: `V.assert_grep_nonzero(r"^\*\*Start queue\*\*:", ["CONTEXT.md"])`
- C1.7 — `CONTEXT.md` defines **Console survey** · Proof: `V.assert_grep_nonzero(r"^\*\*Console survey\*\*:", ["CONTEXT.md"])`
- C1.8 — the three files pass markdownlint · Proof:
  `npx -y markdownlint-cli2@0.24.2 docs/adr/0083-*.md docs/adr/0088-*.md CONTEXT.md`

Verify script: docs/plans/idle-consoles-789-p-verify-stage-1.py

**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Split attach and watch out of the session table
**Tier:** mechanical
**Effort:** minimal
**Tier rationale:** a move of three methods into a sibling file, by ADR-0022; no behaviour or signature changes.
**Size:** ~20k tokens
**Depends on:** none
**Items:** #789
**Scope:** `SessionManager::attach`, `attach_as` and `watch` move to `session/manager/attach.rs`, so
`session/manager.rs` has room for phase A and phase B.

**Files:**
- `crates/ralphy-daemon/src/session/manager.rs`
- `crates/ralphy-daemon/src/session/manager/attach.rs` (new)
- `changelog.d/789-idle-consoles-prep.md` (new)

**What changes in each file:**
- `crates/ralphy-daemon/src/session/manager.rs` - remove the three methods; add `mod attach;`.
- `crates/ralphy-daemon/src/session/manager/attach.rs` (new) - `impl SessionManager { attach, attach_as, watch }`
  with their doc comments and the REGISTRATION and EXACTLY-ONCE REPLAY INVARIANT comments, unchanged.
- `changelog.d/789-idle-consoles-prep.md` (new) - `kind: internal`, one sentence ("The session table's attach and
  watch moved to their own module.").

**Order of operations:**
1. Read `docs/adr/0022-file-split-conventions.md`, then `session/manager.rs` and `manager/attachment.rs`.
2. Move the three methods, byte for byte, into `manager/attach.rs` as a second `impl SessionManager` block; fix only
   the `use` lines. `evict_all`, `notify` and every other item stay in `manager.rs`.
3. Write the fragment. Commit subject: `refactor(daemon): move attach and watch out of the session table`.

**Checks:**
- C2.1 — `session/manager.rs` has at most 400 lines · Proof:
  `V.run_proof(LINES_MANAGER_AT_MOST_400, expect=[], check="C2.1")`
- C2.2 — every test of `session::manager` passes unchanged · Proof:
  `cargo nextest run -p ralphy-daemon --locked -E "test(/session::manager::/)"`
- C2.3 — `attach.rs` keeps the REGISTRATION INVARIANT comment · Proof:
  `V.assert_grep_nonzero(r"REGISTRATION INVARIANT", ["crates/ralphy-daemon/src/session/manager/attach.rs"])`
- C2.4 — no file is over 500 lines or a Rust line over 100 characters · Proof:
  `cargo run -q -p xtask -- oversized --check`
- C2.5 — the changelog fragment passes the check · Proof: `cargo run -q -p xtask -- changelog --check`

Verify script: docs/plans/idle-consoles-789-p-verify-stage-2.py

**Manual verification (if any):** none
<!-- END STAGE 2 -->
---
