# Consoles start on demand: Always on, one start queue, saved screens (epic #789, phase B) - Staged Execution Plan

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
   python3 -B docs/plans/_verify.py gate docs/plans/idle-consoles-789-b.md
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
   **Run log:** `docs/plans/logs/idle-consoles-789-b-run.md` is the parent's memory of the
   run. Append one line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/idle-consoles-789-b.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/idle-consoles-789-b.md <N>`, passed
     verbatim. The command writes the stage's brief (`## Hand-off prompt`
     filled, the stage block, the plan sections the stage works under) to
     `docs/plans/logs/idle-consoles-789-b-stage-<N>-brief.md` (a retry gets `-brief-2.md`, and
     so on: one record per attempt); the line tells the subagent to read it
     in one read
   - description: the stage title
   - `model` selected per Tier/Effort (see `## Executor adapter` mapping table)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/idle-consoles-789-b/stage-N` when you create it; whatever name the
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
   `docs(plans): close idle-consoles-789-b with end-to-end summary`, so the tree ends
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
- Reviewer: deep  # 8 stages, a persisted format (desk.toml, custody record), a process-ending
  start-up pass, a new stop route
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
1. `C:\Dev\ralphy/docs/plans/idle-consoles-789-b.md` — this plan file.
2. `C:\Dev\ralphy/docs/plans/_verify.py` — vendored verify primitives, written by
   `scaffold.py` (a missing or older copy is replaced; stage it even when the
   only change is the refresh). Stage scripts import it via
   `sys.path.insert(0, 'docs/plans'); from _verify import V`.
3. `C:\Dev\ralphy/docs/plans/_report-template.md` — scaffolded alongside the plan;
   subagents copy it as the starting structure for post-stage reports.
4. Every verify script this plan declares: `docs/plans/idle-consoles-789-b-verify-stage-<n>.py`, one per stage.
5. `C:\Dev\ralphy/.gitignore` with the narrowed/added rule from the pre-check above
   (plus the report-ignoring pattern when report-policy = `gitignored`).

Suggested subject:
`chore(plans): land idle-consoles-789-b staged plan + verify scripts`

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
**Why.** After a daemon start, today's page relaunches every free console when it loads, all at once, and every agent
console too when the per-browser setting "Relaunch agent consoles on load" is on; each open browser does it by itself
(on 2026-10-03 two pages that loaded 4 seconds apart started 8 shells for 4 records). ADR-0083 D10, D12 and D13 end
this: a per-console **Always on** kept by the daemon, one **start queue** in the daemon, and after a daemon start
nothing starts without a click, except an Always on console, which the daemon starts by itself. Each console comes
back as its last saved screen under a grey veil. This is the start-up part of #755; it needs no process registry,
so it runs beside phase A. Read ADR-0083 D6, D10, D12, D13 and the amendment that phase P added (the custody record
keeps the root in every mode) before any stage.

**What ships (one pull request, branch `feat/789-console-start`, from phase P's tip):**
- A gear in each console's title bar opens a menu with Restart (moved out of the title bar) and Always on (off by
  default, stored on the desk record, shared by every browser).
- Every console start waits in one start queue: at most two run at once, a click goes before the daemon's own starts.
- The **custody record** under the daemon's store lists each console with its root process; at start the daemon ends
  an orphaned tree whose root matches PID, creation time and executable, and logs it.
- `ralphy daemon stop` and `restart` ask the daemon to stop cleanly first; a clean stop (and SIGTERM on Unix) saves
  every console's screen before the trees end.
- After a daemon start the daemon starts each Always on console itself, once, with no page open. The page starts no
  console when it loads, and the setting "Relaunch agent consoles on load" is gone.
- A placeholder shows the console's saved screen, as text, under a grey veil; the hint says the session ended and a
  click starts a new one; while the start waits in the queue the hint says "Starting…".

**Decisions taken without a gate (recorded here, and in the final report):**
- **Two start priorities, not three.** D12 orders "clicked, then shown on a screen, then the rest". After this phase
  only a click (or a restart, which is a click) and the daemon's Always on starts use the queue, so the enum is
  `Clicked` and `Background`. A variant with no producer would be dead code; the shown-on-screen class comes with
  slice 1, when many consoles are reactivated at once.
- **A start ends at the console's first output, or after 15 s.** The permit is released then, so "two at the same
  time" means two consoles loading, not two process creations.
- **The custody record matches the root on Windows only in this phase.** The creation time of a Unix process is read
  by phase A's `/proc` parser; B does not copy it. On Unix the entry is dropped at start and nothing is ended: the
  PTY's hang-up ends the tree there. A follow-up after both phases merge can match on Unix too.
- **The saved screen is shown as text.** The daemon saves the emulator's snapshot (escape sequences) and serves its
  text (`Screen::text`), which the placeholder puts in a `<pre>` under the veil. A terminal in every placeholder costs
  more than a grey picture of the last screen needs.
- **Always on covers the consoles this daemon spawns.** A local console, and a WSL console that runs as `wsl.exe` here,
  start by themselves. A console relayed to a remote peer is not started by the home daemon (D10's "travels to a peer"
  needs the peer protocol, which this phase does not change); its gear shows Always on with a hint that says so.
- **The stop route** is `POST /api/daemon/stop`, behind the daemon's token, written to the audit log with who asked.
  A daemon stopped by a kill (a crash, Task Manager, the fallback after 10 s) saves nothing: its consoles come back as
  plain placeholders, as D6 says.
- **ADR-0083 stays proposed** (`docs/adr/TEMPLATE.md`: accepted when the code ships, and slices 1 to 3 are not built).

**Shared with phase A (separate branches; the second pull request to merge resolves):**
`crates/ralphy-daemon/src/session/manager.rs` (A adds the containers and the registry, B the queue and the custody
record), `session/manager/pump.rs`, `routes.rs`, `docs/ARCHITECTURE.md` (adjacent rows of the fact index).

**Out of scope.** Hibernation and the agent session id (#757), the veil's "click to continue" (an agent that resumes),
Deactivate, the process view, the peer messages for Always on, a placeholder screen for a relayed peer console, #756,
#758. Text a user reads never cites an ADR.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.2 (an `alwaysOn` that is not a boolean is refused like any unknown field shape); C8.2 (the screen
  route answers 404 for a record with no saved screen).
- failure modes: C4.3 (a process whose PID was reused is not touched); C5.4 (a stop route that is not answered falls
  back to today's kill after 10 s); C6.4 (an Always on record whose repo is gone is skipped and logged).
- idempotency / retry: C6.2 (a second start pass starts nothing); existing: `RecordClaim` joins a live session of the
  same record instead of spawning a second.
- authorization: existing: every `/api/` route is behind the daemon's token; C5.3 (the stop route writes an audit
  line with who asked).
- concurrency / ordering: C3.1 (never more than two starts at once); C3.2 (a click goes before a waiting background
  start); C3.3 (a permit returns at the first output or after 15 s).
- data lifecycle: C4.4 (the custody entry goes when the operator closes the console); C5.2 (a screen file is replaced
  at each clean stop); C8.3 (the screen file goes with its custody entry).
- external-dependency failure: C4.5 (a custody file that does not parse is set aside and logged, and the daemon
  starts).
- state transitions: C7.1 (a page load starts no console); C8.4 (the hint moves from "session ended" to "Starting…" on a
  click, and the veil goes when the session opens).
- observability: C4.2 (one log line per ended orphan, with PID and executable); C5.3 (the audit line of a stop).

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **`DeskRecord.always_on`** — shape: `alwaysOn = true` in `desk.toml` (camelCase like the rest of the record),
  `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`, the `locked` pattern; a desk change
  `{"op": "set", "type": "window", "fields": {"alwaysOn": true}}`. Forced: ADR-0083 D10 stores it on the desk record.
- **The custody record** — shape: `<store>/consoles/custody.json`, `{"version": 1, "consoles": [{"record": "<window
  record id>", "session": 12, "repo": "...", "agent": "...", "kind": "agent"|"console", "checkout": null,
  "environment": null, "root": {"pid": 4242, "created": 133790000000000000, "exe": "C:\\...\\node.exe"},
  "screen": false}]}`, written whole through `owner_only::write_owner_only` (a temporary file, then a rename) on spawn,
  on end and at a clean stop; a screen is `<store>/consoles/<record>.screen` beside it. Rejected: SQLite — Ralphy has
  no database of its own (ADR-0083 Considered options); one file per console — a start-up pass would list a folder
  whose half-written files it cannot tell from whole ones.
- **`POST /api/daemon/stop`** — shape: no body, `202` and then a clean stop; `ralphy daemon stop` and `restart` call
  it first and wait 10 s for the PID to end before the kill they do today. Rejected: a signal — Windows has no SIGTERM
  for a detached process.
- **`GET /api/sessions/screen?record=<id>`** — shape: `200` with `text/plain; charset=utf-8`, the saved screen's text;
  `404` when none. Rejected: the snapshot bytes — the page would need a terminal to read them.

## Alternatives considered
- The start queue in the page: rejected — each browser would keep its own queue, the case that started this work.
- The custody record and the screens in one stage: rejected — the record is a start-up pass that ends processes (a
  critical change); the screens need a clean stop path through the CLI and the server (another change, another risk).

## Global conventions
- Stage gates (each verify script runs its own, once, after the commit): `cargo fmt --all --check`;
  `cargo clippy --locked -p <changed crates> --all-targets --all-features -- -D warnings`;
  `cargo run -q -p xtask -- oversized --check`; `cargo run -q -p xtask -- complexity --check --base main`;
  an ADE stage runs `node --test crates/ralphy-daemon/ui-tests` and the `tsc`, `oxlint` and `oxfmt` commands of
  `crates/xtask/src/gate/steps.rs`, and `npx -y jscpd@5.4.3 --baseline-from-ref main --fail-on-new-clones 0 crates`.
  The changed crates' tests run in ONE `cargo nextest run --locked`, filtered to the stage's tests. Check the exit
  code, never a piped `tail`.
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
    characters per Rust or TypeScript line. Measured at plan time: `wb-console-spawn.ts` 497,
    `wb-console-terminal-link.ts` 497, `owner_only.rs` 496, `wb-settings.ts` 476, `wb-desk.test.mjs` 474,
    `wb-console-placeholder.ts` 468, `desk/tests.rs` 464, `wb-console-session.test.mjs` 463, `wb-desk.ts` 456,
    `wb-api.ts` 443, `wb-stage-chrome.ts` 430, `routes.rs` 425, `wb-console-session.ts` 412. A file past the limit is
    split first, in its own commit with no behaviour change (ADR-0022, ADR-0073 for an ADE module), and moved code
    keeps its public path. CSS and the browser tests under `tests/browser/` are not measured.
  - **Function complexity at most 10** (Rust cognitive, oxlint `complexity` in TypeScript).
  - **Every new test is seen red alone**: before the commit, apply one mutation to the production code, watch the new
    test fail, revert, and write `red: <file> <mutation> fails <test>` in the commit body.
  - **ADE:** new code is a `.ts` module; `import type` for a type; the markup holds bindings only (no HTML comment; an
    Alpine attribute is one member read or one call); a daemon reply is read through `apiFetch` (`wb-api.ts`), typed
    by route; no `any`, no cast, no `@ts-ignore`. HTML goes through `setMarkup` / `setSanitizedHtml` (`wb-html.ts`).
    A new component or color gets its entry in `docs/DESIGN-SYSTEM.md` first. Read
    `docs/WORKBENCH-BUILD-GUIDE.md` before an ADE change. A new `*.test.mjs` runs only when `ui-tests/index.mjs`
    imports it.
  - **UI text**: plain words, no tool jargon, never an ADR or issue number.
  - **Line endings:** write files with LF (the Write and Edit tools); never a bash heredoc for a script.
  - **Never stop a process by its name**: the operator's own ralphy daemon runs on this machine. A test that ends an
    orphan uses a helper child it started itself.
  - **Never run `scripts/update-ralphy.ps1`**: it restarts the daemon and ends every console, the parent's too.
  - `target/` fills the disk: no `--release` build.
- Invariants: the daemon imports no adapter crate; the public API of each crate keeps its paths; no
  `.unwrap()`/`.expect()` on a recoverable error; English only.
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
  `idle-consoles-789-b-stage-{N}-report.md`, by explicit path; never `git add -A`.
- Worktree setup: none — `ui-tests/package.json` has no dependencies, and `npx` fetches the pinned tools; any cargo
  command runs with `CARGO_TARGET_DIR` unset.
- Shared runtime: none — the router tests bind `127.0.0.1:0` and use temporary stores (`RALPHY_DAEMON_DIR` per test).

## Hand-off prompt
One brief serves every stage. At launch the parent runs
`python3 -B docs/plans/_verify.py brief docs/plans/idle-consoles-789-b.md <N>` (plus
`--workdir` and the worktree path for an isolated stage). It writes the stage's
brief to `docs/plans/logs/` — this prompt with `{{N}}`, `{{TITLE}}` and
`{{ITEMS}}` filled, then the stage block, then the plan sections the stage works
under — and prints the one-line prompt the parent passes to the subagent.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Consoles start on demand: Always on, one start queue, saved screens (epic #789, phase B).
This brief is your whole hand-off, in one document: this prompt, then your stage
block (your authoritative spec), then the sections of the plan
C:/Dev/ralphy/docs/plans/idle-consoles-789-b.md you work under, copied when you were launched. The plan
file itself is the parent's; everything you need from it is below. Then read the
repo's agent instruction files for repo-wide rules, whichever exist:
`C:\Dev\ralphy/AGENTS.md`,
`C:\Dev\ralphy/CLAUDE.md`,
or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: feat/789-console-start
Your working tree is `git rev-parse --show-toplevel` from where you start. When it
differs from the repo root above (or this prompt ends with a `Working directory:`
line), you are in an isolated worktree: that path replaces the repo root everywhere,
and you commit on the branch checked out there.
Platform: Windows 11  (Windows: use bash syntax, forward slashes; Python is the `uv` one in Global conventions)
Before any cargo command: `unset CARGO_TARGET_DIR`. Never stop a process by its name.
Read ADR-0083 D6, D10, D12, D13 and its last amendment (the custody record keeps the root) before you change code.

Status: every stage your block's `Depends on:` names, and their own prerequisites,
is integrated green at your starting `HEAD` (`none`: you build on the plan landing
commit). Other stages may be integrated or still running elsewhere: build only on what
your dependencies wrote. Prior work is in `git log --oneline` and
`git show --stat <sha>`, in `Critical files` below, and, for a specific surprise or
deviation, in `docs/plans/idle-consoles-789-b-stage-K-report.md`. Git is the source of truth.
Line-number hints in the plan may be stale; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Run your block's Order of operations; a step naming a procedure runs that recipe from
`Procedures` below on the input the step gives. Then every proof of its Checks and
every gate of `Global conventions` passes, and the commit step below closes the stage.
Authorization, scope, failure and return-to-parent: `Hand-off conventions` below.

Commit step: copy `docs/plans/_report-template.md` to
`docs/plans/idle-consoles-789-b-stage-{{N}}-report.md` and fill it (leave the `Commit:` slot as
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

**No versioned report:** Stage 0 must NOT write `idle-consoles-789-b-stage-0-report.md`
under `docs/plans/` — that would leave the working tree dirty and conflict
with `clean-required`. Baseline evidence goes to the gitignored logs dir;
the human-readable summary is returned to the parent.

1. Capture `git status` and the current HEAD SHA. Write them to
   `C:\Dev\ralphy/docs/plans/logs/idle-consoles-789-b-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-idle-consoles-789-b-pre"`; record stash ref in the log + parent summary.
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
Path: `docs/plans/reports/idle-consoles-789-b_reviewer_<seq>.md`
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
| `crates/ralphy-daemon/src/desk.rs`, `desk/apply.rs`, `desk/apply/changes.rs` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-desk-sync.ts`, `wb-desk-records.ts`, `ui-tests/fixtures/api-desk--apply-cases.json` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-stage-chrome.ts`, `wb-console-gear.ts` (new), `wb-console-spawn.ts` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-consoles-view-menu.ts`, `ui-tests/wb-stage-chrome.test.mjs` | 2 |
| `crates/ralphy-daemon/ui-tests/wb-console.test.mjs`, `wb-consoles-view-menu.test.mjs` | 2 |
| `crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs` | 2, 7 |
| `crates/ralphy-daemon/assets/ui/styles/06-consoles.css`, `docs/DESIGN-SYSTEM.md` | 2, 8 |
| `crates/ralphy-daemon/src/session/manager.rs` | 3, 4 |
| `crates/ralphy-daemon/src/session/manager/pump.rs` | 3, 4 |
| `crates/ralphy-daemon/src/session/manager/start_queue.rs` (new) | 3 |
| `crates/ralphy-daemon/src/routes/ws_session/agent_launch.rs`, `console_launch.rs`, `peer_console.rs` | 3, 6 |
| `crates/ralphy-daemon/src/session/manager/custody.rs` (new) | 4, 5 |
| `crates/ralphy-proc-util/src/pid.rs` | 4 |
| `crates/ralphy-daemon/src/routes.rs` | 5, 6 |
| `crates/ralphy-daemon/src/serve.rs`, `routes/api_daemon.rs` (new), `ralphy-cli/src/daemon/restart.rs`, `stop.rs` | 5 |
| `crates/ralphy-daemon/src/routes/ws_session.rs`, `ws_session/always_on.rs` (new) | 6 |
| `crates/ralphy-daemon/assets/ui/wb-desk-folds.ts`, `wb-desk-restore.ts`, `wb-settings.ts`, `wb-settings-dialog.ts` | 7 |
| `crates/ralphy-daemon/assets/ui/wb-client-view.ts`, `wb-console-session.ts` | 7 |
| `crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts` | 7, 8 |
| `crates/ralphy-daemon/src/tests/console_clicks.rs`, `tests/browser/desk/wb_desk_303.py` | 7 |
| `crates/ralphy-daemon/src/routes/api_sessions.rs`, `assets/ui/wb-api.ts`, `ui-tests/wb-console-veil.test.mjs` (new) | 8 |
| `docs/ARCHITECTURE.md`, `changelog.d/789-console-start.md` (new) | 8 |

## End-to-end verification (after final stage)
- Every stage's verify script at the final `HEAD`, then the final gates of `## Global conventions`.
- After the pull request is open: its CI runs the Linux suite; a manual run of the release workflow on the branch
  (`gh workflow run release.yml --ref feat/789-console-start`) runs macOS. The parent lists both in its summary.
- Manual, by the operator, after `scripts/update-ralphy.ps1 -Yes` (it restarts the daemon and ends every console):
  1. with ten consoles on the desk, `ralphy daemon restart`, then open two browsers: no console starts by itself
     except the Always on ones; each shows its last screen under the grey veil; a click starts it;
  2. click five placeholders at once: two start, the others say "Starting…" and follow, the first clicked first;
  3. mark a free console Always on in its gear menu, close every browser, `ralphy daemon restart`: the console runs
     before any page opens (`ralphy console list` after phase A, or the next page load shows it live), exactly once;
  4. the gear menu shows Restart and Always on; Restart is gone from the title bar; Always on stays after a daemon
     restart and shows in a second browser;
  5. Settings has no "Relaunch agent consoles on load";
  6. end the daemon by force (Task Manager) with consoles open, start it: the log names each orphan it ended, and the
     consoles come back as plain placeholders.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Always on on the desk record | standard | standard | sonnet | 18/18 | fa71ca3e9 | green (parent fix b56ba4615) | `idle-consoles-789-b-stage-1-report.md` |
| 2 | Console gear menu | standard | standard | sonnet | 19/19 | 09d7cb9a4 | green (parent jscpd fix) | `idle-consoles-789-b-stage-2-report.md` |
| 3 | One start queue | judgment | extended | opus | 14/14 | 1ad3caa9a | green (proofs rerun: OOM) | `idle-consoles-789-b-stage-3-report.md` |
| 4 | Custody record, orphans ended | critical | extended | opus | 14/14 | b73deb05a | green (parent fix 2d0e5d18d) | `idle-consoles-789-b-stage-4-report.md` |
| 5 | Clean stop saves screens | judgment | extended | opus | 14/14 | 0800844ac | green (split e1a31ed75) | `idle-consoles-789-b-stage-5-report.md` |
| 6 | Always on starts by itself | judgment | extended | opus | 13/13 | 87bcb3427 | green | `idle-consoles-789-b-stage-6-report.md` |
| 7 | Page starts no console on load | standard | extended | opus | 20/20 | 97ffe265b | green | `idle-consoles-789-b-stage-7-report.md` |
| 8 | Saved screen under a veil | standard | extended | opus | 23/23 | b1b856113 | green | `idle-consoles-789-b-stage-8-report.md` |

Reviewer: `pass-with-pending` (`reports/idle-consoles-789-b_reviewer_001.md`). F1 (a second daemon on the store
could end live consoles) is guarded by the custody writer, F4 fixed (967564ab3); F1's rest, F2 (no test of the
screen save at a clean stop) and F3 (custody entries never pruned) wait for a human. Parent fixes after the
stages: the custody end before the list removal, a custody record not written when empty (a test leaked
`consoles/` into the tree), the gear pins, and the end-to-end lint and ratchet round (809564555..febb21f85:
one spawn method for both launches, a bare 404, the helper child without `#[ignore]`, two non-JSON routes out
of the reply count; no baseline raised, free text 180 -> 178). Stages touched files outside their lists; the
parent accepted each and recorded it here. Known gaps, closed after the phase on this branch: a WSL free console is
started by Always on; a peer console's placeholder asks its peer for the saved screen; Always on is read from
the desk record; `DeskRestoreDeps` keeps only the reads it uses. F1's rest (a store lock), F2 (a test of the
clean-stop save) and F3 (ended entries pruned at start) are done too. End-to-end at the last HEAD: gate --fast ok, nextest 4914/4919 (5 symlink, environment),
doctests ok, changelog ok. Tests built with `CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_BUILD_JOBS=2`. Linux and macOS code was not run here. Not pushed.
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
## Stage 1 - Always on is a field of the desk record
**Tier:** standard
**Effort:** standard
**Tier rationale:** one field through an existing pattern (`locked`) on both sides of the desk sync; the shared apply
cases pin both copies.
**Size:** ~28k tokens
**Depends on:** none
**Items:** #755, ADR-0083 D10
**Scope:** a desk record carries `alwaysOn`, set through a desk change like `locked`, kept in `desk.toml`, and seen
the same by the daemon and the page.

**Files:**
- `crates/ralphy-daemon/src/desk.rs`
- `crates/ralphy-daemon/src/desk/apply.rs`
- `crates/ralphy-daemon/src/desk/apply/changes.rs`
- `crates/ralphy-daemon/src/desk/apply/tests.rs`
- `crates/ralphy-daemon/assets/ui/wb-desk-sync.ts`
- `crates/ralphy-daemon/assets/ui/wb-desk-records.ts`
- `crates/ralphy-daemon/ui-tests/fixtures/api-desk--apply-cases.json`
- `crates/ralphy-daemon/assets/ui/wb-types.d.ts` (added by the parent: the record's type)
- `crates/ralphy-daemon/src/desk/tests.rs` (added by the parent: a struct literal takes the new field)

**What changes in each file:**
- `crates/ralphy-daemon/src/desk.rs` - `DeskRecord::always_on`, the `locked` pattern.
- `crates/ralphy-daemon/src/desk/apply.rs` - `WindowFields` accepts `alwaysOn`.
- `crates/ralphy-daemon/src/desk/apply/changes.rs` - `merge_window` sets it.
- `crates/ralphy-daemon/src/desk/apply/tests.rs` - the daemon side's proofs (250 lines); `desk/tests.rs` is at 464
  lines and does not grow.
- `crates/ralphy-daemon/assets/ui/wb-desk-sync.ts` - `setWindowFields` copies `alwaysOn`.
- `crates/ralphy-daemon/assets/ui/wb-desk-records.ts` - the record shape has `alwaysOn`.
- `crates/ralphy-daemon/ui-tests/fixtures/api-desk--apply-cases.json` - two cases: set it true, set it false.

**Order of operations:**
1. Read `desk.rs` (`locked`, `done_mark`), `desk/apply.rs`, `desk/apply/changes.rs`, `wb-desk-sync.ts`,
   `wb-desk-records.ts`, and how the apply cases run on both sides (grep `api-desk--apply-cases`).
2. Add the two cases and the daemon tests; see them fail. 3. Implement.
4. Commit subject: `feat(desk): a console record keeps Always on`.

**Checks:**
- C1.1 — a desk change that sets `alwaysOn` true stores it and `desk.toml` holds `alwaysOn = true` · Proof:
  `ralphy-daemon test a_desk_change_sets_always_on`
- C1.2 — a record without `alwaysOn` writes no key (the default stays out of the file) · Proof:
  `ralphy-daemon test always_on_off_is_not_written`
- C1.3 — the shared apply cases, the two new ones included, pass on the daemon side · Proof:
  `ralphy-daemon test every_shared_case_gives_the_desk_the_browser_expects`
- C1.4 — the shared apply cases, the two new ones included, pass on the page side · Proof:
  `V.run_proof(UI_SYNC_TEST, expect=["every shared case gives the desk the daemon gives"], check="C1.4")`

Verify script: docs/plans/idle-consoles-789-b-verify-stage-1.py

**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The console gear menu holds Restart and Always on
**Tier:** standard
**Effort:** standard
**Tier rationale:** an ADE menu built from the existing dropdown component; the risk is the callers that press the old
Restart button.
**Size:** ~36k tokens
**Depends on:** Stage 1
**Items:** #755, ADR-0083 D10
**Scope:** a gear in the console title bar opens a menu with "Restart session" and an "Always on" switch; Restart is
no longer a title-bar button, and the Consoles view's Restart still works.

**Files:**
- `docs/DESIGN-SYSTEM.md`
- `docs/design-system/console-gear-menu.md` (new)
- `crates/ralphy-daemon/assets/ui/wb-stage-chrome.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-gear.ts` (new)
- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts`
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-menu.ts`
- `crates/ralphy-daemon/assets/ui/styles/06-consoles.css`
- `crates/ralphy-daemon/ui-tests/wb-stage-chrome.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-menu.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs`
- `crates/ralphy-daemon/assets/ui/wb-types.d.ts`, `wb-window-state.ts`, `wb-console-placeholder.ts` (added by the parent:
  the window's gear fields, their defaults, the placeholder's gear button)

**What changes in each file:**
- `docs/DESIGN-SYSTEM.md` and `docs/design-system/console-gear-menu.md` (new) - the entry first: the gear button
  (`bi-gear`), the menu (the dropdown component), its two items, and the hint of a relayed peer console.
- `crates/ralphy-daemon/assets/ui/wb-stage-chrome.ts` - the gear button in place of the Restart button; `buildChrome`
  returns `gearBtn`; hidden when `canLaunch === false`.
- `crates/ralphy-daemon/assets/ui/wb-console-gear.ts` (new) - the menu: Restart calls the restart the old button
  called; Always on writes the desk field through `setWin`; on a record relayed to a remote peer the switch is
  disabled with the hint "This console runs on another machine; it starts when you open it."
- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts` - wire the gear in place of the Restart click (the file is at
  497: the change must not grow it).
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-menu.ts` - its "Restart…" calls the restart function, not a click
  on `.session-restart`.
- `crates/ralphy-daemon/assets/ui/styles/06-consoles.css` - the gear button and the menu placement.
- `crates/ralphy-daemon/ui-tests/wb-stage-chrome.test.mjs` - the proofs below.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-menu.test.mjs`, `wb-console.test.mjs`,
  `wb-desk-restore.test.mjs` - their fakes name `gearBtn` instead of `restartBtn`.

**Order of operations:**
1. Read `docs/WORKBENCH-BUILD-GUIDE.md`, `docs/design-system/dropdown.md`, `checkbox-switch.md`, `wb-stage-chrome.ts`,
   `wb-console-title.ts` (`restartWin`), the Restart wiring in `wb-console-spawn.ts`, `wb-consoles-view-menu.ts`.
2. Write the design-system entry. 3. Write the tests; see them fail. 4. Implement.
5. Commit subject: `feat(ade): a console gear menu holds Restart and Always on`.

**Checks:**
- C2.1 — the title bar has a gear button and no `.session-restart` button · Proof:
  `V.run_proof(UI_CHROME_TEST, expect=["the title bar has a gear and no restart button"], check="C2.1")`
- C2.2 — the gear menu lists "Restart session" and an "Always on" switch that reflects the record · Proof:
  `V.run_proof(UI_CHROME_TEST, expect=["the gear menu lists restart and always on"], check="C2.2")`
- C2.3 — turning the switch on writes `alwaysOn: true` to the record · Proof:
  `V.run_proof(UI_CHROME_TEST, expect=["the always on switch writes the record"], check="C2.3")`
- C2.4 — the Consoles view's "Restart…" restarts the console · Proof:
  `V.run_proof(UI_VIEW_MENU_TEST, expect=["restart from the consoles view restarts the console"], check="C2.4")`
- C2.5 — the design system has the gear menu entry · Proof:
  `V.assert_grep_nonzero(r"console-gear-menu\.md", ["docs/DESIGN-SYSTEM.md"])`

Verify script: docs/plans/idle-consoles-789-b-verify-stage-2.py

**Manual verification (if any):** step 4 of `## End-to-end verification`, after the phase.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - One start queue in the daemon for every console start
**Tier:** judgment
**Effort:** extended
**Tier rationale:** an async ordering rule on every spawn path; a permit that is never returned blocks every later
console.
**Size:** ~20k tokens
**Depends on:** none
**Items:** #755, ADR-0083 D12
**Scope:** every console start waits in one queue of the session manager: at most two starts at once, a click before a
background start, and a start ends at the first output or after 15 s.

**Files:**
- `crates/ralphy-daemon/src/session/manager/start_queue.rs` (new)
- `crates/ralphy-daemon/src/session/manager.rs`
- `crates/ralphy-daemon/src/session/manager/pump.rs`
- `crates/ralphy-daemon/src/routes/ws_session/agent_launch.rs`
- `crates/ralphy-daemon/src/routes/ws_session/console_launch.rs`
- `crates/ralphy-daemon/src/routes/ws_session/peer_console.rs`

**What changes in each file:**
- `crates/ralphy-daemon/src/session/manager/start_queue.rs` (new) - `StartQueue` with `MAX_STARTS = 2`,
  `StartPriority { Clicked, Background }`, `admit(priority) -> StartPermit` (async; FIFO within one priority);
  dropping the permit lets the next start; its tests.
- `crates/ralphy-daemon/src/session/manager.rs` - the manager owns the queue; `admit` and a way to hand a permit to
  the new session (existing `pub` signatures keep).
- `crates/ralphy-daemon/src/session/manager/pump.rs` - the session drops its permit at the first output chunk, or
  15 s after the spawn.
- `crates/ralphy-daemon/src/routes/ws_session/agent_launch.rs`, `console_launch.rs`, `peer_console.rs` - each spawn
  waits for a `Clicked` permit before `spawn_attached*`.

**Order of operations:**
1. Read ADR-0083 D12; `session/manager.rs`, `manager/pump.rs`, the three launch files, `ws_session/join.rs`.
2. Write the queue tests (tokio, paused time); see them fail. 3. Implement and wire the three sites.
4. Commit subject: `feat(daemon): every console start waits in one start queue`.

**Checks:**
- C3.1 — with five waiting starts, never more than two hold a permit at once · Proof:
  `ralphy-daemon test the_start_queue_runs_two_at_most`
- C3.2 — a `Clicked` start that arrives after two `Background` starts are waiting goes first · Proof:
  `ralphy-daemon test a_click_goes_before_a_waiting_background_start`
- C3.3 — a session returns its permit at its first output, and one with no output after 15 s · Proof:
  `ralphy-daemon test a_start_ends_at_the_first_output_or_after_15_seconds`
- C3.4 — each of the three launch files waits on the queue before it spawns · Proof:
  `V.run_proof(GREP_ADMIT_IN_THREE_SITES, expect=[], check="C3.4")`

Verify script: docs/plans/idle-consoles-789-b-verify-stage-3.py

**Manual verification (if any):** step 2 of `## End-to-end verification`, after the phase.
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The custody record, and orphans ended at daemon start
**Tier:** critical
**Effort:** extended
**Tier rationale:** a start-up pass that ends processes; a wrong match ends a program that reused a PID.
**Size:** ~25k tokens
**Depends on:** Stage 3
**Items:** #755, ADR-0083 D6 (and its last amendment)
**Scope:** the daemon writes the custody record on each console's spawn and end, and at start ends an orphaned tree
whose root matches PID, creation time and executable, with one log line each.

**Files:**
- `crates/ralphy-daemon/src/session/manager/custody.rs` (new)
- `crates/ralphy-daemon/src/session/manager.rs`
- `crates/ralphy-daemon/src/session/manager/pump.rs`
- `crates/ralphy-proc-util/src/pid.rs`

**What changes in each file:**
- `crates/ralphy-daemon/src/session/manager/custody.rs` (new) - `Custody { path }`: load (a file that does not parse
  is renamed to `custody.json.bad` and logged), `record_spawn`, `record_end`, `forget(record)`, `write` (through
  `owner_only::write_owner_only`), `end_orphans(entries, matcher)` with the matcher injected so a test gives the
  identities; its tests.
- `crates/ralphy-daemon/src/session/manager.rs` - the manager owns the custody record (beside `daemon-session-id`);
  `continuing` runs the start-up pass once; `spawn_attached_as` records the spawn; `close` forgets the entry.
- `crates/ralphy-daemon/src/session/manager/pump.rs` - `retire` records the end.
- `crates/ralphy-proc-util/src/pid.rs` - `process_created` becomes `pub` (Windows), so the daemon reads the root's
  creation time.

**Order of operations:**
1. Read ADR-0083 D6 and its amendments; `manager.rs`, `manager/pump.rs`, `manager/record.rs`, `owner_only.rs` (its
   `write_owner_only` only), `ralphy-proc-util/src/pid.rs`.
2. Write the tests; see them fail. The orphan test starts its own helper child (an existing test child bin of the
   daemon that sleeps; grep `src/bin/*_test_child.rs`) and ends it only through the pass.
3. Implement. On Unix the pass drops the entries and ends nothing (`## Context`).
4. Commit subject: `feat(daemon): the custody record ends orphaned consoles at daemon start`.

**Checks:**
- C4.1 — a spawn writes an entry with the root's PID, creation time and executable, and an end marks it ended · Proof:
  `ralphy-daemon test the_custody_record_follows_spawn_and_end`
- C4.2 — at start, a live process that matches all three values is ended and one log line names it · Proof:
  `ralphy-daemon test a_matching_orphan_is_ended_at_start`
- C4.3 — a live process with the same PID but another creation time is not touched · Proof:
  `ralphy-daemon test a_reused_pid_is_not_touched`
- C4.4 — closing a console by the operator removes its entry · Proof:
  `ralphy-daemon test closing_a_console_forgets_its_custody_entry`
- C4.5 — a custody file that does not parse is set aside and the manager starts · Proof:
  `ralphy-daemon test a_bad_custody_file_is_set_aside`

Verify script: docs/plans/idle-consoles-789-b-verify-stage-4.py

**Manual verification (if any):** step 6 of `## End-to-end verification`, after the phase.
<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - A clean daemon stop saves every console's screen
**Tier:** judgment
**Effort:** extended
**Tier rationale:** a new stop route used by the CLI's stop and restart, and an ordering at shutdown (save before the
trees end) across the server and the CLI.
**Size:** ~34k tokens
**Depends on:** Stage 4
**Items:** #755, ADR-0083 D6, D13
**Scope:** `ralphy daemon stop` and `restart` ask the daemon to stop cleanly; a clean stop (the route, Ctrl+C, the
update hand-over, SIGTERM on Unix) saves every console's screen into the custody record before the trees end.

**Files:**
- `crates/ralphy-daemon/src/session/manager/custody.rs`
- `crates/ralphy-daemon/src/serve.rs`
- `crates/ralphy-daemon/src/routes.rs`
- `crates/ralphy-daemon/src/routes/api_daemon.rs` (new)
- `crates/ralphy-cli/src/daemon/restart.rs`
- `crates/ralphy-cli/src/daemon/stop.rs`

**What changes in each file:**
- `crates/ralphy-daemon/src/session/manager/custody.rs` - `save_screens`: each live console's snapshot to
  `<record>.screen`, `screen: true` on its entry, one write of the record; `saved_screen_text(record)` renders a saved
  snapshot to text through a fresh `Screen` of the same size; a forgotten entry deletes its screen file.
- `crates/ralphy-daemon/src/serve.rs` - SIGTERM joins the shutdown signal on Unix; after the drain, the registered
  session manager saves the screens before `serve` returns.
- `crates/ralphy-daemon/src/routes.rs` - register the session manager for the shutdown save; merge the stop route.
- `crates/ralphy-daemon/src/routes/api_daemon.rs` (new) - `POST /api/daemon/stop`: an audit line with who asked, then
  `serve::request_stop()`, `202`.
- `crates/ralphy-cli/src/daemon/restart.rs` and `crates/ralphy-cli/src/daemon/stop.rs` - when no service manager owns
  the daemon, call the route first and wait 10 s for the PID to end; then the kill they do today.

**Order of operations:**
1. Read ADR-0083 D6 and D13; `serve.rs` (`spawn_shutdown_fanout`, `request_stop`), `routes.rs` (`build_router`),
   `session/screen.rs` (`snapshot`, `text`), `manager/kept.rs`, `ralphy-cli/src/daemon/restart.rs`, `stop.rs`.
2. Write the tests; see them fail. 3. Implement.
4. Commit subject: `feat(daemon): a clean stop saves every console's screen`.

**Checks:**
- C5.1 — `save_screens` writes one screen file per live console with a record and sets `screen: true` · Proof:
  `ralphy-daemon test save_screens_writes_each_console_screen`
- C5.2 — the text of a saved screen equals the screen's text at the save · Proof:
  `ralphy-daemon test a_saved_screen_reads_back_as_its_text`
- C5.3 — `POST /api/daemon/stop` answers 202, writes an audit line, and asks the server to stop · Proof:
  `ralphy-daemon test the_stop_route_asks_for_a_clean_stop`
- C5.4 — the CLI stop calls the route first and kills only after 10 s without an exit · Proof:
  `ralphy-cli test stop_asks_the_daemon_before_it_kills`
- C5.5 — a forgotten entry's screen file is deleted · Proof:
  `ralphy-daemon test forgetting_an_entry_deletes_its_screen`

Verify script: docs/plans/idle-consoles-789-b-verify-stage-5.py

**Manual verification (if any):** step 1 of `## End-to-end verification`, after the phase.
<!-- END STAGE 5 -->
---

<!-- BEGIN STAGE 6 -->
## Stage 6 - The daemon starts each Always on console by itself
**Tier:** judgment
**Effort:** extended
**Tier rationale:** a console started with no page and no socket: the launch logic must be reachable without a channel,
and must run exactly once.
**Size:** ~30k tokens
**Depends on:** Stage 1, Stage 3, Stage 5
**Items:** #755, ADR-0083 D10, D13
**Scope:** after a daemon start, each Always on record of this daemon's desk that has no live session is started
through the start queue (`Background`), with no page open, exactly once.

**Files:**
- `crates/ralphy-daemon/src/routes/ws_session/always_on.rs` (new)
- `crates/ralphy-daemon/src/routes/ws_session.rs`
- `crates/ralphy-daemon/src/routes/ws_session/agent_launch.rs`
- `crates/ralphy-daemon/src/routes/ws_session/console_launch.rs`
- `crates/ralphy-daemon/src/routes/ws_session/peer_console.rs`
- `crates/ralphy-daemon/src/routes.rs`

**What changes in each file:**
- `crates/ralphy-daemon/src/routes/ws_session/always_on.rs` (new) - `starts(desk, live) -> Vec<RecordId>` (pure: the
  local Always on records with no live session); `start_always_on(shared)`: for each, wait for a `Background` permit,
  start it, drop the attachment; a record whose repo is gone is skipped with one log line.
- `crates/ralphy-daemon/src/routes/ws_session.rs` - `mod always_on;`.
- `crates/ralphy-daemon/src/routes/ws_session/agent_launch.rs`, `console_launch.rs`, `peer_console.rs` - the launch of
  one record becomes a function a caller with no channel can call; the channel paths call it.
- `crates/ralphy-daemon/src/routes.rs` - spawn `start_always_on` once, after the router is built (not in a test router
  that builds no store).

**Order of operations:**
1. Read ADR-0083 D10, D13; the three launch files, `ws_session/upgrade.rs` (`Open::decide`), `desk.rs`, `desk/store.rs`.
2. Write the tests; see them fail. 3. Extract the launch of one record; then the start pass.
4. Commit subject: `feat(daemon): the daemon starts Always on consoles by itself`.

**Checks:**
- C6.1 — `starts` picks the local Always on records with no live session, and only them · Proof:
  `ralphy-daemon test the_start_pass_picks_local_always_on_records`
- C6.2 — running the start pass twice starts each record once · Proof:
  `ralphy-daemon test the_start_pass_starts_each_record_once`
- C6.3 — a router built over a desk with one Always on free console has that console live with no page attached ·
  Proof: `ralphy-daemon test an_always_on_console_runs_with_no_page`
- C6.4 — an Always on record whose repo is gone is skipped and the pass goes on · Proof:
  `ralphy-daemon test a_record_whose_repo_is_gone_is_skipped`

Verify script: docs/plans/idle-consoles-789-b-verify-stage-6.py

**Manual verification (if any):** step 3 of `## End-to-end verification`, after the phase.
<!-- END STAGE 6 -->
---

<!-- BEGIN STAGE 7 -->
## Stage 7 - The page starts no console on load, and the relaunch setting is gone
**Tier:** standard
**Effort:** extended
**Tier rationale:** a removal across many ADE modules and their tests; the risk is a start path left behind
(the placeholder's own automatic clicks).
**Size:** ~52k tokens
**Depends on:** Stage 2
**Items:** #755, ADR-0083 D13
**Scope:** loading the page starts no console: every record without a live session becomes a placeholder; the setting
"Relaunch agent consoles on load" and the placeholder's automatic relaunch of a free console are gone.

**Files:**
- `crates/ralphy-daemon/assets/ui/wb-desk-folds.ts`
- `crates/ralphy-daemon/assets/ui/wb-desk-restore.ts`
- `crates/ralphy-daemon/assets/ui/wb-settings.ts`
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.ts`
- `crates/ralphy-daemon/assets/ui/wb-client-view.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-session.ts`
- `crates/ralphy-daemon/ui-tests/wb-desk-folds.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-desk.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-client-view.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-settings-dialog.test.mjs`
- `crates/ralphy-daemon/ui-tests/wb-console-session.test.mjs`
- `crates/ralphy-daemon/src/tests/console_clicks.rs`
- `tests/browser/desk/wb_desk_303.py`

**What changes in each file:**
- `crates/ralphy-daemon/assets/ui/wb-desk-folds.ts` - `reconcileDesk` gives `placeholder` for every record without a
  live session; the `relaunchAgents` input goes.
- `crates/ralphy-daemon/assets/ui/wb-desk-restore.ts` - `relaunchesAgents` and the `relaunch` verdict path go.
- `crates/ralphy-daemon/assets/ui/wb-settings.ts`, `wb-settings-dialog.ts`, `wb-client-view.ts` - the
  `consoles.relaunch_on_load` setting and the `relaunch` view field go.
- `crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts` - `showPeerTurn` and `askHeld` no longer click Relaunch
  by themselves.
- `crates/ralphy-daemon/assets/ui/wb-console-session.ts` - `peerReturnDecision` and `heldReturnDecision` no longer
  answer "relaunch" for a free console.
- `crates/ralphy-daemon/ui-tests/wb-desk-folds.test.mjs` - the proofs below.
- `crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs`, `wb-desk.test.mjs`, `wb-client-view.test.mjs`,
  `wb-settings-dialog.test.mjs`, `wb-console-session.test.mjs` - their cases of the removed paths go or change.
- `crates/ralphy-daemon/src/tests/console_clicks.rs` - the pins of the setting become pins of its absence.
- `tests/browser/desk/wb_desk_303.py` - scenario 10 (the setting) goes.

**Order of operations:**
1. Read `docs/WORKBENCH-BUILD-GUIDE.md`; every file above; grep `relaunch` under `assets/ui` and `ui-tests` and place
   each hit (the placeholder's "Relaunch" button stays: it is the click).
2. Change the tests first; see the new ones fail. 3. Remove the paths.
4. Commit subject: `feat(ade): the page starts no console when it loads`.

**Checks:**
- C7.1 — `reconcileDesk` gives `placeholder` for a free console and an agent console with no live session · Proof:
  `V.run_proof(UI_FOLDS_TEST, expect=["a page load starts no console"], check="C7.1")`
- C7.2 — no ADE source names `relaunch_on_load` · Proof:
  `V.assert_grep_zero(r"relaunch_on_load|relaunchesAgents", ["crates/ralphy-daemon/assets/ui"])`
- C7.3 — a peer that comes back does not start a free console by itself · Proof:
  `V.run_proof(UI_SESSION_TEST, expect=["a returning peer starts no console by itself"], check="C7.3")`
- C7.4 — the built page no longer holds the setting key · Proof: `ralphy-daemon test the_relaunch_setting_is_gone`

Verify script: docs/plans/idle-consoles-789-b-verify-stage-7.py

**Manual verification (if any):** steps 1 and 5 of `## End-to-end verification`, after the phase.
<!-- END STAGE 7 -->
---

<!-- BEGIN STAGE 8 -->
## Stage 8 - A saved screen under a grey veil, and the Starting hint
**Tier:** standard
**Effort:** extended
**Tier rationale:** a route and an ADE layer with a new design token; the hint text must say what a click does.
**Size:** ~47k tokens
**Depends on:** Stage 2, Stage 5, Stage 7
**Items:** #755, ADR-0083 D8, D13
**Scope:** a placeholder shows its console's saved screen as text under a grey veil with the hint "The session ended.
Click to start a new one."; after a click the hint is "Starting…" until the session opens.

**Files:**
- `docs/DESIGN-SYSTEM.md`
- `docs/design-system/console-veil.md` (new)
- `crates/ralphy-daemon/assets/ui/styles/06-consoles.css`
- `crates/ralphy-daemon/src/routes/api_sessions.rs`
- `crates/ralphy-daemon/assets/ui/wb-api.ts`
- `crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts`
- `crates/ralphy-daemon/ui-tests/wb-console-veil.test.mjs` (new)
- `crates/ralphy-daemon/ui-tests/index.mjs`
- `docs/ARCHITECTURE.md`
- `changelog.d/789-console-start.md` (new)
- `wb-console-veil.ts` (new), `wb-console-spawn.ts`, `custody.rs`, `session/screen.rs`, `src/tests/families.rs` (added by
  the parent: the veil module, the session-open signal, the screen read, the dead-code marks, the family list)

**What changes in each file:**
- `docs/DESIGN-SYSTEM.md` and `docs/design-system/console-veil.md` (new) - the entry first: the veil color token
  (`--veil-bg`), the stronger veil of a session that cannot resume, the hint on hover, no cursor, no button.
- `crates/ralphy-daemon/assets/ui/styles/06-consoles.css` - the veil layer and the token.
- `crates/ralphy-daemon/src/routes/api_sessions.rs` - `GET /api/sessions/screen?record=<id>` (the One-way door).
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the route's type (text reply).
- `crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts` - fetch the screen, show it in a `<pre>` under the veil,
  the hints, "Starting…" from the click until `session-open` (split first if it passes 500 lines).
- `crates/ralphy-daemon/ui-tests/wb-console-veil.test.mjs` (new) and `ui-tests/index.mjs` - its import.
- `docs/ARCHITECTURE.md` - the ADR-0083 row of the fact index: the start queue and the custody record are built; the
  states and the blockers stay planned.
- `changelog.d/789-console-start.md` (new) - `kind: feature`, topic `consoles`: "Consoles come back as their last
  screen and start on a click; Always on starts a console by itself."

**Order of operations:**
1. Read `docs/WORKBENCH-BUILD-GUIDE.md`, `docs/DESIGN-SYSTEM.md` (tokens), `wb-console-placeholder.ts`,
   `routes/api_sessions.rs`, `wb-api.ts`, and `saved_screen_text` from Stage 5.
2. Add the veil token and its entry (`console-veil.md`), then the route test and the veil tests; see them fail.
3. Implement the route, then the placeholder.
4. Commit subject: `feat(ade): a console comes back as its last screen under a veil`.

**Checks:**
- C8.1 — the screen route returns the saved screen's text with `text/plain` · Proof:
  `ralphy-daemon test the_screen_route_returns_the_saved_text`
- C8.2 — the screen route answers 404 for a record with no saved screen · Proof:
  `ralphy-daemon test the_screen_route_answers_404_without_a_screen`
- C8.3 — the placeholder shows the text under the veil with the hint "The session ended. Click to start a new one." ·
  Proof: `V.run_proof(UI_VEIL_TEST, expect=["the placeholder shows the saved screen under the veil"], check="C8.3")`
- C8.4 — a click sets the hint to "Starting…" and `session-open` removes the veil · Proof:
  `V.run_proof(UI_VEIL_TEST, expect=["a click shows starting until the session opens"], check="C8.4")`
- C8.5 — the design system has the veil entry · Proof:
  `V.assert_grep_nonzero(r"console-veil\.md", ["docs/DESIGN-SYSTEM.md"])`
- C8.6 — the changelog fragment passes the check · Proof: `cargo run -q -p xtask -- changelog --check`

Verify script: docs/plans/idle-consoles-789-b-verify-stage-8.py

**Manual verification (if any):** steps 1 and 2 of `## End-to-end verification`, after the phase.
<!-- END STAGE 8 -->
---
