# Consoles view: the + opens the Consoles menu (#1147) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/consoles-view-1142-pins-1206-d.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/consoles-view-1142-pins-1206-d-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/consoles-view-1142-pins-1206-d.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/consoles-view-1142-pins-1206-d.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/consoles-view-1142-pins-1206-d-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/consoles-view-1142-pins-1206-d/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/consoles-view-1142-pins-1206-d.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/consoles-view-1142-pins-1206-d.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close consoles-view-1142-pins-1206-d with end-to-end summary`, so the tree ends clean.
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
`chore(plans): land consoles-view-1142-pins-1206-d staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase D of `consoles-view-1142-pins-1206.md`, issue #1147; it starts from Phase C's branch tip.
ADR-0037 (amended by #1143: the Consoles controls leave the canvas), ADR-0073 (Alpine components),
ADR-0087 (one command list for the keyboard) were read on 2026-12-09.

In scope: the `+` in the view's head opens the Consoles menu unchanged (rows, plain console, digits,
`Run…`), inside the viewport; the canvas toolbar loses the Consoles button; the hidden "Go to" menu is
removed; Alt+Shift+R and Alt+Shift+0–9 work from every sidebar view and with the sidebar closed.
Out of scope: any change to the menu's rows, to the Fence and Note menus, or to the split menu in a
console's title bar.

Decisions taken without a gate:
- **Split, not a second instance.** The New-console menu, its Run field, `consoleItems()` and the
  `consoles.row` / `consoles.run` commands move out of `wbConsoleMenus` into a new component
  `wbConsoleMenu` (`wb-console-menu.ts`), whose markup sits in the Consoles view's head. `wbConsoleMenus`
  keeps Fence and Note. Rejected: a second `x-data="wbConsoleMenus"` in the sidebar — it would bind
  the commands twice and carry Fence and Note it never shows. The menu's content and its handlers move
  unchanged (the issue forbids a change to the menu itself).
- **Shortcuts from another view (needs the person's eye).** From the Projects view with the sidebar
  open, Alt+Shift+<digit> opens that console at once and Alt+Shift+R opens the menu on its Run field,
  as today. With the sidebar closed or on another view, both open the Projects view, unfold the
  Consoles view, and open the menu at the `+` (R also focuses the Run field); the digit does not
  launch, so the operator sees the choice (user story 38). Alternative kept for the human: launch at
  once from every view as today. If the person prefers it, only `wb-console-menu.ts` changes.
- **Removed source pins follow.** `stage_plane.rs` pins the Go-to picker (#337) and `console_frame.rs`
  pins `toggleAgentMenu()` in the toolbar; the pins move to the new place (the `+` and
  `wbConsoleMenu`) and the #337 pin becomes a pin that the Go-to markup is gone.
- **Browser scripts.** The listed scripts that click the toolbar's Consoles button or read the Go-to
  menu get their selector changed to the view's `+`; no other edit. CI does not run them.

Sharing: Phase E starts from this phase's tip.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C1.1 (the menu rows are those of today, by digit).
- failure modes: existing: `sessionsError()` still shows in the moved menu.
- idempotency / retry: C2.3 (a second shortcut while the menu is open does not close it).
- authorization: not in scope — no request is added.
- concurrency / ordering: existing: `workbench:menus-close` keeps one dropdown open at a time.
- data lifecycle: not in scope — nothing persisted.
- external-dependency failure: not in scope — no outside call.
- state transitions: C2.1–C2.2 (sidebar closed / other view → Projects view with the menu).
- observability: not in scope — no log line.

## One-way doors
- **The canvas toolbar loses the Consoles button and the Go-to menu** — the operator's muscle memory
  moves to the sidebar's `+`. Forced by ADR-0037 as amended in #1143.
- **Shortcut from another view opens the menu instead of launching** — a behavior an operator learns.
  Rejected for now: launch at once (kept as the human's alternative in Context).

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
  `consoles-view-1142-pins-1206-d-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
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
You are executing Stage {{N}} of Consoles view: the + opens the Consoles menu (#1147).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/consoles-view-1142-pins-1206-d.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1147-console-menu-plus` (the phase tree's branch, made from Phase C's tip)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/consoles-view-1142-pins-1206-d-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/consoles-view-1142-pins-1206-d-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/consoles-view-1142-pins-1206-d-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-consoles-view-1142-pins-1206-d-pre"`; record stash ref in the log + parent summary.
   - integrate-existing: leave changes in place; list them in the log + parent summary.
   - abort-until-clean: abort the plan; user resolves manually.
3. Run every gate (build, lint, tests, etc.) on the resulting baseline.
   `run_gate()` already writes its own per-command log under `docs/plans/logs/`.
4. Red -> abort. Green, with the tree still clean (or matching the
   integrate-existing manifest) -> Stage 1.

## Critical files (cross-stage index)
- `crates/ralphy-daemon/assets/ui/wb-console-menu.ts`, `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`, `crates/ralphy-daemon/ui-tests/index.mjs`
  — Stages 1, 2
- `crates/ralphy-daemon/assets/ui/wb-consoles-tab-menus.ts`, `crates/ralphy-daemon/assets/ui/wb-consoles-tab-menus.part.html`,
  `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`, `crates/ralphy-daemon/ui-tests/wb-console-menu.test.mjs`,
  `crates/ralphy-daemon/ui-tests/harness.mjs`, `crates/ralphy-daemon/assets/ui/main.ts` — Stages 1
- `crates/ralphy-daemon/ui-tests/wb-consoles-tab-menus.test.mjs`, `crates/ralphy-daemon/ui-tests/wb-consoles-tab.test.mjs`,
  `crates/ralphy-daemon/ui-tests/wb-console-tabs-place.test.mjs` — Stages 1
- `crates/ralphy-daemon/src/tests/stage_plane.rs`, `crates/ralphy-daemon/src/tests/console_frame.rs` (and three conditional pins) — Stages 1
- the 15 browser scripts listed in Stage 1 — Stages 1
- `crates/ralphy-daemon/ui-tests/wb-console-menu-keys.test.mjs`, `docs/DESIGN-SYSTEM.md`, `docs/design-system/consoles-view.md`, `changelog.d/1147.md`
  — Stages 2

## End-to-end verification (after final stage)
Manual smoke for the person (not an agent): run `tests/browser/agents/wb_agents_304.py` once with its new
selector to confirm the moved menu in a real browser. Everything else: the Final gates and `verify-all`.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | Move the Consoles menu to the view's + button | judgment | extended | opus | 11/11 | 79e77bbe | green | `consoles-view-1142-pins-1206-d-stage-1-report.md` |
| 2 | Open the Projects view and the menu from every view | standard | standard | sonnet | 9/9 | 7eab59fc | green | `consoles-view-1142-pins-1206-d-stage-2-report.md` |

Stage 1 first returned a STOP (grep hits outside Files). Parent ruling: `tests/browser/fence/wb_fence_343.py` joined Files; `wb_fence_346.py` allowed as a consequence. Four browser scripts needed more than a selector, because the Go-to menu they read is gone (`wb_agent_state`, `wb_silent_console`, `wb_console_names_479`, `wb_toolbar_menu_phone`); none was run (CI does not run them). For the person: the shortcut decision in Context (a digit from another view opens the menu, not the console), and one run of the changed browser scripts. Final gates: `gate --fast` ok, nextest 4002/4002, doctests ok, `changelog --check` ok. Reviewer: none.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Move the Consoles menu to the view's + button
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A component split with source pins in Rust and many browser selectors; the order of the move matters for `workbench:menus-close`.
<!-- STAGE 1: size -->
**Size:** ~45k tokens (`wb-consoles-tab-menus.ts` and part, its two test files, `harness.mjs`, `main.ts`, the Rust pins in `stage_plane.rs` /
  `console_frame.rs`, the view files).
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1147
<!-- STAGE 1: scope -->
**Scope:** The `+` in the Consoles view's head opens the unchanged Consoles menu inside the viewport, and the canvas toolbar has no Consoles button
  and no Go-to menu.
**Commit subject:** `feat(ade): open the Consoles menu from the Consoles view`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-console-menu.ts` - new component `wbConsoleMenu`: the New-console menu, Run field, `consoleItems`,
  `openConsoleItem`, `newConsole`, `newPlainConsole`, the two commands.
- `crates/ralphy-daemon/assets/ui/wb-consoles-tab-menus.ts` - keeps Fence and Note; loses the moved members and the Go-to members.
- `crates/ralphy-daemon/assets/ui/wb-consoles-tab-menus.part.html` - loses the Consoles button with its dropdown and the Go-to `menu-wrap`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html` - the `+` button and the moved dropdown in the head.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts` - nothing but what the head needs (the `+` must not fold the view).
- `crates/ralphy-daemon/assets/ui/main.ts` - register `wbConsoleMenu`.
- `crates/ralphy-daemon/assets/ui/wb-attention.ts` - its header comment names `revealWindow` of the toolbar; point it at `showConsoleWindow`.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` - the dropdown anchored to the `+`, kept inside the viewport.
- `crates/ralphy-daemon/assets/ui/styles/05-workspace.css` - remove rules only the removed toolbar button used.
- `crates/ralphy-daemon/ui-tests/wb-console-menu.test.mjs` - new harness tests for C1.1–C1.3, plus the moved menu tests.
- `crates/ralphy-daemon/ui-tests/wb-consoles-tab-menus.test.mjs` - the menu tests move to the new file; Fence/Note tests stay.
- `crates/ralphy-daemon/ui-tests/wb-consoles-tab.test.mjs` - the one-dropdown test uses `wbConsoleMenu`.
- `crates/ralphy-daemon/ui-tests/wb-console-tabs-place.test.mjs` - follow the move where it loads the menu.
- `crates/ralphy-daemon/ui-tests/harness.mjs` - register `wbConsoleMenu` (one line; 471 of 500 lines, no split).
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file.
- `crates/ralphy-daemon/src/tests/stage_plane.rs` - the #337 pin: the Go-to markup is gone; the reveal lives in `wb-console-place.ts`.
- `crates/ralphy-daemon/src/tests/console_frame.rs` - the `toggleAgentMenu()` pin reads the new part.
- `crates/ralphy-daemon/src/tests/families.rs` - only if it pins a moved member.
- `crates/ralphy-daemon/src/tests/stage_fence_list.rs` - only if it pins a moved member.
- `crates/ralphy-daemon/src/tests/stage_fences.rs` - only if it pins a moved member.
- `docs/design-system/dropdown.md` - the Consoles menu's place, if it names the toolbar.
- `tests/browser/fence/wb_fence_343.py` - its one-dropdown check clicks the view's `+` and reads `agentMenu` on
  `wbConsoleMenu`; its reset at ~line 329 follows (parent ruling on the Stage 1 STOP).
- `tests/browser/agents/wb_agents_version.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/agents/wb_silent_console.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/agents/wb_agents_304.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/agents/wb_agent_state.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/worktree/wb_worktree_405.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/worktree/wb_worktree_408.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/worktree/wb_worktree_409.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/worktree/wb_worktree_411.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/worktree/wb_worktree_412.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/changes/wb_diff_311.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/desk/wb_pan_337.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/desk/wb_frame_338.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/console/wb_console_names_479.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/workbench/wb_toolbar_menu_phone.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.
- `tests/browser/workbench/wb_design_measure.py` - selector only: the toolbar's Consoles button or Go-to menu → the view's `+`.

<!-- STAGE 1: order -->
**Order of operations:**
1. Grep the fallout:
   `toggleAgentMenu|toggleWindowMenu|windowMenu|window-menu|windowList|wbConsoleMenus|openConsoleRunMenu|agentMenu|console-menu|consoleItems` over
   `crates/`, `tests/browser/` and `docs/design-system/`. Every hit is in this stage's Files; a hit outside them is a STOP.
2. Write the tests of C1.1–C1.3 in `crates/ralphy-daemon/ui-tests/wb-console-menu.test.mjs` and import it.
3. Move the members and the markup; keep each handler's body unchanged. Delete the Go-to members and markup.
4. Update the Rust pins and the browser selectors; `python -m py_compile` each edited script.
5. See each new test red alone; note the mutations.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — A click on the `+` opens the menu with one row per roster agent with its digit, the plain console `0`, and the `Run…` button
  · Proof: `node --test --test-name-pattern="the plus opens the Consoles menu" crates/ralphy-daemon/ui-tests`
- C1.2 — With the `+` 8px from the right edge of a 390px-wide viewport, the menu's right edge is inside the viewport
  · Proof: `node --test --test-name-pattern="the Consoles menu stays inside the viewport" crates/ralphy-daemon/ui-tests`
- C1.3 — The served page has no Consoles button in the canvas toolbar and no Go-to markup
  · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(/stage_plane/)'`
- C1.4 — The source pins of the moved menu pass in their new place · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(/console_frame/)'`
- C1.5 — No `toggleWindowMenu`, `window-menu` or `windowList` is left in the ADE or the browser scripts · Proof: `V.assert_grep_zero in the verify script`
Verify script: `docs/plans/consoles-view-1142-pins-1206-d-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Open the Projects view and the menu from every view
<!-- STAGE 2: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Two commands gain a branch on the sidebar's state; the behavior is decided in Context.
<!-- STAGE 2: size -->
**Size:** ~25k tokens (`app.ts` `showSideView`, `wb-commands.ts`, `wb-console-menu.ts`, the keyboard table of `DESIGN-SYSTEM.md`).
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1147
<!-- STAGE 2: scope -->
**Scope:** Alt+Shift+R and Alt+Shift+0–9 open the Projects view and the menu at the `+` when the sidebar is closed or shows another view, and act as
  today from the Projects view.
**Commit subject:** `feat(ade): the console shortcuts work from every sidebar view`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-console-menu.ts` - the component uses `sideOpen` and `sideView` (through `component([...])`); the two commands
  branch as Context says.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts` - an `unfold()` the menu calls before it opens.
- `crates/ralphy-daemon/ui-tests/wb-console-menu-keys.test.mjs` - new harness tests for C2.1–C2.4.
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file.
- `docs/DESIGN-SYSTEM.md` - the keyboard table rows of Alt+Shift+0–9 and Alt+Shift+R name the view's `+` and the new file:line.
- `docs/design-system/kbd.md` - only if it names the toolbar as the menu's place.
- `docs/design-system/consoles-view.md` - Status line: the `+` and the shortcuts are built.
- `changelog.d/1147.md` - new fragment, `kind: feature`: the `+` of the Consoles list opens a new console; the canvas button is gone.

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the tests of C2.1–C2.4 in `crates/ralphy-daemon/ui-tests/wb-console-menu-keys.test.mjs` and import it.
2. Add the branch to both commands and `unfold()`.
3. Update the keyboard table; see each new test red alone; note the mutations.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — With the sidebar closed, Alt+Shift+R opens the sidebar on `projects`, unfolds the view, opens the menu and focuses the Run field
  · Proof: `node --test --test-name-pattern="the run shortcut opens the Projects view" crates/ralphy-daemon/ui-tests`
- C2.2 — With the sidebar on `changes`, Alt+Shift+1 opens `projects` and the menu and launches no console
  · Proof: `node --test --test-name-pattern="a digit from another view opens the menu" crates/ralphy-daemon/ui-tests`
- C2.3 — With the menu open, a second Alt+Shift+R keeps it open
  · Proof: `node --test --test-name-pattern="the run shortcut never closes the menu" crates/ralphy-daemon/ui-tests`
- C2.4 — From the open Projects view, Alt+Shift+1 launches the agent of digit 1 as today
  · Proof: `node --test --test-name-pattern="a digit from the Projects view launches" crates/ralphy-daemon/ui-tests`
Verify script: `docs/plans/consoles-view-1142-pins-1206-d-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** The person checks the shortcut behavior from another view and confirms or overrules the decision in Context.
<!-- END STAGE 2 -->
---
