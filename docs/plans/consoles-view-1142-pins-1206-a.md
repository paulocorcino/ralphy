# Consoles view tracer: list the open project's consoles (#1144) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/consoles-view-1142-pins-1206-a.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/consoles-view-1142-pins-1206-a-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/consoles-view-1142-pins-1206-a.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/consoles-view-1142-pins-1206-a.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/consoles-view-1142-pins-1206-a-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/consoles-view-1142-pins-1206-a/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/consoles-view-1142-pins-1206-a.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/consoles-view-1142-pins-1206-a.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close consoles-view-1142-pins-1206-a with end-to-end summary`, so the tree ends clean.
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
- Reviewer: none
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
`chore(plans): land consoles-view-1142-pins-1206-a staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase A of the program `consoles-view-1142-pins-1206.md`: the tracer bullet of epic #1142, issue #1144.
The issue, the epic, `docs/design-system/consoles-view.md` and the ADR amendments of #1143 (PR #1149:
ADR-0040 amendment 7, ADR-0037, ADR-0072) were read on 2026-12-09.

In scope: a CONSOLES section in the Projects sidebar, above Files, that lists the consoles of the open
project (every worktree, plain and agent consoles, exited ones until closed), in the order they were
opened, with the window-title name, today's state dot, the worktree name outside `primary`, the empty
text, a fold the browser keeps, a scroll after about six rows, and double click / Enter that reveal the
console and focus its terminal. Every row shows `bi-terminal` in this phase.

Out of scope (later phases): marks (B, #1145), spinner/halo/time/waiting count (C, #1146), the `+`
button and the menu move (D, #1147), click/tap/context menu (E, #1148). The empty text already says
"+ opens one." although the `+` arrives in Phase D; #1144 asks for that text as written.

Decisions taken without a gate (recorded here, the human may overrule):
- **Where the rows come from.** The console list is the desk's windows, `WBConsole.list()` (it already
  carries `id`, `name`, `agent`, `repo`, `kind`, `running`), filtered to the open project's ref, and
  re-read on `workbench:consoles-changed` and `workbench:desk-restored` (and any other window event the
  stage finds the list needs, listed in its report). Each row joins its live session row of
  `$store.projects.liveSessions` by `record === window id` for `agent_state` and `checkout`. Reason:
  only the desk knows an exited console (its session row is gone), and the order the consoles were
  opened is the desk order. The state is not computed here: `WBProject.agentDotOf` reads it.
- **Exited.** A row is `exited` when its window is not running (`running === false`).
- **Fold key.** The fold is kept in `localStorage` under the key prefix the ADE already uses (grep
  `localStorage.setItem(`), read once at init.
- **CSS home.** The view's rules go in `styles/02-rail-sidebar.css` (the sidebar's sheet; CSS has no
  size cap). No new token.

Size note: the phase sums ~67k tokens of reading over two stages; it is staged because the reveal
needs the list first and each stage ships its own outcome.

Sharing: Phases B–E start from this phase's branch tip and edit the same view files; Phase F runs
beside it and may reformat TypeScript (see the program's merge order).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C1.1 (rows only for the open project's ref); a window with no repo (`~`) never shows.
- failure modes: C1.5 (exited console stays); a session list that failed to read keeps the desk rows
  with no dot — existing: `sessionsError()` in the projects store reports the read failure.
- idempotency / retry: existing: the list is re-derived from the desk and the session rows on every
  event, so a repeated event draws the same rows.
- authorization: existing: the page reads `/api/sessions` and the desk behind the login gate; the view
  adds no request.
- concurrency / ordering: C1.4 (a state change never reorders rows).
- data lifecycle: C1.7 (the fold survives a reload); nothing else is persisted.
- external-dependency failure: not in scope — the view calls no outside service.
- state transitions: C1.2 (project switch), C1.5 (running → exited), C2.1–C2.3 (reveal paths).
- observability: not in scope — no log line; the view shows only what the daemon already serves.

## One-way doors
- **Rows come from the desk windows joined to the session rows** — shape: `consoleRows({ windows,
  sessions, openRef })` in `wb-consoles-view-rows.ts`, pure, returning rows in desk order.
  Rejected: rows from `liveSessions` alone — cannot show an exited console, and loses the open order.
- **The fold key in `localStorage`** — a browser-side key a later build must keep reading.
  Rejected: a desk field — the fold is a per-browser view choice, not a desk fact.

## Global conventions
- Stage gates: `cargo run -q -p xtask -- gate --fast` (every lint row, the UI suite, the daemon's
  source pins) and the whole UI suite `node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`,
  which is also the proof run. A stage that edits Rust adds its crate's tests filtered to the touched
  test modules with `cargo nextest run -p ralphy-daemon --locked -E '<filter>'`.
- Final gates: `cargo run -q -p xtask -- gate --fast`, then the Windows suite
  `cargo nextest run --workspace --locked` and `cargo test --doc --workspace --locked`, then
  `cargo run -q -p xtask -- changelog --check` (AGENTS.md: the local run is the only Windows test
  before a merge; a pull request runs the Linux suite in CI).
- Known traps (each one cost a re-run before):
  - Size caps: a `.ts`, `.html` or `.mjs` file has at most 500 lines; a `.ts` line at most 100 characters.
    New behavior goes into new `wb-consoles-view*.ts` modules and new test files, never into
    `wb-stage-view.ts` (500 lines), `wb-projects-store.ts` (495) or `wb-files.ts` (493). A file the
    stage must grow past ~450 lines is split first, in its own commit that changes no behavior (ADR-0022).
  - Complexity: a production function scores at most 10 (oxlint `complexity`); split with guard
    clauses or a table of cases. No new `oxlint-disable` exception.
  - ADE markup is bindings only: no HTML comment, and each Alpine attribute is one member read or one
    call (ADR-0073). New code is `.ts`; a type is imported with `import type`. No `any`, no cast
    escape, no `@ts-ignore`. HTML goes through `wb-html.ts` (`setSanitizedSvg`, `setMarkup`).
  - A new `*.test.mjs` runs only when `crates/ralphy-daemon/ui-tests/index.mjs` imports it.
  - Every new test is seen red alone: apply one production mutation, see only the new test fail,
    revert, and write `red: <file> <mutation> fails <test>` in the commit body.
  - jscpd fails a pull request on a new duplicated block: merge one rule into one function; two rules
    that only look alike get `// jscpd:ignore-start` / `// jscpd:ignore-end` with the reason.
  - When the `oxfmt` gate step fails, its log's first command without `--check` writes the format.
    A working copy with CRLF under `eol=lf` trips oxfmt: `git rm --cached` + `git checkout` the file.
  - Write scripts and multi-line files with the editor tool, not a Bash heredoc (it mangles `\`).
  - Judge a command by its exit code, never by `| tail`: log to a file and print `$?`.
  - Text a user reads (UI text, log lines, `--help`, changelog) never cites an ADR or an issue number.
  - Browser checks (`tests/browser/`) run against a scratch store (`RALPHY_DAEMON_DIR` set to a temp
    dir by the script); in a worktree, unset `CARGO_TARGET_DIR` first. Run one at a time.
  - Never stop a process by its name (`ralphy` is the person's own daemon on this machine), and never
    run `scripts/update-ralphy.ps1`.
- Invariants: English in every file and commit; plain, literal sentences (ADR-0065 voice for UI text).
  Words from `CONTEXT.md` only (console, adapter, roster, worktree, agent state). The ADE keeps no list
  of vendors and computes no agent state: the state comes from `WBProject.agentDotOf` over the
  session rows of `$store.projects.liveSessions`; the roster comes from `$store.projects.roster`.
  The design spec is `docs/design-system/consoles-view.md`; no new color or spacing token.
  `ralphy-core` stays vendor-free; the public Rust API of each crate keeps its paths.
- Commit style: one commit per stage, holding the code and its report
  `consoles-view-1142-pins-1206-a-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer). The body carries one
  `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: `none` — the UI suite needs no `npm install`; cargo and node run from the checkout.
  In a worktree, unset `CARGO_TARGET_DIR` before a browser check.
- Shared runtime: a browser check starts its own scratch daemon with its own `RALPHY_DAEMON_DIR`; the
  parent runs at most one browser check at a time across phases. No other proof binds a port or a file.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Consoles view tracer: list the open project's consoles (#1144).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/consoles-view-1142-pins-1206-a.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1144-consoles-view` (the phase tree's branch, made by the program parent from `main`)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/consoles-view-1142-pins-1206-a-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/consoles-view-1142-pins-1206-a-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/consoles-view-1142-pins-1206-a-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-consoles-view-1142-pins-1206-a-pre"`; record stash ref in the log + parent summary.
   - integrate-existing: leave changes in place; list them in the log + parent summary.
   - abort-until-clean: abort the plan; user resolves manually.
3. Run every gate (build, lint, tests, etc.) on the resulting baseline.
   `run_gate()` already writes its own per-command log under `docs/plans/logs/`.
4. Red -> abort. Green, with the tree still clean (or matching the
   integrate-existing manifest) -> Stage 1.

## Critical files (cross-stage index)
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts` — Stages 1, 2
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html` — Stages 1, 2
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` — Stages 1, 2
- `crates/ralphy-daemon/ui-tests/index.mjs` — Stages 1, 2
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-rows.ts` — Stages 1
- `crates/ralphy-daemon/ui-tests/wb-consoles-view.test.mjs` — Stages 1
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-reveal.test.mjs` — Stages 2
- `crates/ralphy-daemon/assets/ui/index.html`, `crates/ralphy-daemon/assets/ui/main.ts`, `crates/ralphy-daemon/ui-tests/harness.mjs` — Stages 1
- `docs/DESIGN-SYSTEM.md`, `docs/design-system/consoles-view.md`, `changelog.d/1144.md` — Stages 1

## End-to-end verification (after final stage)
none — the Final gates and `verify-all` cover every check. The person's look at the sidebar on the
installed daemon is theirs to do after they run `scripts/update-ralphy.ps1`.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | List the open project's consoles above Files | standard | standard | sonnet | 13/13 | 8585e895 | green | `consoles-view-1142-pins-1206-a-stage-1-report.md` |
| 2 | Reveal a console on double click and Enter | standard | standard | sonnet | 9/9 | 5f5e1c4f | green | `consoles-view-1142-pins-1206-a-stage-2-report.md` |

Parent commits: 10cd1cdc (verify-script fix, picked from phase F), and a report rewrite that lists each Stage 1 consequence on its own line. Rulings: Stage 1 consequences accepted (`wb-client-view.ts` holds the one `localStorage` key; `families.rs` passed 500 lines, so the shell family moved to `tests/shell_modules.rs`, in the stage commit, not its own). Stage 2's C2.2 `red:` line was not run by the stage; the parent ran it (tabs.activate stubbed) and C2.2 fails. Final gates: `gate --fast` ok, nextest 4000/4000, doctests ok, `changelog --check` ok. Reviewer: none.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - List the open project's consoles above Files
<!-- STAGE 1: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A new Alpine component from existing parts; the one judgment (the row source) is decided in Context.
<!-- STAGE 1: size -->
**Size:** ~54k tokens (the spec, `wb-project.ts`, `wb-projects-store.ts`, `wb-console-feeds.ts`, `wb-attention.ts` and its test as prior art,
  `index.html`, `main.ts`, the sidebar CSS).
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1144
<!-- STAGE 1: scope -->
**Scope:** The Projects sidebar shows a CONSOLES section above Files that lists the open project's consoles in open order, with the empty text and a
  fold the browser keeps.
**Commit subject:** `feat(ade): list the open project's consoles above Files`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-rows.ts` - new, pure: `consoleRows()` (filter to the open ref, join session rows by record,
  worktree name outside `primary`, `exited`, desk order).
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts` - new Alpine component `wbConsolesView`: rows, head text `CONSOLES <count>`, fold, empty text;
  re-reads the desk list on the window events.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html` - new part: the section head, the rows (`bi-terminal`, name, dot, worktree, `exited`)
  and the empty text; bindings only.
- `crates/ralphy-daemon/assets/ui/index.html` - include the new part above `wb-files.part.html` inside `.projects-view`.
- `crates/ralphy-daemon/assets/ui/main.ts` - register `wbConsolesView`.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` - the section: about six rows (`--row-h`) then scroll; dim `exited`; worktree name in
  `--text-muted` at `--fs-2xs`.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view.test.mjs` - new Node UI harness tests for this stage's checks.
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file.
- `crates/ralphy-daemon/ui-tests/harness.mjs` - only if the harness must know the new component (as it knows `wbConsoleMenus`): one line; 471 of 500
  lines, no split.
- `docs/DESIGN-SYSTEM.md` - list the Consoles view in the component table, linking `design-system/consoles-view.md`.
- `docs/design-system/consoles-view.md` - Status line: the list is built; marks, states, `+` and gestures still to come.
- `changelog.d/1144.md` - new fragment, `kind: feature`, one line: the sidebar lists the consoles of the open project.

<!-- STAGE 1: order -->
**Order of operations:**
1. Read `docs/design-system/consoles-view.md`, `docs/TESTING.md`, `wb-attention.ts` and its test (the prior art of a list component driven through the
   harness), `WBConsole.list()` in `wb-console-feeds.ts`, `WBProject.agentDotOf`, and grep who sends `workbench:consoles-changed`.
2. Write the tests of C1.1–C1.7 in `crates/ralphy-daemon/ui-tests/wb-consoles-view.test.mjs` (they drive the component with a fake desk list and
   session rows, and read the rendered rows / head / empty text) and import it.
3. Write `wb-consoles-view-rows.ts`, then the component, the part, the CSS, the `main.ts` registration and the `index.html` include. Use
   `WBConsoleName.consoleLabel` for the name.
4. See each new test red alone under a mutation of the production code; note it for the commit body.
5. Update `DESIGN-SYSTEM.md`, the spec's Status line, and add the changelog fragment; run `cargo run -q -p xtask -- changelog --check`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — Only the open project's consoles show: of windows in two repos, the rows are exactly the open repo's
  · Proof: `node --test --test-name-pattern="consoles view lists only the open project" crates/ralphy-daemon/ui-tests`
- C1.2 — Switching the open project replaces the rows with the new project's consoles
  · Proof: `node --test --test-name-pattern="consoles view follows the open project" crates/ralphy-daemon/ui-tests`
- C1.3 — A console in worktree `feat-x` shows `feat-x`; a `primary` console shows no worktree name
  · Proof: `node --test --test-name-pattern="consoles view names the worktree outside primary" crates/ralphy-daemon/ui-tests`
- C1.4 — A state change from `working` to `waiting` leaves the row order unchanged (open order)
  · Proof: `node --test --test-name-pattern="consoles view keeps the open order" crates/ralphy-daemon/ui-tests`
- C1.5 — A window that is not running shows `exited` until the window is closed, then the row goes
  · Proof: `node --test --test-name-pattern="consoles view keeps an exited console" crates/ralphy-daemon/ui-tests`
- C1.6 — With no console the view shows exactly "No consoles in this project yet. + opens one." and the head reads `CONSOLES 0`
  · Proof: `node --test --test-name-pattern="consoles view says when the project has none" crates/ralphy-daemon/ui-tests`
- C1.7 — A click on the head folds the view, and a new component instance on the same storage starts folded
  · Proof: `node --test --test-name-pattern="consoles view keeps the fold" crates/ralphy-daemon/ui-tests`
Verify script: `docs/plans/consoles-view-1142-pins-1206-a-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none — the person may look at the sidebar after they run `scripts/update-ralphy.ps1`.
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Reveal a console on double click and Enter
<!-- STAGE 2: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Reuses `showConsoleWindow`; the only care is the focus after the tab is laid out.
<!-- STAGE 2: size -->
**Size:** ~15k tokens (`wb-console-place.ts`, `wb-consoles-tab-menus.ts` for `revealWindow`, the Stage 1 files, the spec's Gestures section).
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1144
<!-- STAGE 2: scope -->
**Scope:** A double click on a row, or Enter on the selected row, reveals the console on the canvas (Consoles tab, another tab, or its own tab) and
  focuses its terminal.
**Commit subject:** `feat(ade): reveal a console from the Consoles view`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts` - row selection (one selected row, arrow-free), `reveal(row)` through `showConsoleWindow`, then
  the terminal focus after layout.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html` - `@dblclick` and `@keydown.enter` bindings on a row; `tabindex` and the selected class.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` - the selected row's look from the existing row selection style.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-reveal.test.mjs` - new harness tests for C2.1–C2.4.
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file.

<!-- STAGE 2: order -->
**Order of operations:**
1. Read `showConsoleWindow` (`wb-console-place.ts`) and `revealWindow` in `wb-consoles-tab-menus.ts`; grep how a console window's terminal takes focus
   (`focus(` in `wb-console*.ts`) and reuse that function.
2. Write the tests of C2.1–C2.4 in `crates/ralphy-daemon/ui-tests/wb-consoles-view-reveal.test.mjs` and import it.
3. Add `select(row)`, `reveal(row)` and the bindings. Reveal = `showConsoleWindow(tabs, nextTick, row.id)`, then focus the window's terminal; a
   console in its own tab only activates that tab.
4. See each new test red alone; note the mutations.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — From the Consoles tab, a double click calls the reveal of that window id and focuses its terminal
  · Proof: `node --test --test-name-pattern="double click reveals the console" crates/ralphy-daemon/ui-tests`
- C2.2 — From a file tab, a double click activates the `consoles` tab first, then reveals
  · Proof: `node --test --test-name-pattern="reveal shows the Consoles tab first" crates/ralphy-daemon/ui-tests`
- C2.3 — A console that has its own tab: the reveal activates that tab and does not pan the stage
  · Proof: `node --test --test-name-pattern="reveal opens the console's own tab" crates/ralphy-daemon/ui-tests`
- C2.4 — Enter on the selected row does what a double click does; Enter with no row selected does nothing
  · Proof: `node --test --test-name-pattern="enter reveals the selected row" crates/ralphy-daemon/ui-tests`
Verify script: `docs/plans/consoles-view-1142-pins-1206-a-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---
