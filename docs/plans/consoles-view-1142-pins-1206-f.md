# Lint gate: raise the pinned tools (#1206) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/consoles-view-1142-pins-1206-f.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/consoles-view-1142-pins-1206-f-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/consoles-view-1142-pins-1206-f.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/consoles-view-1142-pins-1206-f.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/consoles-view-1142-pins-1206-f-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/consoles-view-1142-pins-1206-f/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/consoles-view-1142-pins-1206-f.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/consoles-view-1142-pins-1206-f.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close consoles-view-1142-pins-1206-f with end-to-end summary`, so the tree ends clean.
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
- Worktree root: `C:/Dev/ralphy/worktrees/` — `/worktrees/` is already in `.gitignore`, so a tree
  there never dirties the main checkout.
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
- Reviewer: light  # CI workflow and checksum changes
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
`chore(plans): land consoles-view-1142-pins-1206-f staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase F of `consoles-view-1142-pins-1206.md`, issue #1206 (the weekly pin check of 2026-12-07). It is
independent of Phases A–E and starts from `main`. Prior art: Stage 7 of
`docs/plans/ade-fixes-and-lint-pins-1132-1137.md` and its research note.

Targets (from the issue): oxlint 1.96.0 → 1.97.0, typos 1.52.2 → 1.53.0, html-validate 11.24.0 →
11.27.0, stylelint 18.1.0 → 18.2.0 (each "newer: drift.py diff"), and oxfmt 0.81.0 → 0.82.0 and
shellcheck 0.11.0 → 0.12.0 ("newer major: research"). Every other tool stays.

Decisions taken without a gate:
- **Two stages.** The four minor raises land first; the two "research" raises land second, each with
  its release-note reading recorded in the research note. If shellcheck 0.12.0 reports a site in a
  tracked `.sh` file, the stage fixes the script when the fix is local and obvious; otherwise it stops
  (a STOP, not a disabled check). If oxfmt 0.82.0 reformats files, the delta is one pure-format commit.
- **typos.** A new finding is fixed in the file when it is a real misspelling; a false positive goes
  to the existing typos config with a comment. Either is listed in the report's Deviations.
- **Changelog.** `changelog.d/1206.md`, `kind: internal`, only if a stage touches the shipped surface
  (an oxfmt delta in `crates/*/src` or `assets/`); otherwise no fragment.

Merge order: this phase's pull request merges before Phase A's when both are ready, so the later
phases format with oxfmt 0.82.0; a phase branch that predates it reruns the oxfmt step in write mode.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C1.1–C1.4, C2.1–C2.2 (the ratchet and the gate run each new version).
- failure modes: C1.5, C2.3 (the full gate passes; a new finding is fixed or stops the stage).
- idempotency / retry: existing: the download recipes verify SHA-256, so a retry fetches the same bytes.
- authorization: not in scope — no credential is involved.
- concurrency / ordering: Stage 2 depends on Stage 1 (both edit `ci.yml` and `pins.txt`).
- data lifecycle: not in scope — nothing persisted.
- external-dependency failure: C1.6 (each artifact's checksum is recorded from the download).
- state transitions: not in scope — no state.
- observability: the research note records sources and rule-list diffs (C1.6, C2.4).

## One-way doors
- **New tool versions in CI** — every later pull request runs them. Reversible by one pin commit, but a
  formatter delta (oxfmt 0.82.0) touches many files at once. Rejected: skipping the "research" pair —
  the weekly check keeps the issue open until they move.

## Global conventions
- Stage gates: the full local gate `cargo run -q -p xtask -- gate` (a tool raise changes what every
  lint row runs, so `--fast` is not enough), plus the xtask pin ratchets as the proof run.
- Final gates: `cargo run -q -p xtask -- gate` once more on the last commit, and
  `cargo run -q -p xtask -- changelog --check`. The Linux and macOS runs are CI's.
- Known traps (each one cost a re-run before):
  - Every exact pin occurrence is found with `rg --hidden` over the repo minus `target/`, `.claude/`,
    `.ralphy/`, `docs/plans/`, `CHANGELOG.md` and `changelog.json`; the ratchet `tool_pins.rs` fails
    when CI, the gate and the record disagree.
  - A checksum is recomputed from the exact archive the existing download recipe fetches (the Linux
    release archive or npm tarball); never reuse the old digest, never change the recipe.
  - `docs/lint/scripts/drift.py diff <reader>` compares the old and new rule lists; a new rule is not
    turned on in this track, and no debt baseline changes.
  - A formatter delta is its own pure-format commit before the stage commit (docs/BUILDING.md); the
    stage's audit covers both commits.
  - The `oxfmt` step without `--check` writes the format. A CRLF working copy under `eol=lf` trips it.
  - oxlint over many files on Windows hits the 8191-character `cmd.exe` limit: pass a folder.
  - Judge a command by its exit code, never by `| tail`. Write scripts with the editor, not a heredoc.
  - Never stop a process by its name; never run `scripts/update-ralphy.ps1`. No workflow dispatch,
    push or release.
- Invariants: English; the issue's target versions only (no other tool is raised); no lint rule turned
  on or off; `--locked` on every cargo command in a workflow.
- Commit style: one commit per stage, holding the code and its report
  `consoles-view-1142-pins-1206-f-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer). The body carries one
  `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: `none`.
- Shared runtime: `none` — no proof binds a port or a file.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Lint gate: raise the pinned tools (#1206).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/consoles-view-1142-pins-1206-f.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `chore/1206-lint-pins` (the phase tree's branch, made by the program parent from `main`)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/consoles-view-1142-pins-1206-f-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/consoles-view-1142-pins-1206-f-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/consoles-view-1142-pins-1206-f-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-consoles-view-1142-pins-1206-f-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/consoles-view-1142-pins-1206-f_reviewer_<seq>.md`, `<seq>` from `001` per run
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
- `.github/workflows/ci.yml`, `crates/xtask/src/gate/steps.rs`, `crates/xtask/tests/ratchets/tool_pins.rs` — Stages 1, 2
- `docs/lint/gate.py`, `docs/lint/lint-transition.md`, `docs/lint/pins.txt`, `docs/plans/consoles-view-1142-pins-1206-f-tool-research.md` — Stages 1,
  2
- `_typos.toml` — Stages 1
- `.github/scripts/fetch-shellcheck.sh`, `crates/ralphy-daemon/assets/ui/*.ts` (format only), `changelog.d/1206.md` — Stages 2

## End-to-end verification (after final stage)
Run `python docs/lint/scripts/drift.py age` (or the command the weekly check uses) and confirm every tool
the issue lists reads `current`. CI on the pull request runs the Linux lint with the new pins.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | Raise oxlint, typos, html-validate and stylelint | judgment | extended | opus | 10/10 | e601c62a | green | `consoles-view-1142-pins-1206-f-stage-1-report.md` |
| 2 | Research and raise oxfmt and shellcheck | judgment | extended | opus | 8/8 | b5fc33cc | green | `consoles-view-1142-pins-1206-f-stage-2-report.md` |

Plan fix by the parent: 5d827d85 (every verify script: SUBJECT regex and nextest filter quoting). Final gate green at HEAD with shellcheck 0.12.0; `changelog --check` ok; `drift.py age` reads every tool `current`. Reviewer: pass-with-notes (`reports/consoles-view-1142-pins-1206-f_reviewer_001.md`). For a human: install shellcheck 0.12.0 on this machine (WinGet still has 0.11.0).

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Raise oxlint, typos, html-validate and stylelint
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Four tool raises with checksum and rule-list evidence; a new lint finding needs a fix-or-stop judgment.
<!-- STAGE 1: size -->
**Size:** ~34k tokens (`ci.yml`, `steps.rs`, `tool_pins.rs`, `gate.py`, `drift.py`, `BUILDING.md`, the prior research note).
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1206
<!-- STAGE 1: scope -->
**Scope:** CI, the local gate and the pin record run oxlint 1.97.0, typos 1.53.0, html-validate 11.27.0 and stylelint 18.2.0, and the full gate
  passes.
**Commit subject:** `chore(lint): raise oxlint, typos, html-validate and stylelint`

<!-- STAGE 1: files -->
**Files:**
- `.github/workflows/ci.yml` - the `*_VERSION` pins and their artifact SHA-256 lines.
- `crates/xtask/src/gate/steps.rs` - the `npx` package versions of the local gate.
- `crates/xtask/tests/ratchets/tool_pins.rs` - the expected pins.
- `docs/lint/gate.py` - the oxlint command, when its version moves.
- `docs/lint/lint-transition.md` - the oxlint command and the tool versions it quotes.
- `docs/lint/pins.txt` - the raised versions.
- `docs/plans/consoles-view-1142-pins-1206-f-tool-research.md` - the research note: sources, dates, checksums, rule-list diffs.
- `_typos.toml` - only for a typos false positive, with its reason (check the real config file name first).

<!-- STAGE 1: order -->
**Order of operations:**
1. Read `docs/BUILDING.md`, `ci.yml`, `steps.rs`, `tool_pins.rs`, `docs/lint/scripts/drift.py` and the prior research note
   `ade-fixes-and-lint-pins-1132-1137-tool-research.md`.
2. Confirm each target release exists; read its release notes; capture old and new rule lists and run `drift.py diff` for oxlint (and the readers that
   exist for the others).
3. Raise every pin occurrence; recompute each checksum from the archive the recipe fetches; update `pins.txt` for these four tools.
4. Run the full gate; fix or stop on each new finding as Context says.
5. Write the research note `docs/plans/consoles-view-1142-pins-1206-f-tool-research.md` (sources, date, digests, rule diffs).

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — The pin ratchet accepts oxlint 1.97.0 in CI, the gate and the record · Proof: `cargo nextest run -p xtask --locked -E 'test(/tool_pins/)'`
- C1.2 — `ci.yml` pins `TYPOS_VERSION: "1.53.0"` · Proof: `V.assert_grep_nonzero TYPOS_VERSION in ci.yml`
- C1.3 — `steps.rs` runs `html-validate@11.27.0` · Proof: `V.assert_grep_nonzero html-validate@11.27.0 in steps.rs`
- C1.4 — `steps.rs` runs `stylelint@18.2.0` · Proof: `V.assert_grep_nonzero stylelint@18.2.0 in steps.rs`
- C1.5 — The full local gate passes with the four new versions · Proof: `cargo run -q -p xtask -- gate`
- C1.6 — The research note records a SHA-256 for each new artifact the recipes fetch
  · Proof: `V.assert_grep_nonzero sha256 table in docs/plans/consoles-view-1142-pins-1206-f-tool-research.md`
Verify script: `docs/plans/consoles-view-1142-pins-1206-f-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Research and raise oxfmt and shellcheck
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Two releases the weekly check marks for research; a formatter delta and new shellcheck findings need judgment.
<!-- STAGE 2: size -->
**Size:** ~30k tokens (the Stage 1 files, `.github/scripts/fetch-shellcheck.sh`, the oxfmt and shellcheck release notes).
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1206
<!-- STAGE 2: scope -->
**Scope:** CI, the local gate and the pin record run oxfmt 0.82.0 and shellcheck 0.12.0, the record says as of the stage date, and the full gate
  passes.
**Commit subject:** `chore(lint): raise oxfmt and shellcheck`

<!-- STAGE 2: files -->
**Files:**
- `.github/workflows/ci.yml` - the `*_VERSION` pins and their artifact SHA-256 lines.
- `crates/xtask/src/gate/steps.rs` - the `npx` package versions of the local gate.
- `crates/xtask/tests/ratchets/tool_pins.rs` - the expected pins.
- `docs/lint/gate.py` - the oxlint command, when its version moves.
- `docs/lint/lint-transition.md` - the oxlint command and the tool versions it quotes.
- `docs/lint/pins.txt` - the raised versions.
- `docs/plans/consoles-view-1142-pins-1206-f-tool-research.md` - the research note: sources, dates, checksums, rule-list diffs.
- `.github/scripts/fetch-shellcheck.sh` - the version and checksum, if it holds them.
- `crates/ralphy-daemon/assets/ui/*.ts` - formatter-only changes from oxfmt 0.82.0, in their own pure-format commit (listed by path in the report).
- `changelog.d/1206.md` - only when the formatter commit touches the shipped surface; `kind: internal`.

<!-- STAGE 2: order -->
**Order of operations:**
1. Read the oxfmt 0.82.0 and shellcheck 0.12.0 release notes (primary sources) and record their breaking changes in the research note.
2. Raise both pins everywhere; recompute the checksums from the archives the recipes fetch.
3. Run the oxfmt step in write mode; commit any delta alone as `style: format with oxfmt 0.82.0`.
4. Run shellcheck over the tracked `.sh` files; fix a local, obvious finding, else STOP.
5. Set `pins.txt`'s `As of` to the stage date; run `drift.py age` and record the result.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — The pin ratchet accepts oxfmt 0.82.0 in CI, the gate and the record
  · Proof: `cargo nextest run -p xtask --locked -E 'test(/tool_pins|gate_mirrors/)'`
- C2.2 — `ci.yml` pins `SHELLCHECK_VERSION: "0.12.0"` · Proof: `V.assert_grep_nonzero SHELLCHECK_VERSION in ci.yml`
- C2.3 — The full local gate passes with oxfmt 0.82.0 and shellcheck 0.12.0 · Proof: `cargo run -q -p xtask -- gate (Stage 2 run)`
- C2.4 — The research note names the breaking changes of both releases with their source links
  · Proof: `V.assert_grep_nonzero oxfmt_v0.82.0 in docs/plans/consoles-view-1142-pins-1206-f-tool-research.md`
Verify script: `docs/plans/consoles-view-1142-pins-1206-f-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---
