# The process registry, one container per console (epic #789, phase A) - Staged Execution Plan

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
   python3 -B docs/plans/_verify.py gate docs/plans/idle-consoles-789-a.md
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
   **Run log:** `docs/plans/logs/idle-consoles-789-a-run.md` is the parent's memory of the
   run. Append one line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/idle-consoles-789-a.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/idle-consoles-789-a.md <N>`, passed
     verbatim. The command writes the stage's brief (`## Hand-off prompt`
     filled, the stage block, the plan sections the stage works under) to
     `docs/plans/logs/idle-consoles-789-a-stage-<N>-brief.md` (a retry gets `-brief-2.md`, and
     so on: one record per attempt); the line tells the subagent to read it
     in one read
   - description: the stage title
   - `model` selected per Tier/Effort (see `## Executor adapter` mapping table)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/idle-consoles-789-a/stage-N` when you create it; whatever name the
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
   `docs(plans): close idle-consoles-789-a with end-to-end summary`, so the tree ends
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
- Reviewer: deep  # 8 stages, unsafe FFI (ADR-0072 D13), new contracts: /api/sessions fields, ralphy
  console JSON, the systemd unit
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
1. `C:\Dev\ralphy/docs/plans/idle-consoles-789-a.md` — this plan file.
2. `C:\Dev\ralphy/docs/plans/_verify.py` — vendored verify primitives, written by
   `scaffold.py` (a missing or older copy is replaced; stage it even when the
   only change is the refresh). Stage scripts import it via
   `sys.path.insert(0, 'docs/plans'); from _verify import V`.
3. `C:\Dev\ralphy/docs/plans/_report-template.md` — scaffolded alongside the plan;
   subagents copy it as the starting structure for post-stage reports.
4. Every verify script this plan declares: `docs/plans/idle-consoles-789-a-verify-stage-<n>.py`, one per stage.
5. `C:\Dev\ralphy/.gitignore` with the narrowed/added rule from the pre-check above
   (plus the report-ignoring pattern when report-policy = `gitignored`).

Suggested subject:
`chore(plans): land idle-consoles-789-a staged plan + verify scripts`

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
**Why.** An operator keeps about 50 agent consoles, on a machine with little memory, and nobody knows which processes
each console holds or what they cost: the daemon keeps only the root PID of each PTY, and finds the rest of the tree
only when it kills it. ADR-0088 decides a **process registry** with one container per console, and ADR-0083 D17 says
an observe-only survey must measure the consoles before slice 1 (Deactivate) is built. This phase builds both. Read
ADR-0088 (both parts) and the ADR-0083 amendments of 2026-11-15 and 2026-11-16 before any stage.

**What ships (one pull request, branch `feat/789-process-registry`, from phase P's tip):**
- Each console starts inside its container and ends with it: a Windows job (with `KILL_ON_JOB_CLOSE`) entered through
  a launcher, a Linux cgroup leaf when the daemon runs in a delegated systemd unit, else a process group.
- The daemon's process registry: one row per process (PID, creation time, executable, parent, entered, left), job
  events, a resync every 60 s, samples only while an observer asks, the work-process kind, and a summary per console
  in `/api/sessions`.
- `ralphy console list|show|processes` (read-only, `--format json`) and a `ralphy doctor` line for the container mode.
- `ralphy console survey on|off|status|summary`: the ADR-0083 D17 record, opt-in.

**Stage 1 is a spike, and it can halt the phase.** ADR-0088 (amendment 2026-11-16, D3) says the Windows means is
chosen by a spike that builds both: the launcher, and Ralphy's own ConPTY spawn with `PROC_THREAD_ATTRIBUTE_JOB_LIST`.
Stages 2 to 8 are written for the launcher, because the own spawn rewrites the spawn that `portable-pty` does, in
`unsafe` FFI (ADR-0072 D13). Rule: the launcher is chosen when it passes all five points of D3. When the launcher fails
a point, Stage 1 ends red with `needs-replan` in its report, and the parent halts phase A for the operator.

**Decisions taken without a gate (recorded here, and in the final report):**
- **The launcher's handshake.** The daemon makes the job, starts `ralphy console-launcher --wait-event <name> -- <agent
  command>` in the PTY, assigns the launcher's process to the job from the daemon side, then sets a named event. The
  launcher starts the agent only after the event; it never holds a job handle, so only the daemon does (D2). It
  swallows Ctrl+C with a handler routine that returns TRUE (never `SetConsoleCtrlHandler(None, TRUE)`: the agent
  inherits that flag), so Ctrl+C reaches the agent and the console lives. The daemon sets the event only after the
  assignment succeeds; when it fails, the daemon ends the launcher at once through its process handle (Stage 1 spike,
  ADR-0088 amendment 2026-12-17).
- **The batch refusal runs on the agent's command line** in the daemon, before the launcher starts (`ralphy-pty`
  applies it to the wrapped command), so the operator gets today's message before any process starts.
- **No peer push and no remote observer yet.** New fields in the session list are `serde(default)`; the 30-second
  read carries them. `PEER_PROTOCOL_VERSION` stays at 7: ADR-0088 D8 raises it for the push messages, which come with
  the process view (slice 1). An older peer's row has no `processes` block, which reads as unknown.
- **No 2-second view observer yet.** Its only user is the process view in the ADE (slice 1). This phase has two
  observers: the survey (container totals every 60 s) and a one-shot read when `ralphy console` asks.
- **`ralphy console` reads this daemon's consoles only.** A peer's consoles are read with the peer's own CLI.
- **The survey is opt-in** (`ralphy console survey on`), and `ralphy console survey summary` reads the survey files
  on the same machine: they are a record for the operator, not a live fact.
- **ADR-0088 becomes accepted in Stage 8**, when the registry ships (`docs/adr/TEMPLATE.md`). ADR-0083 stays proposed.

**Platform limits of this run.** The parent runs on Windows 11. WSL does not start on this machine (the virtual
machine platform is off), and no Mac is at hand. So Linux and macOS code is kept thin: each Unix rule that can be pure
logic (the cgroup steps, a `/proc/<pid>/stat` parser) is written without `cfg(unix)` and tested on Windows with a
temporary directory; the `cfg(unix)` calls (`exec`, `killpg`, `prctl`) are a few lines each. `ralphy-proc-util` is
type-checked for Linux with `cargo clippy --target x86_64-unknown-linux-gnu`. The Linux and macOS suites run in the
pull request's Linux CI and in a manual run of the release workflow (`## End-to-end verification`).

**Out of scope.** The process view in the ADE, Deactivate, the memory trigger, Suspended (ADR-0083 slices 1 to 3),
ending one work process (ADR-0088 "Left open"), the restart coordinator of ADR-0083 D18, #758. Text a user reads never
cites an ADR.

**Gate warnings carried here.** Stages 1-2 and 2-3 are chains under ~45k tokens; each keeps its own outcome (a
measured decision; the Windows calls; the Unix calls), so a red stays small.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C7.4 (an unknown `<console>` is refused with exit code 2); C8.5 (the survey verb takes only `on` as
  a boolean).
- failure modes: C4.3 (a failed job assignment starts nothing); C3.5 (a cgroup step that fails leaves the daemon in
  `process-group` mode); C5.4 and C3.4 (a fact that could not be read is unknown, never zero).
- idempotency / retry: C5.2 (a resync twice gives the same rows); existing: `Session::close` is idempotent.
- authorization: existing: every `/api/` route is behind the daemon's token; C8.4 (the acting survey verbs are refused
  inside a console, ADR-0088 D9).
- concurrency / ordering: C4.2 (the launcher starts the agent only after the assignment); C6.1 (the first observer
  starts sampling and the last stops it); C5.3 (a member the events missed appears at the resync).
- data lifecycle: C5.5 (a console's rows go with the console); C8.3 (survey files older than 30 days are deleted).
- external-dependency failure: C3.5 (no delegated cgroup: `process-group` mode, said in the log and the doctor);
  C2.6 (`process_facts` of a process that ended returns unknown facts, not an error).
- state transitions: C5.1 (a row enters and leaves); C6.2-C6.4 (the process kind).
- observability: C5.6 (the summary in `/api/sessions`); C7.5 (the doctor line); C8.2 (the survey line).

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Container mode wire words** — shape: `"job"`, `"cgroup"`, `"process-group"`, from one Rust enum
  `ralphy_proc_util::container::ContainerMode` with `as_wire()`. Forced: ADR-0088 D2 names them; the CLI JSON, the
  doctor and the page read them.
- **The `processes` block of a session row** — shape: `"processes": {"mode": "job", "count": 3, "complete": true,
  "per_process": true, "memory": null, "commit": null, "cpu_ms": null, "work": null, "last_activity": null,
  "read_at": 1734400000}` on `SessionInfo` and `HostedSessionInfo`, `#[serde(default, skip_serializing_if =
  "Option::is_none")]`; a number is bytes, milliseconds or Unix seconds; `null` is unknown. Rejected: the fields
  flat on the row — an older peer's row could not say "no registry" as one fact.
- **`GET /api/consoles`** — shape: `{"mode": "job", "consoles": [<row with "processes">]}`; `?id=<n>` gives one
  console with `"rows": [{"pid", "created", "exe", "parent", "kind": "agent"|"work", "memory", "commit", "cpu_ms",
  "entered_at", "left_at"}]`. The CLI's `--format json` prints this body unchanged. Rejected: the CLI reading
  `/api/sessions` — it carries peers and no rows, and a read there does not resync.
- **The launcher subcommand** — shape: `ralphy console-launcher [--wait-event <name>] [--cgroup <dir>] -- <program>
  <args>`, hidden from `--help`; exit code 125 when it cannot enter its container. The daemon and the CLI are one
  binary, so the contract never crosses versions.
- **`RALPHY_CONSOLE_ID`** — shape: the console's session id as decimal text, set by the daemon on every console.
  Forced: ADR-0088 D9 names it.
- **The systemd unit gains `Delegate=yes`** — shape: one line in `[Service]`. A unit installed before it runs in
  `process-group` mode until `ralphy daemon install` writes it again (ADR-0088 Consequences).
- **The survey line** — shape: one JSON object per line in `<store>/console-survey/<YYYY-MM-DD>.jsonl`, keys `at`,
  `console`, `agent`, `kind`, `mode`, `count`, `work`, `memory`, `commit`, `cpu_ms`, `io_bytes`, `state`, `idle_s`;
  files older than 30 days are deleted. Rejected: SQLite — Ralphy has no database of its own (ADR-0083 Considered
  options).
- **New `windows-sys` features, no new crate** — `Win32_System_JobObjects`, `Win32_System_ProcessStatus`,
  `Win32_System_IO` in `ralphy-proc-util`. Rejected: `sysinfo` — it reads the whole process table and brings the
  `windows` and `ntapi` crates (ADR-0088 Considered options).

## Alternatives considered
- The registry before the containers (rows from a snapshot of the process table): rejected — ADR-0088 replaces that
  model; rows would have to be rebuilt once the containers land.
- One stage for the whole Windows and Unix container code: rejected — ~45k tokens of reading plus FFI on two
  platforms in one window, and a red in one platform would hold the other.

## Global conventions
- Stage gates (each verify script runs its own, once, after the commit): `cargo fmt --all --check`;
  `cargo clippy --locked -p <changed crates> --all-targets --all-features -- -D warnings`;
  `cargo run -q -p xtask -- oversized --check`; `cargo run -q -p xtask -- complexity --check --base main`;
  a stage that changes `ralphy-proc-util` also runs
  `cargo clippy --locked --target x86_64-unknown-linux-gnu -p ralphy-proc-util --all-targets -- -D warnings`;
  an ADE stage runs `node --test crates/ralphy-daemon/ui-tests` and the `tsc`, `oxlint` and `oxfmt` commands of
  `crates/xtask/src/gate/steps.rs`. The changed crates' tests run in ONE `cargo nextest run --locked`, filtered to the
  stage's tests (the daemon's whole suite takes many minutes on Windows). Check the exit code, never a piped `tail`.
- Final gates (the parent, once, at the phase's last `HEAD`): `cargo run -q -p xtask -- gate --fast` (every row `ok`
  or `skipped`, exit 0; the log of a step is `target/gate/<step>.log`, and its first line reruns that step alone),
  then the Windows suite `cargo nextest run --workspace --locked` and `cargo test --doc --workspace --locked`, then
  `cargo run -q -p xtask -- changelog --check`.
- Known traps:
  - **CARGO_TARGET_DIR.** A parent session may have it set to another worktree's target. Unset it before cargo
    (`unset CARGO_TARGET_DIR`); each verify script drops it itself.
  - **Python.** Python 3.8 or later runs `_verify.py`. On this machine:
    `C:/Users/paulo/AppData/Roaming/uv/python/cpython-3.12-windows-x86_64-none/python.exe` (installed by `uv`).
  - **File size: at most 500 lines** per Rust, TypeScript, HTML and `.mjs` file (every line counts), and at most 100
    characters per Rust or TypeScript line. Measured at plan time: `ralphy-proc-util/src/lib.rs` 492,
    `ralphy-pty/src/lib.rs` 495, `ralphy-daemon/src/routes/ws_command.rs` 494, `ralphy-daemon/src/session.rs` 421,
    `ralphy-cli/src/doctor.rs` 443, `ralphy-cli/src/doctor/tests.rs` 485, `ralphy-daemon/src/autostart.rs` 410. A
    file past the limit is split first, in its own commit with no behaviour change (ADR-0022), and moved code keeps
    its public path through a `pub use` in the parent.
  - **Function complexity at most 10** (Rust cognitive); a closure and every `#[cfg]` branch count. Give each
    platform arm its own small function.
  - **`unsafe`**: each FFI function carries `#[expect(unsafe_code, reason = "FFI: <calls>")]` and a `// SAFETY:`
    comment per block, as `ralphy-proc-util/src/lib.rs` does. Every handle is closed once, by a `Drop` owner.
  - **Never act on a PID read from a list** (ADR-0088 D5): end and freeze go through the container.
  - **Every new test is seen red alone**: before the commit, apply one mutation to the production code, watch the new
    test fail, revert, and write `red: <file> <mutation> fails <test>` in the commit body.
  - **Subprocess tests use a Rust helper binary** (`src/bin/<name>_test_child.rs`), never a shell script; an
    integration test reaches it through `CARGO_BIN_EXE_<name>`.
  - **Plain English** in comments, commit messages, docs and the changelog; text a user reads (`--help` doc comments
    included) never cites an ADR or an issue number.
  - **Line endings:** write files with LF (the Write and Edit tools); never a bash heredoc for a script.
  - **Never stop a process by its name** (`taskkill /IM`, `pkill ralphy`, `Stop-Process -Name`): the operator's own
    ralphy daemon runs on this machine. Stop only a process you started, by its id.
  - **Never run `scripts/update-ralphy.ps1`**: it restarts the daemon and ends every console, the parent's too.
  - `target/` fills the disk: no `--release` build.
- Invariants: `ralphy-core` imports no vendor; the daemon imports no adapter crate; the OS calls made in a container's
  name live in `ralphy-proc-util` (ADR-0088 D11); no new crate; no `.unwrap()`/`.expect()` on a recoverable error;
  English only.
- Commit style: ONE commit per stage that includes BOTH the code changes AND
  the post-stage report file. The report is staged alongside code; there is
  no separate "report commit". A split commit before it, when a file passes a limit, is the one exception. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL` — the agent and model
  that wrote the stage, as the executor names itself (its own attribution
  rule wins); an executor that cannot name itself leaves the trailer out.
- Report content: do NOT include the stage's own commit SHA in the report
  body (impossible: the file is part of the commit). The parent emits the
  canonical stage->SHA mapping in the End-to-end summary table.
- Staging: only files the stage declares PLUS the stage's own
  `idle-consoles-789-a-stage-{N}-report.md`, by explicit path; never `git add -A`.
- Worktree setup: once per machine, before the first stage, `rustup target add x86_64-unknown-linux-gnu` (the Linux
  type check). Per worktree: none; any cargo command runs with `CARGO_TARGET_DIR` unset.
- Shared runtime: none — the tests bind `127.0.0.1:0` and use temporary directories; a job or a named event is named
  with the test's own process id.

## Hand-off prompt
One brief serves every stage. At launch the parent runs
`python3 -B docs/plans/_verify.py brief docs/plans/idle-consoles-789-a.md <N>` (plus
`--workdir` and the worktree path for an isolated stage). It writes the stage's
brief to `docs/plans/logs/` — this prompt with `{{N}}`, `{{TITLE}}` and
`{{ITEMS}}` filled, then the stage block, then the plan sections the stage works
under — and prints the one-line prompt the parent passes to the subagent.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of The process registry, one container per console (epic #789, phase A).
This brief is your whole hand-off, in one document: this prompt, then your stage
block (your authoritative spec), then the sections of the plan
C:/Dev/ralphy/docs/plans/idle-consoles-789-a.md you work under, copied when you were launched. The plan
file itself is the parent's; everything you need from it is below. Then read the
repo's agent instruction files for repo-wide rules, whichever exist:
`C:\Dev\ralphy/AGENTS.md`,
`C:\Dev\ralphy/CLAUDE.md`,
or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: feat/789-process-registry
Your working tree is `git rev-parse --show-toplevel` from where you start. When it
differs from the repo root above (or this prompt ends with a `Working directory:`
line), you are in an isolated worktree: that path replaces the repo root everywhere,
and you commit on the branch checked out there.
Platform: Windows 11  (Windows: use bash syntax, forward slashes; Python is the `uv` one in Global conventions)
Before any cargo command: `unset CARGO_TARGET_DIR`. Never stop a process by its name.
Read ADR-0088 whole, and the ADR-0083 amendments of 2026-11-15 and 2026-11-16, before you change code.

Status: every stage your block's `Depends on:` names, and their own prerequisites,
is integrated green at your starting `HEAD` (`none`: you build on the plan landing
commit). Other stages may be integrated or still running elsewhere: build only on what
your dependencies wrote. Prior work is in `git log --oneline` and
`git show --stat <sha>`, in `Critical files` below, and, for a specific surprise or
deviation, in `docs/plans/idle-consoles-789-a-stage-K-report.md`. Git is the source of truth.
Line-number hints in the plan may be stale; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Run your block's Order of operations; a step naming a procedure runs that recipe from
`Procedures` below on the input the step gives. Then every proof of its Checks and
every gate of `Global conventions` passes, and the commit step below closes the stage.
Authorization, scope, failure and return-to-parent: `Hand-off conventions` below.

Commit step: copy `docs/plans/_report-template.md` to
`docs/plans/idle-consoles-789-a-stage-{{N}}-report.md` and fill it (leave the `Commit:` slot as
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

**No versioned report:** Stage 0 must NOT write `idle-consoles-789-a-stage-0-report.md`
under `docs/plans/` — that would leave the working tree dirty and conflict
with `clean-required`. Baseline evidence goes to the gitignored logs dir;
the human-readable summary is returned to the parent.

1. Capture `git status` and the current HEAD SHA. Write them to
   `C:\Dev\ralphy/docs/plans/logs/idle-consoles-789-a-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-idle-consoles-789-a-pre"`; record stash ref in the log + parent summary.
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
Path: `docs/plans/reports/idle-consoles-789-a_reviewer_<seq>.md`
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
| `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md` | 1, 8 |
| `docs/research/console-job-spike-2026-12.md` (new) | 1 |
| `crates/ralphy-proc-util/Cargo.toml` | 2 |
| `crates/ralphy-proc-util/src/lib.rs` | 2 |
| `crates/ralphy-proc-util/src/container.rs`, `container/facts.rs` (new) | 2, 3 |
| `crates/ralphy-proc-util/src/container/job.rs`, `container/launcher_side.rs` (new) | 2 |
| `crates/ralphy-proc-util/src/container/cgroup.rs`, `container/group.rs`, `container/stat.rs` (new) | 3 |
| `crates/ralphy-pty/src/lib.rs`, `batch.rs` (new) | 4 |
| `crates/ralphy-cli/src/cli.rs` | 4, 7 |
| `crates/ralphy-cli/src/console_launcher.rs` (new), `ralphy-cli/src/daemon.rs` | 4 |
| `crates/ralphy-daemon/src/lib.rs` | 4, 5 |
| `crates/ralphy-daemon/src/routes.rs` | 4, 7 |
| `crates/ralphy-daemon/src/session.rs` | 4, 5 |
| `crates/ralphy-daemon/src/session/manager.rs` | 4, 5 |
| `crates/ralphy-daemon/src/session/containers.rs` (new) | 4 |
| `crates/ralphy-daemon/src/autostart.rs`, `autostart/tests.rs` | 4 |
| `crates/ralphy-daemon/src/process_registry.rs` and `process_registry/` (new) | 5, 6 |
| `crates/ralphy-daemon/src/process_registry/observers.rs` (new) | 6, 8 |
| `crates/ralphy-daemon/src/session/manager/pump.rs` | 5, 6 |
| `crates/ralphy-daemon/src/session/manager/agent_status.rs` | 6 |
| `crates/ralphy-daemon/src/routes/api_sessions.rs`, `assets/ui/globals-sessions.d.ts` | 5 |
| `crates/ralphy-daemon/src/routes/api_consoles.rs` (new) | 7 |
| `crates/ralphy-cli/src/console.rs` and `console/` (new) | 7, 8 |
| `crates/ralphy-cli/src/doctor.rs`, `doctor/probe.rs` | 7 |
| `crates/ralphy-daemon/src/routes/ws_command.rs`, `ws_command/survey_verbs.rs` (new) | 8 |
| `docs/ARCHITECTURE.md`, `changelog.d/789-process-registry.md` (new) | 8 |

## End-to-end verification (after final stage)
- Every stage's verify script at the final `HEAD`, then the final gates of `## Global conventions`.
- `cargo clippy --locked --target x86_64-unknown-linux-gnu -p ralphy-proc-util --all-targets -- -D warnings`.
- After the pull request is open: its CI runs the Linux suite (the cgroup and process-group code, the launcher's
  `exec`); a manual run of the release workflow on the branch (`gh workflow run release.yml --ref
  feat/789-process-registry`) runs macOS. The parent cannot run either; it lists them in its summary.
- Manual, by the operator, after `scripts/update-ralphy.ps1 -Yes` (it restarts the daemon and ends every console):
  1. open an agent console and a free console; `ralphy console list` shows both with mode `job`, and
     `ralphy console processes <id>` lists the agent and its children (an MCP server, a shell);
  2. close a console in the ADE: no process of its tree is left (Task Manager, or `ralphy console processes`);
  3. end the daemon by force (Task Manager): every console's tree ends with it;
  4. `ralphy daemon restart` typed inside a console restarts the daemon and the new daemon lives on (breakaway);
  5. on the WSL peer after `ralphy daemon install`: `ralphy doctor` says `cgroup`, and a closed console leaves no
     process; with the unit not written again it says `process-group`;
  6. `ralphy console survey on`, a day of normal use, then `ralphy console survey summary`: the numbers ADR-0083 D17
     asks for, recorded on #789 for the slice 1 plan.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Spike: a console tree in a Windows job | judgment | extended | opus | 11/11 | 934deb272 | green | `idle-consoles-789-a-stage-1-report.md` |
| 2 | proc-util: Windows job container and facts | critical | extended | opus | 18/18 | 8e84f6b95 | green | `idle-consoles-789-a-stage-2-report.md` |
| 3 | proc-util: cgroup leaf and process group | judgment | extended | opus | 17/17 | f61f9170f | green | `idle-consoles-789-a-stage-3-report.md` |
| 4 | Each console starts in its container | critical | extended | opus | 21/21 | 024adcb80 | green (attempt 2; split d1ec2910a) | `idle-consoles-789-a-stage-4-report.md` |
| 5 | Process registry and /api/sessions summary | judgment | extended | opus | 19/19 | 07067f173 | green (committed by parent) | `idle-consoles-789-a-stage-5-report.md` |
| 6 | Sampling observers and work-process kind | judgment | extended | opus | 14/14 | 7c2118f20 | green | `idle-consoles-789-a-stage-6-report.md` |
| 7 | console list, show, processes; doctor line | standard | standard | sonnet | 15/15 | f168a94be | green | `idle-consoles-789-a-stage-7-report.md` |
| 8 | The observe-only survey | judgment | standard | opus | 18/18 | 2278b67c3 | green | `idle-consoles-789-a-stage-8-report.md` |

Reviewer: `pass-with-fixes` (`reports/idle-consoles-789-a_reviewer_001.md`). F1, the 30-day survey limit,
is pinned (27c370383). F2 (empty cgroup folders) and F3 (session lock held while totals are read) are open
for a human. Fixes after the stages: da2955264 (lint, shared replies) and b103a2581 (a 4th `clippy::exit`
exception, accepted by the operator: the launcher passes on a 32-bit Windows exit code). Stages 4 to 8
touched files outside their lists; the parent accepted each and recorded it in this plan. End-to-end:
`gate --fast` ok, doctests ok, nextest 4942/4947; the 5 failures need a directory symlink (environment).
Stage 1's verify now fails 1/11 by design: Stage 8 accepted ADR-0088. Linux code was type-checked only and
macOS code was not compiled: the release workflow runs both. Tests built with `CARGO_PROFILE_DEV_DEBUG=0`.
Not pushed: the operator opens the pull request after phase P's.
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
## Stage 1 - Spike: a console tree in a Windows job, both means measured
**Tier:** judgment
**Effort:** extended
**Tier rationale:** measures two undocumented-behaviour designs and decides the Windows means every later stage builds;
a wrong measure costs the phase.
**Size:** ~24k tokens
**Depends on:** none
**Items:** #789, ADR-0088 D3
**Scope:** both Windows means are built as throwaway programs and measured against the five points of ADR-0088 D3;
the result and the choice are written down.

**Files:**
- `docs/research/console-job-spike-2026-12.md` (new)
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md`

**What changes in each file:**
- `docs/research/console-job-spike-2026-12.md` (new) - the method, the Windows build (`winver`), the numbers per
  point and per means, the completion-port count, the choice.
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md` - an amendment of the run's date, "D3, decided":
  the means chosen, the handshake, the measures in one paragraph, a link to the research note.

**Order of operations:**
1. Build a scratch cargo project under `target/spike-console-job/` (never committed; path dependencies on
   `ralphy-pty`, `windows-sys` 0.101 with the features it needs). Two programs:
   - **L (launcher):** a host makes a job (`KILL_ON_JOB_CLOSE | BREAKAWAY_OK`, a completion port), starts a launcher
     program in a PTY through `ralphy_pty::PtySession`, opens the launcher's process
     (`PROCESS_SET_QUOTA | PROCESS_TERMINATE`), assigns it, sets a named event. The launcher calls
     `SetConsoleCtrlHandler(None, TRUE)`, waits on the event (10 s), starts the agent with `std::process::Command`,
     waits, exits with its code.
   - **J (own spawn):** `CreatePseudoConsole` plus `CreateProcessW` with `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` and
     `PROC_THREAD_ATTRIBUTE_JOB_LIST`, no launcher.
2. Measure each means against ADR-0088 D3 (amendment 2026-11-16): (1) after the agent starts, no process but the host
   holds a handle to the job (the handle list of each member, e.g. with `handle.exe` if present, else by reasoning on
   what each process opened, stated as such); (2) a failed assignment ends the launch (make the assignment fail on
   purpose); (3) Ctrl+C written to the PTY (`\x03`) reaches the agent and the console lives; (4) the batch refusal
   still runs on the agent's command line (a `.cmd` agent with `R&D` as an argument); (5) the processes and the
   working set the means adds per console. Also: with 1 000 short children, how many completion-port messages the job
   loses (decides whether 60 s is the right resync period).
3. Write the research note, with one heading `### Point <k>` (k = 1 to 5) per point, each holding a line
   `Launcher: <result>` and a line `Own spawn: <result>`; then the ADR-0088 amendment. Choice rule: the launcher when it passes all five points.
   When the launcher fails a point, write `needs-replan` and the failing point in the stage report, commit the note,
   and return red: the parent halts phase A (stages 2 to 8 are written for the launcher).
4. Commit subject: `docs(research): measure the two Windows means of putting a console in a job`.

**Checks:**
- C1.1 — the research note records all five points for the launcher · Proof:
  `V.run_proof(NOTE_HAS_FIVE_LAUNCHER_POINTS, expect=[], check="C1.1")`
- C1.2 — the research note records the completion-port count for 1 000 children · Proof:
  `V.assert_grep_nonzero(r"1[ ,]?000 (short )?children", [NOTE])`
- C1.3 — ADR-0088 has the "D3, decided" amendment · Proof:
  `V.assert_grep_nonzero(r"^## Amendment \d{4}-\d{2}-\d{2} — D3, decided", [ADR88])`
- C1.4 — ADR-0088 still reads `Status: proposed` · Proof: `V.assert_grep_nonzero(r"^Status: proposed$", [ADR88])`
- C1.5 — nothing of the spike is committed outside the two documents · Proof:
  `V.assert_only_files_touched([NOTE, ADR88, REPORT], subject=SUBJECT)`
- C1.6 — the two documents pass markdownlint · Proof:
  `npx -y markdownlint-cli2@0.24.2 docs/research/console-job-spike-2026-12.md docs/adr/0088-*.md`

Verify script: docs/plans/idle-consoles-789-a-verify-stage-1.py

**Manual verification (if any):** none — the operator reads the note in the pull request.
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - ralphy-proc-util: the Windows job container and the facts of one process
**Tier:** critical
**Effort:** extended
**Tier rationale:** new `unsafe` FFI (ADR-0072 D13) that ends process trees; a handle leak or a wrong flag leaves
processes running or ends the wrong ones.
**Size:** ~24k tokens
**Depends on:** Stage 1
**Items:** ADR-0088 D2, D4, D5, D6, D11
**Scope:** `ralphy_proc_util::container` gives the daemon a Windows job per console (create, assign, members, totals,
end, events), the launcher's side of the handshake, and the facts of one process.

**Files:**
- `crates/ralphy-proc-util/Cargo.toml`
- `crates/ralphy-proc-util/src/lib.rs`
- `crates/ralphy-proc-util/src/container.rs` (new)
- `crates/ralphy-proc-util/src/container/job.rs` (new)
- `crates/ralphy-proc-util/src/container/launcher_side.rs` (new)
- `crates/ralphy-proc-util/src/container/facts.rs` (new)
- `crates/ralphy-proc-util/src/bin/container_test_child.rs` (new)
- `crates/ralphy-proc-util/tests/job.rs` (new)

**What changes in each file:**
- `crates/ralphy-proc-util/Cargo.toml` - `windows-sys` features `Win32_System_JobObjects`,
  `Win32_System_ProcessStatus`, `Win32_System_IO`.
- `crates/ralphy-proc-util/src/lib.rs` - `pub mod container;` (one line; the file is at 492).
- `crates/ralphy-proc-util/src/container.rs` (new) - `ContainerMode { Job, Cgroup, ProcessGroup }` with `as_wire()`;
  `ProcessFacts { pid, created, exe, parent, memory, commit, cpu_ms }` and `Totals { cpu_ms, io_bytes, memory,
  commit }`, every fact an `Option` (unknown is `None`, never zero); `MemberEvent { Entered(u32), Left(u32), Empty }`.
- `crates/ralphy-proc-util/src/container/job.rs` (new) - `JobPort::new`, `JobPort::next(timeout) -> Option<(u64,
  MemberEvent)>`; `Job::create(&JobPort, key)` with `KILL_ON_JOB_CLOSE | BREAKAWAY_OK` (never the silent form);
  `assign(pid)`, `members()`, `totals()` (CPU and I/O from the job accounting; memory and commit summed from the
  members' facts), `end()`; `Drop` closes the handle, which ends the members. `ReadyEvent::create(name)`, `set()`.
- `crates/ralphy-proc-util/src/container/launcher_side.rs` (new) - `wait_ready(name, timeout) -> io::Result<()>` and
  `ignore_ctrl_c()`, for the launcher (Windows).
- `crates/ralphy-proc-util/src/container/facts.rs` (new) - `process_facts(pid)` on Windows: creation time and CPU
  (`GetProcessTimes`), executable (`QueryFullProcessImageNameW`), `PrivateUsage` as commit and `WorkingSetSize` as
  memory (`GetProcessMemoryInfo`); `parents(pids)` from one Toolhelp snapshot, filtered to `pids`. Other platforms
  return unknown facts until Stage 3.
- `crates/ralphy-proc-util/src/bin/container_test_child.rs` (new) - starts N grandchildren (an argument), prints
  `pid=<n>` for itself and each, then sleeps; `--leave-job` starts one with `CREATE_BREAKAWAY_FROM_JOB`.
- `crates/ralphy-proc-util/tests/job.rs` (new) - the proofs below, `#![cfg(windows)]`.

**Order of operations:**
1. Read ADR-0088 (D2, D4-D6, D11 and the 2026-11-16 amendment), the Stage 1 note, `src/lib.rs`, `src/pid.rs`,
   `src/detach.rs`.
2. Write `tests/job.rs` and the helper child; run them, see them fail (no module).
3. Implement `container.rs`, `job.rs`, `launcher_side.rs`, `facts.rs` until the proofs pass.
4. Commit subject: `feat(proc-util): a Windows job per console, and the facts of one process`.

**Checks:**
- C2.1 — a grandchild born after the assign is a member of the job · Proof:
  `ralphy-proc-util test a_job_holds_a_grandchild_born_after_the_assign`
- C2.2 — `Job::end` ends every member · Proof: `ralphy-proc-util test ending_a_job_ends_every_member`
- C2.3 — dropping the job (the last handle) ends every member · Proof:
  `ralphy-proc-util test dropping_the_job_ends_its_members`
- C2.4 — the port reports `Entered` and `Left` for a member, keyed by the job's key · Proof:
  `ralphy-proc-util test the_port_reports_a_member_that_enters_and_leaves`
- C2.5 — a child started with breakaway is not a member · Proof:
  `ralphy-proc-util test a_child_that_asks_for_breakaway_leaves_the_job`
- C2.6 — `process_facts` of this process gives a creation time, its executable and a commit above zero, and of an
  ended process gives every fact `None` · Proof: `ralphy-proc-util test process_facts_are_known_or_unknown`
- C2.7 — `wait_ready` returns once the event is set and fails after its timeout · Proof:
  `ralphy-proc-util test wait_ready_returns_on_the_event_and_fails_on_timeout`
- C2.8 — `ContainerMode::as_wire` gives `job`, `cgroup`, `process-group` · Proof:
  `ralphy-proc-util test container_modes_have_their_wire_words`
- C2.9 — `ralphy-proc-util` type-checks for Linux · Proof:
  `cargo clippy --locked --target x86_64-unknown-linux-gnu -p ralphy-proc-util --all-targets -- -D warnings`

Verify script: docs/plans/idle-consoles-789-a-verify-stage-2.py

**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - ralphy-proc-util: the cgroup leaf and the process-group container
**Tier:** judgment
**Effort:** extended
**Tier rationale:** code for platforms this machine cannot run; the cgroup step order and the stat parser must be
pure and tested on Windows, with only thin `cfg(unix)` calls left to CI.
**Size:** ~25k tokens
**Depends on:** Stage 2
**Items:** ADR-0088 D2, D5, D6, D12
**Scope:** `ralphy_proc_util::container` gives the Linux cgroup leaf and the process-group container, with their
members, totals and end, and the facts of a process on Linux.

**Files:**
- `crates/ralphy-proc-util/src/container.rs`
- `crates/ralphy-proc-util/src/container/cgroup.rs` (new)
- `crates/ralphy-proc-util/src/container/group.rs` (new)
- `crates/ralphy-proc-util/src/container/stat.rs` (new)
- `crates/ralphy-proc-util/src/container/facts.rs`
- `crates/ralphy-proc-util/tests/fixtures/proc_stat_*.txt` (new)

**What changes in each file:**
- `crates/ralphy-proc-util/src/container.rs` - the two new modules; the `Container` facade over the three kinds
  (`members`, `totals`, `end`, `mode`), its variants behind their `cfg`.
- `crates/ralphy-proc-util/src/container/cgroup.rs` (new, no `cfg`) - `unit_dir(proc_self_cgroup, sys_fs_cgroup)`;
  `prepare_steps(unit_dir, pid) -> Vec<Step>` in the fixed order of ADR-0088 D2 (amendment): make leaf `daemon`,
  write the daemon's PID to `daemon/cgroup.procs`, write `+memory +pids` to `cgroup.subtree_control`; `apply(steps)`;
  `Leaf::make(unit_dir, console_id)`, `members()` (`cgroup.procs`), `populated()` (`cgroup.events`), `totals()`
  (`cpu.stat` `usage_usec`, `memory.current`; I/O unknown), `end()` (write `1` to `cgroup.kill`), `remove()`;
  `enter(leaf_dir, pid)` for the launcher. A missing or unreadable file is unknown.
- `crates/ralphy-proc-util/src/container/group.rs` (new) - `ProcessGroup { leader }`; `members()` on Linux from
  `/proc/*/stat` through `stat.rs`, on macOS from `proc_listpids(PROC_PGRP_ONLY)`; `end()` with `killpg(SIGKILL)`;
  `become_subreaper()` (Linux `prctl(PR_SET_CHILD_SUBREAPER)`).
- `crates/ralphy-proc-util/src/container/stat.rs` (new, no `cfg`) - parse `/proc/<pid>/stat`: parent, group, start
  time, CPU ticks; the `comm` field may hold spaces and `)`.
- `crates/ralphy-proc-util/src/container/facts.rs` - the Linux arm of `process_facts` from `stat.rs`,
  `/proc/<pid>/status` (`VmRSS`) and `/proc/<pid>/exe`; macOS stays unknown.
- `crates/ralphy-proc-util/tests/fixtures/proc_stat_*.txt` (new) - stat lines, one with `comm` = `a b) c`.

**Order of operations:**
1. Read ADR-0088 D2 (amendment), D6 (amendment table), D12; `src/container*.rs` from Stage 2; `src/stop.rs`.
2. Write the tests (in `container/cgroup.rs` and `container/stat.rs` test modules, with `tempfile`); see them fail.
3. Implement until they pass; then the `cfg(unix)` arms, kept to the calls alone.
4. Commit subject: `feat(proc-util): the cgroup leaf and the process-group container`.

**Checks:**
- C3.1 — `prepare_steps` gives make-leaf, write-PID, write-controllers, in that order · Proof:
  `ralphy-proc-util test the_cgroup_steps_run_in_the_fixed_order`
- C3.2 — `apply` on a temporary unit directory leaves the daemon PID in `daemon/cgroup.procs` and `+memory +pids` in
  `cgroup.subtree_control` · Proof: `ralphy-proc-util test prepare_writes_the_pid_then_the_controllers`
- C3.3 — a leaf reads its CPU from `usage_usec` and its memory from `memory.current` · Proof:
  `ralphy-proc-util test a_leaf_reads_cpu_and_memory_from_its_files`
- C3.4 — a leaf with no `memory.current` reads memory as unknown, not zero · Proof:
  `ralphy-proc-util test a_missing_cgroup_file_reads_as_unknown`
- C3.5 — a step that fails stops `apply` with an error that names the file · Proof:
  `ralphy-proc-util test a_failed_cgroup_step_names_its_file`
- C3.6 — `Leaf::end` writes `1` to `cgroup.kill` · Proof: `ralphy-proc-util test ending_a_leaf_writes_cgroup_kill`
- C3.7 — the stat parser reads parent, group and start time when `comm` holds `) ` · Proof:
  `ralphy-proc-util test the_stat_parser_reads_a_comm_with_a_parenthesis`
- C3.8 — `unit_dir` turns a `0::/user.slice/.../ralphy.service` line into the unit's directory · Proof:
  `ralphy-proc-util test unit_dir_follows_the_self_cgroup_line`
- C3.9 — `ralphy-proc-util` type-checks for Linux · Proof:
  `V.run_gate(CLIPPY_LINUX, gate="C3.9-linux-clippy")`

Verify script: docs/plans/idle-consoles-789-a-verify-stage-3.py

**Manual verification (if any):** the Linux suite of the pull request's CI runs the `cfg(unix)` arms.
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - Each console starts inside its container and ends with it
**Tier:** critical
**Effort:** extended
**Tier rationale:** changes how every console starts and ends, on three platforms; a fault here leaves trees running
or refuses every console.
**Size:** ~58k tokens
**Depends on:** Stage 3
**Items:** ADR-0088 D2, D3, D5, D9
**Scope:** with a launcher configured, a console on Windows starts in its job through `ralphy console-launcher`, on
Linux in its cgroup leaf or process group, gets `RALPHY_CONSOLE_ID`, and closing it ends its container.

**Files:**
- `crates/ralphy-pty/src/lib.rs`
- `crates/ralphy-pty/src/batch.rs` (new)
- `crates/ralphy-cli/src/cli.rs`
- `crates/ralphy-cli/src/console_launcher.rs` (new)
- `crates/ralphy-cli/src/daemon.rs`
- `crates/ralphy-cli/src/bin/console_tree_test_child.rs` (new)
- `crates/ralphy-cli/tests/console_container.rs` (new)
- `crates/ralphy-daemon/src/lib.rs`
- `crates/ralphy-daemon/src/routes.rs`
- `crates/ralphy-daemon/src/session/containers.rs` (new)
- `crates/ralphy-daemon/src/session.rs`
- `crates/ralphy-daemon/src/session/manager.rs`
- `crates/ralphy-daemon/src/autostart.rs`
- `crates/ralphy-daemon/src/autostart/tests.rs`
- `crates/ralphy-cli/src/main.rs` (added by the parent after the first attempt)
- `crates/ralphy-daemon/src/serve.rs` (added by the parent after the first attempt)

**What changes in each file:**
- `crates/ralphy-cli/src/main.rs` - `mod console_launcher;` and the `run_command` arm of the `console-launcher`
  variant: the dispatch lives here, not in `cli.rs`.
- `crates/ralphy-daemon/src/serve.rs` - `serve` passes `DaemonConfig::console_launcher` to `build_router` as its own
  argument, outside `RouterDependencies` (that struct has no `Default`, and a new field would change a dozen test
  files). Rejected: a process-wide `OnceLock` — hidden global state that tests cannot see.
- `crates/ralphy-daemon/src/session/containers.rs` may carry a test-only hook (`#[cfg(test)]`, never in a release
  build) that makes `assign` fail, for C4.3.
- `crates/ralphy-pty/src/lib.rs` - split first (495 lines): the batch rules (`may_run_through_cmd`, `batch_refusal`,
  `is_quoted`, `cmd_hazard` and their tests) move to `batch.rs`; then `PtyCommand::through(launcher, launcher_args)`:
  the refusal runs on the inner program and arguments, and the PTY starts the launcher with its arguments, `--`, then
  the inner command.
- `crates/ralphy-pty/src/batch.rs` (new) - the moved batch rules.
- `crates/ralphy-cli/src/cli.rs` - the hidden `console-launcher` subcommand and its dispatch.
- `crates/ralphy-cli/src/console_launcher.rs` (new) - Windows: `ignore_ctrl_c` (a handler routine that returns TRUE,
  never `SetConsoleCtrlHandler(None, TRUE)`), `wait_ready(event, 10 s)`, start the
  command, wait, exit with its code; Linux with `--cgroup`: `enter(leaf, own pid)`, then `exec`; exit 125 with one
  line on stderr when it cannot enter its container.
- `crates/ralphy-cli/src/daemon.rs` - `DaemonConfig { console_launcher: Some(running_exe) }`.
- `crates/ralphy-cli/src/bin/console_tree_test_child.rs` (new) - prints `pid=` for itself and one grandchild and
  `console=<RALPHY_CONSOLE_ID>`, answers `\x03` with `got ctrl-c` and keeps running.
- `crates/ralphy-cli/tests/console_container.rs` (new) - the Windows proofs below, through the daemon's public
  `SessionManager` with `CARGO_BIN_EXE_ralphy` as the launcher.
- `crates/ralphy-daemon/src/lib.rs` - `DaemonConfig::console_launcher: Option<PathBuf>` (default `None`).
- `crates/ralphy-daemon/src/routes.rs` - pass the launcher from the dependencies to the session manager.
- `crates/ralphy-daemon/src/session/containers.rs` (new) - `Containers::detect(launcher)`: `job` on Windows; on Linux
  `cgroup` when the unit directory accepts the prepare steps, else `process-group` with `become_subreaper`, and one log
  line that names the mode and why; `process-group` on macOS. `Containers::for_console(id)` makes the container.
- `crates/ralphy-daemon/src/session.rs` - `Session` keeps its `Container`; a spawn with containers wraps the command
  in the launcher (Windows, Linux `cgroup`), assigns and sets the event only after the assignment succeeds (Windows),
  and when it fails ends the launcher at once through its process handle and closes the session;
  `close` ends the container, and keeps `kill_tree_by_pid` only for a session with no container.
- `crates/ralphy-daemon/src/session/manager.rs` - `with_launcher`; `spawn_attached_as` passes the containers and adds
  `RALPHY_CONSOLE_ID` to the spec's environment.
- `crates/ralphy-daemon/src/autostart.rs` - `Delegate=yes` in the systemd unit's `[Service]`.
- `crates/ralphy-daemon/src/autostart/tests.rs` - the unit test pins the line.

**Order of operations:**
1. Split `ralphy-pty/src/lib.rs` (commit `refactor(pty): move the batch rules to their own module`, no behaviour).
2. Read ADR-0088 D2, D3 (and Stage 1's amendment), D5, D9; `session.rs`, `session/manager.rs`, `child_env.rs`,
   `routes.rs` (`RouterDependencies`), `ralphy-cli/src/daemon.rs`, `cli.rs`.
3. Write the tests and the helper child; see them fail.
4. Implement, platform arms in their own small functions. `Session::spawn` keeps its signature: a session with no
   containers (the daemon's own tests, `console_launcher: None`) spawns as today.
5. Commit subject: `feat(daemon): each console starts inside its container and ends with it`.

**Checks:**
- C4.1 — closing a console ends its root and its grandchild · Proof:
  `ralphy-cli test closing_a_console_ends_its_whole_tree`
- C4.2 — the launcher starts the agent only after the event: an agent started without the event never prints its pid
  · Proof: `ralphy-cli test the_launcher_waits_for_the_assignment`
- C4.3 — a launch whose job assignment fails returns an error and leaves no process · Proof:
  `ralphy-cli test a_failed_assignment_starts_nothing`
- C4.4 — `\x03` written to the console reaches the agent and the console stays open · Proof:
  `ralphy-cli test ctrl_c_reaches_the_agent_and_the_console_lives`
- C4.5 — the child sees `RALPHY_CONSOLE_ID` equal to its session id · Proof:
  `ralphy-cli test a_console_child_sees_its_console_id`
- C4.6 — a `.cmd` agent with `R&D` as an argument is refused before any process starts · Proof:
  `ralphy-pty test a_wrapped_batch_command_is_refused_on_its_inner_line`
- C4.7 — the launcher with `--cgroup` writes its PID to the leaf's `cgroup.procs` before it runs the command · Proof:
  `ralphy-cli test the_launcher_enters_its_cgroup_leaf`
- C4.8 — the systemd unit has `Delegate=yes` in `[Service]` · Proof:
  `ralphy-daemon test systemd_unit_delegates_its_cgroup`
- C4.9 — `ralphy-pty/src/lib.rs` keeps `PtyCommand` and `PtySession` at their paths, and the batch tests pass in
  `batch.rs` · Proof: `ralphy-pty test batch_refusal_table`
- C4.10 — no file is over 500 lines or a Rust line over 100 characters · Proof:
  `cargo run -q -p xtask -- oversized --check`

Verify script: docs/plans/idle-consoles-789-a-verify-stage-4.py

**Manual verification (if any):** steps 1-5 of `## End-to-end verification`, after the phase.
<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - The daemon's process registry and its summary in /api/sessions
**Tier:** judgment
**Effort:** extended
**Tier rationale:** a new owner of a fact (ADR-0088 D1) with events, a resync and a wire block other daemons read;
the order of events and resync must not lose or invent a process.
**Size:** ~33k tokens
**Depends on:** Stage 4
**Items:** ADR-0088 D1, D4, D6, D8, D12
**Scope:** the daemon keeps one row per process of each console, from job events and a 60-second resync, and each
session row in `/api/sessions` carries a `processes` summary.

**Files:**
- `crates/ralphy-daemon/src/lib.rs`
- `crates/ralphy-daemon/src/process_registry.rs` (new)
- `crates/ralphy-daemon/src/process_registry/rows.rs` (new)
- `crates/ralphy-daemon/src/process_registry/events.rs` (new)
- `crates/ralphy-daemon/src/process_registry/tests.rs` (new)
- `crates/ralphy-daemon/src/session/manager.rs`
- `crates/ralphy-daemon/src/session/manager/pump.rs`
- `crates/ralphy-daemon/src/session.rs`
- `crates/ralphy-daemon/src/routes/api_sessions.rs`
- `crates/ralphy-daemon/assets/ui/globals-sessions.d.ts`
- `crates/ralphy-daemon/src/session/containers.rs` (added by the parent: `Kind::Job` holds `Arc<JobPort>`, and
  `pub(crate) fn job_port()` gives it to the event thread)
- `crates/ralphy-daemon/src/session/tests.rs`, `crates/ralphy-daemon/src/attention/tests.rs` (added by the parent:
  their `SessionInfo` literals gain `processes: None`)

**What changes in each file:**
- `crates/ralphy-daemon/src/lib.rs` - `mod process_registry;`.
- `crates/ralphy-daemon/src/process_registry.rs` (new) - `Registry`: `register(id, mode, &Container)`, `remove(id)`,
  `resync(id)` and `resync_all()`, `on_event(key, MemberEvent)`, `summary(id) -> ProcessSummary`; a difference
  between the events and a resync goes to the daemon log at `info`.
- `crates/ralphy-daemon/src/process_registry/rows.rs` (new) - `ProcessRow { pid, created, exe, parent, entered_at,
  left_at }`, keyed by (PID, creation time), never by PID alone; `ProcessSummary` (the One-way door shape).
- `crates/ralphy-daemon/src/process_registry/events.rs` (new) - one thread reads the `JobPort` and calls
  `on_event`; one tokio task runs `resync_all` every 60 s. Both end with the registry.
- `crates/ralphy-daemon/src/process_registry/tests.rs` (new) - the proofs below.
- `crates/ralphy-daemon/src/session/manager.rs` - the manager owns the registry; `spawn_attached_as` registers.
- `crates/ralphy-daemon/src/session/manager/pump.rs` - `retire` removes the console from the registry.
- `crates/ralphy-daemon/src/session.rs` - `SessionInfo.processes: Option<ProcessSummary>`, filled at list time as
  `agent_state` is.
- `crates/ralphy-daemon/src/routes/api_sessions.rs` - `HostedSessionInfo.processes`, `serde(default)`.
- `crates/ralphy-daemon/assets/ui/globals-sessions.d.ts` - the `ProcessSummary` type on `HostedSession`.

**Order of operations:**
1. Read ADR-0088 D1, D4, D6, D8, D12 and their amendments; `session/manager.rs`, `manager/pump.rs`,
   `routes/api_sessions.rs`.
2. Write the tests (rows over a fake container: the registry takes a small trait or a closure for `members`, so a test
   gives a list; the job itself is proved in Stage 2); see them fail.
3. Implement. A console with no container (the daemon's tests) has `processes: null`.
4. Commit subject: `feat(daemon): the process registry keeps each console's processes`.

**Checks:**
- C5.1 — a resync adds a row for a new member and sets `left_at` on a member that is gone · Proof:
  `ralphy-daemon test a_resync_enters_and_leaves_rows`
- C5.2 — two resyncs over the same members give the same rows · Proof:
  `ralphy-daemon test a_resync_twice_changes_nothing`
- C5.3 — a member that no event reported appears after the resync · Proof:
  `ralphy-daemon test a_member_the_events_missed_appears_at_the_resync`
- C5.4 — a summary with no sample has `memory`, `commit`, `cpu_ms` and `work` as `null` · Proof:
  `ralphy-daemon test a_fact_not_read_is_null_in_the_summary`
- C5.5 — a retired console has no entry in the registry · Proof:
  `ralphy-daemon test a_retired_console_leaves_the_registry`
- C5.6 — a hosted session row serializes its `processes` block, and a peer row without it parses as `None` · Proof:
  `ralphy-daemon test the_session_row_carries_the_processes_block`
- C5.7 — a PID reused by a new process makes a new row, not the old one · Proof:
  `ralphy-daemon test a_reused_pid_is_a_new_row`

Verify script: docs/plans/idle-consoles-789-a-verify-stage-5.py

**Manual verification (if any):** none
<!-- END STAGE 5 -->
---

<!-- BEGIN STAGE 6 -->
## Stage 6 - Sampling observers and the work-process kind
**Tier:** judgment
**Effort:** extended
**Tier rationale:** the work-process rule decides, later, which console may be deactivated; a wrong rule ends a dev
server or keeps every console busy.
**Size:** ~30k tokens
**Depends on:** Stage 5
**Items:** ADR-0088 D6, D7
**Scope:** samples run only while an observer asks; each process row has a kind (agent or work) from its creation time
and the console's turns; the summary gains memory, commit, CPU, the work count and the last activity.

**Files:**
- `crates/ralphy-daemon/src/process_registry.rs`
- `crates/ralphy-daemon/src/process_registry/observers.rs` (new)
- `crates/ralphy-daemon/src/process_registry/kind.rs` (new)
- `crates/ralphy-daemon/src/process_registry/tests.rs`
- `crates/ralphy-daemon/src/session/manager/agent_status.rs`
- `crates/ralphy-daemon/src/session/manager/pump.rs`
- `crates/ralphy-daemon/src/process_registry/rows.rs`, `crates/ralphy-daemon/src/session/manager.rs` (added by the
  parent: the sampled fields of a row; `ConsoleMembers` gives the registry totals and turns)

**What changes in each file:**
- `crates/ralphy-daemon/src/process_registry.rs` - `mod observers; mod kind;`; the summary reads the last sample.
- `crates/ralphy-daemon/src/process_registry/observers.rs` (new) - `Observers::acquire(Observer { every, metrics })
  -> ObserverGuard`; one sampler runs while the count is above zero, at the smallest interval, with the union of the
  metrics; `sample_once(id)` for a one-shot read. Two kinds this phase: container totals, and per-process facts.
- `crates/ralphy-daemon/src/process_registry/kind.rs` (new) - `kind(row, turns) -> Kind { Agent, Work }`: the root and
  the launcher are `Agent`; a process born outside every turn is `Agent`; born in a turn and alive after it ended is
  `Work`; an unknown creation time or no turn source is `Work`.
- `crates/ralphy-daemon/src/process_registry/tests.rs` - the proofs below (or a sibling `tests/` file when it passes
  400 lines).
- `crates/ralphy-daemon/src/session/manager/agent_status.rs` - keep the last 32 turns as `(start, Option<end>)` from
  the working transitions, and the time of the last input; read by the registry.
- `crates/ralphy-daemon/src/session/manager/pump.rs` - on a turn start or end, `resync(id)` (ADR-0088 D6 amendment).

**Order of operations:**
1. Read ADR-0088 D6 and D7 with their amendments; `agent_status.rs`, `process_registry*`, `manager/pump.rs`.
2. Write the tests; see them fail.
3. Implement. The last activity is the later of the last input and the last row that entered or left.
4. Commit subject: `feat(daemon): sampling observers and the work-process kind`.

**Checks:**
- C6.1 — the first observer starts the sampler and dropping the last guard stops it · Proof:
  `ralphy-daemon test the_first_observer_starts_sampling_and_the_last_stops_it`
- C6.2 — a process born in a turn and alive after it ended is `work` · Proof:
  `ralphy-daemon test a_process_left_running_after_its_turn_is_work`
- C6.3 — a process born outside every turn is `agent` · Proof:
  `ralphy-daemon test a_process_born_outside_a_turn_is_agent`
- C6.4 — with no turn source, a child is `work` and the root is `agent` · Proof:
  `ralphy-daemon test without_a_turn_source_a_child_is_work`
- C6.5 — the sampler runs at the smallest interval asked for · Proof:
  `ralphy-daemon test the_sampler_runs_at_the_smallest_interval`
- C6.6 — after a sample the summary has `memory`, `cpu_ms`, `work` and a `last_activity` no older than the last input
  · Proof: `ralphy-daemon test a_sample_fills_the_summary`

Verify script: docs/plans/idle-consoles-789-a-verify-stage-6.py

**Manual verification (if any):** none
<!-- END STAGE 6 -->
---

<!-- BEGIN STAGE 7 -->
## Stage 7 - ralphy console list, show and processes, and the doctor line
**Tier:** standard
**Effort:** standard
**Tier rationale:** a read-only route and CLI over the registry, following the existing CLI patterns
(`daemon/confirm.rs`, `--format json`).
**Size:** ~27k tokens
**Depends on:** Stage 6
**Items:** ADR-0088 D2, D9
**Scope:** `ralphy console list|show <console>|processes <console>` print this daemon's consoles from
`GET /api/consoles`, in text or JSON, and `ralphy doctor` names the container mode.

**Files:**
- `crates/ralphy-daemon/src/routes/api_consoles.rs` (new)
- `crates/ralphy-daemon/src/routes.rs`
- `crates/ralphy-cli/src/cli.rs`
- `crates/ralphy-cli/src/console.rs` (new)
- `crates/ralphy-cli/src/console/format.rs` (new)
- `crates/ralphy-cli/src/doctor.rs`
- `crates/ralphy-cli/src/doctor/probe.rs`
- `crates/ralphy-cli/src/doctor/tests.rs`
- `crates/ralphy-cli/src/doctor/tests_container_mode.rs`, `crates/ralphy-cli/src/main.rs`,
  `crates/ralphy-daemon/src/process_registry.rs`, `crates/ralphy-daemon/src/session/manager.rs` (added by the parent:
  the proof's sibling file, the `mod` line and dispatch arm, `rows(id)`, two accessors)

**What changes in each file:**
- `crates/ralphy-daemon/src/routes/api_consoles.rs` (new) - `GET /api/consoles` and `?id=<n>` (the One-way door
  shape); each request resyncs and reads one sample (`sample_once`) before it answers.
- `crates/ralphy-daemon/src/routes.rs` - merge `console_routes` in `area_routes`.
- `crates/ralphy-cli/src/cli.rs` - `Console(ConsoleArgs)` with `list`, `show`, `processes`.
- `crates/ralphy-cli/src/console.rs` (new) - the verbs; `<console>` is a session id or a console name; text tables;
  `--format json` prints the route's body; an unknown console exits 2 with one line.
- `crates/ralphy-cli/src/console/format.rs` (new) - the text tables (bytes as MB, the mode, the kind).
- `crates/ralphy-cli/src/doctor.rs` - a `container mode` line from `GET /api/consoles` (`unknown` when the daemon
  does not answer).
- `crates/ralphy-cli/src/doctor/probe.rs` - read the mode with `read_daemon_json`.
- `crates/ralphy-cli/src/doctor/tests.rs` - the line test (the file is at 485: add a sibling test file if needed).

**Order of operations:**
1. Read `ralphy-cli/src/daemon/confirm.rs` (`fetch_sessions`), `doctor.rs`, `doctor/probe.rs`, `cli.rs`.
2. Write the tests; see them fail. 3. Implement.
4. Commit subject: `feat(cli): ralphy console lists each console's processes`.

**Checks:**
- C7.1 — `GET /api/consoles` returns the daemon's mode and one row per live console · Proof:
  `ralphy-daemon test api_consoles_lists_the_mode_and_each_console`
- C7.2 — `GET /api/consoles?id=<n>` returns that console's process rows with a `kind` each · Proof:
  `ralphy-daemon test api_consoles_gives_the_rows_of_one_console`
- C7.3 — the text table of `list` shows id, name, agent, mode, processes and memory in MB · Proof:
  `ralphy-cli test the_console_list_table_shows_memory_in_mb`
- C7.4 — an unknown console exits with code 2 · Proof: `ralphy-cli test an_unknown_console_exits_two`
- C7.5 — `ralphy doctor` prints `container mode: job` from the daemon, and `unknown` when it does not answer · Proof:
  `ralphy-cli test doctor_names_the_container_mode`
- C7.6 — `ralphy console --help` cites no ADR · Proof: `V.assert_grep_zero(r"ADR-\d{4}", [CONSOLE_RS, FORMAT_RS])` and
  the output of `ralphy console --help` (cli.rs already cites ADRs in `//` comments)

Verify script: docs/plans/idle-consoles-789-a-verify-stage-7.py

**Manual verification (if any):** none
<!-- END STAGE 7 -->
---

<!-- BEGIN STAGE 8 -->
## Stage 8 - The observe-only survey: ralphy console survey
**Tier:** judgment
**Effort:** standard
**Tier rationale:** a persisted line format the slice 1 plan reads, a setting owned by the daemon, and the refusal of
an acting verb inside a console.
**Size:** ~35k tokens
**Depends on:** Stage 7
**Items:** ADR-0083 D17, ADR-0088 D9
**Scope:** while the operator turns it on, the daemon writes one survey line a minute per console;
`ralphy console survey summary` prints the numbers ADR-0083 D17 asks for; ADR-0088 becomes accepted.

**Files:**
- `crates/ralphy-daemon/src/process_registry/observers.rs`
- `crates/ralphy-daemon/src/process_registry/observers/survey.rs` (new)
- `crates/ralphy-daemon/src/routes/ws_command.rs`
- `crates/ralphy-daemon/src/routes/ws_command/survey_verbs.rs` (new)
- `crates/ralphy-cli/src/console.rs`
- `crates/ralphy-cli/src/console/survey.rs` (new)
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md`
- `docs/ARCHITECTURE.md`
- `changelog.d/789-process-registry.md` (new)
- Added by the parent (the two verbs in the dispatch tables and their wording, `resume` at daemon start, accessors):
  `assets/wording/daemon.json`, `crates/ralphy-daemon/src/dispatch/{argv,tests,verb}.rs`,
  `crates/ralphy-daemon/src/dispatch/verb/{all,class}.rs`, `crates/ralphy-daemon/src/process_registry.rs`,
  `crates/ralphy-daemon/src/routes.rs`, `crates/ralphy-daemon/src/session/manager.rs`, `crates/ralphy-daemon/src/wording.rs`

**What changes in each file:**
- `crates/ralphy-daemon/src/process_registry/observers.rs` - `mod survey;`; the survey holds a container-totals
  observer while it is on.
- `crates/ralphy-daemon/src/process_registry/observers/survey.rs` (new) - the setting `[consoles] survey` in
  `daemon.toml` (the `quota/setting.rs` pattern); the line writer (the One-way door shape) into
  `<store>/console-survey/` (owner-only directory); deletes files older than 30 days once a day.
- `crates/ralphy-daemon/src/routes/ws_command.rs` - `mod survey_verbs;` and its dispatch line (the file is at 494).
- `crates/ralphy-daemon/src/routes/ws_command/survey_verbs.rs` (new) - `consoles.survey` with `{"on": bool}`, and
  `consoles.survey.status`.
- `crates/ralphy-cli/src/console.rs` - `survey on|off|status|summary [--days N]`; `on` and `off` refused when
  `RALPHY_CONSOLE_ID` is set ("run this from your own terminal, not from inside a console").
- `crates/ralphy-cli/src/console/survey.rs` (new) - the summary: consoles seen per agent; median and 90th percentile of
  memory and commit; the share of console-minutes with a work process; idle periods of 1, 4 and 24 hours or more.
- `docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md` - `Status: accepted`.
- `docs/ARCHITECTURE.md` - the process-registry row of the fact index: built; the per-process detail of a peer's
  console and the push stay planned.
- `changelog.d/789-process-registry.md` (new) - `kind: feature`, topic `consoles`: "`ralphy console` lists each
  console's processes and memory, and a survey records them while it is on."

**Order of operations:**
1. Read ADR-0083 D17 and the 2026-11-16 list "Open before the build"; `routes/ws_command/quota_verbs.rs`,
   `quota/setting.rs`, `process_registry/observers.rs`, `ralphy-cli/src/console.rs`.
2. Write the tests; see them fail. 3. Implement.
4. Commit subject: `feat: the console survey records each console's processes and memory`.

**Checks:**
- C8.1 — turning the survey on acquires an observer and turning it off drops it · Proof:
  `ralphy-daemon test the_survey_holds_an_observer_while_on`
- C8.2 — a survey line has exactly the keys of the One-way door · Proof: `ralphy-daemon test a_survey_line_has_its_keys`
- C8.3 — a survey file older than 30 days is deleted and a newer one stays · Proof:
  `ralphy-daemon test old_survey_files_are_deleted`
- C8.4 — `ralphy console survey on` with `RALPHY_CONSOLE_ID` set is refused with exit code 2 · Proof:
  `ralphy-cli test the_survey_verbs_are_refused_inside_a_console`
- C8.5 — the verb refuses a payload whose `on` is not a boolean · Proof:
  `ralphy-daemon test the_survey_verb_wants_a_boolean`
- C8.6 — the summary of a fixture gives the median memory and the share with work processes · Proof:
  `ralphy-cli test the_survey_summary_of_a_fixture`
- C8.7 — ADR-0088 reads `Status: accepted` · Proof: `V.assert_grep_nonzero(r"^Status: accepted$", [ADR88])`
- C8.8 — the changelog fragment passes the check · Proof: `cargo run -q -p xtask -- changelog --check`

Verify script: docs/plans/idle-consoles-789-a-verify-stage-8.py

**Manual verification (if any):** step 6 of `## End-to-end verification`, after the phase.
<!-- END STAGE 8 -->
---
