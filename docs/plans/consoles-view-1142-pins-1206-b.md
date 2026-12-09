# Consoles view: adapter marks from the roster (#1145) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/consoles-view-1142-pins-1206-b.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/consoles-view-1142-pins-1206-b-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/consoles-view-1142-pins-1206-b.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/consoles-view-1142-pins-1206-b.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/consoles-view-1142-pins-1206-b-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/consoles-view-1142-pins-1206-b/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/consoles-view-1142-pins-1206-b.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/consoles-view-1142-pins-1206-b.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close consoles-view-1142-pins-1206-b with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # public contract: GET /api/agents gains a field, and vendored files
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
`chore(plans): land consoles-view-1142-pins-1206-b staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase B of `consoles-view-1142-pins-1206.md`, issue #1145; it starts from Phase A's branch tip.
ADR-0040 amendment 7 (the roster carries the adapter's mark) and ADR-0072 (vendored material) were
read on 2026-12-09; the amendments landed with #1143.

In scope: each `GET /api/agents` row gains `mark`; the vendored Simple Icons SVGs and their manifest
entry; the Consoles view draws the mark. Out of scope: the `WB_SEED_ROSTER` demo seed (the ADR says
"may"; a vendor missing there shows no mark), colored logos, any other place that could show a mark.

Facts measured on 2026-12-09 against `https://cdn.jsdelivr.net/npm/simple-icons@16.40.0/icons/`:
`claude`, `opencode`, `kimi`, `githubcopilot` and `cursor` exist; `antigravity` and
`googleantigravity` do not (404).
Parent ruling (Stage 1 STOP): the 16.40.0 tarball has no `openai.svg`. Simple Icons 16.40.0 is the latest npm version that day.

Decisions taken without a gate:
- **Logo per adapter.** Claude → `claude`, Codex → monogram `C` (no Simple Icons file), OpenCode → `opencode`, Kimi → `kimi`,
  Copilot → `githubcopilot`, Cursor → `cursor`. Antigravity → monogram `A` (no Simple Icons file; the
  ADR forbids a hand-drawn logo). A newer Simple Icons version at execution time is used only if the
  stage records its version and hashes; the slug list stays.
- **Files are byte-identical to the package.** The color comes from CSS (`fill: currentColor` on the
  row's mark), not from an edited SVG, so the manifest hash is the upstream hash.
- **Wire shape.** `mark` is serde's external tag of a Rust enum: `{"svg": "<svg …>"}` or
  `{"monogram": "A"}`. A row with no `mark` (a peer on an older build) shows `bi-terminal`.
- **Rendering.** The SVG text is written through `setSanitizedSvg` (`wb-html.ts`), never raw
  `innerHTML`.

Sharing: Phase C starts from this phase's tip; Phase F may reformat TypeScript beside it.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C1.1 (every agent has a mark; an SVG starts with `<svg`, a monogram is one letter).
- failure modes: C2.3 (a row with no `mark`, from an older peer, shows `bi-terminal`).
- idempotency / retry: existing: the roster is a pure function of the agent enum and presence.
- authorization: existing: `/api/agents` sits behind the login gate (`wb-login.ts` notes it).
- concurrency / ordering: not in scope — the roster order stays the accelerator order.
- data lifecycle: C1.3 (each vendored file is in the manifest with its SHA-256).
- external-dependency failure: not in scope at run time — the SVGs are embedded at build time.
- state transitions: not in scope — a mark has no state.
- observability: not in scope — no log line.

## One-way doors
- **`mark` on `GET /api/agents`** — shape: `"mark": {"svg": "<svg…>"}` or `"mark": {"monogram": "A"}`,
  from `fn mark(a: Agent) -> Mark`, an exhaustive `match` beside `accelerator`. A contract peers and
  every ADE build read. Rejected: a URL to `/vendor/simple-icons/<slug>.svg` — an `<img>` cannot take
  `currentColor`, and the ADE would need the file names, a second vendor list.
- **Simple Icons as vendored material** — a new library in `vendor/manifest.json` (version, source,
  SHA-256 per file, licence CC0-1.0). Rejected: drawing the logos by hand — the ADR forbids it.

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
  `consoles-view-1142-pins-1206-b-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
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
You are executing Stage {{N}} of Consoles view: adapter marks from the roster (#1145).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/consoles-view-1142-pins-1206-b.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1145-console-marks` (the phase tree's branch, made from Phase A's tip)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/consoles-view-1142-pins-1206-b-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/consoles-view-1142-pins-1206-b-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/consoles-view-1142-pins-1206-b-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-consoles-view-1142-pins-1206-b-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/consoles-view-1142-pins-1206-b_reviewer_<seq>.md`, `<seq>` from `001` per run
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
- `crates/ralphy-daemon/src/roster.rs`, `crates/ralphy-daemon/src/tests/agents_repos.rs`, `crates/ralphy-daemon/assets/ui/vendor/manifest.json`,
  `crates/ralphy-daemon/assets/ui/vendor/simple-icons/*.svg` — Stages 1
- `crates/ralphy-daemon/assets/ui/wb-agents.ts`, `crates/ralphy-daemon/assets/ui/wb-consoles-view-mark.ts`,
  `crates/ralphy-daemon/ui-tests/wb-consoles-view-mark.test.mjs` — Stages 2
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`, `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`,
  `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` — Stages 2
- `crates/ralphy-daemon/ui-tests/index.mjs`, `docs/design-system/consoles-view.md`, `changelog.d/1145.md` — Stages 2

## End-to-end verification (after final stage)
Run the Final gates (they include the Windows suite, which runs the roster and route tests again).
Nothing else is left unproven.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | Serve each adapter's mark on the roster | critical | extended | opus | 9/9 | 6b4707e5 | green | `consoles-view-1142-pins-1206-b-stage-1-report.md` |
| 2 | Show the adapter's mark on each row | standard | standard | sonnet | 10/10 | 827beb48 | green | `consoles-view-1142-pins-1206-b-stage-2-report.md` |

Stage 1 first returned a STOP: simple-icons 16.40.0 has no `openai.svg`. Parent ruling (plan commit 5ebc974e): Codex takes the monogram `C`, by the ADR rule for a vendor with no free logo; five SVGs vendored. Stage 2 consequences accepted: `wb-api.ts` route type, and the peer reply pin hash (version 6 kept, optional field). Final gates: `gate --fast` ok, nextest 4002/4002, doctests ok, `changelog --check` ok. Reviewer: pass-with-notes (`reports/consoles-view-1142-pins-1206-b_reviewer_001.md`).

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Serve each adapter's mark on the roster
<!-- STAGE 1: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A public contract (`GET /api/agents`, read by peers) and new vendored material under the security model.
<!-- STAGE 1: size -->
**Size:** ~34k tokens (`roster.rs`, `routes/api_read.rs`, `tests/agents_repos.rs`, `tests/vendor_manifest.rs`, `vendor/manifest.json`).
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1145
<!-- STAGE 1: scope -->
**Scope:** Every roster row served on `GET /api/agents` carries its adapter's mark, and a new agent variant does not compile without one.
**Commit subject:** `feat(daemon): the roster serves each adapter's mark`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/vendor/simple-icons/claude.svg` - new, vendored byte-for-byte from simple-icons@16.40.0.
- `crates/ralphy-daemon/assets/ui/vendor/simple-icons/opencode.svg` - new, vendored byte-for-byte from simple-icons@16.40.0.
- `crates/ralphy-daemon/assets/ui/vendor/simple-icons/kimi.svg` - new, vendored byte-for-byte from simple-icons@16.40.0.
- `crates/ralphy-daemon/assets/ui/vendor/simple-icons/githubcopilot.svg` - new, vendored byte-for-byte from simple-icons@16.40.0.
- `crates/ralphy-daemon/assets/ui/vendor/simple-icons/cursor.svg` - new, vendored byte-for-byte from simple-icons@16.40.0.
- `crates/ralphy-daemon/assets/ui/vendor/manifest.json` - a `simple-icons` library entry: name, version, source tarball URL, licence, and each file's
  path and SHA-256.
- `crates/ralphy-daemon/src/roster.rs` - `enum Mark { Svg(&'static str), Monogram(&'static str) }` (serde lowercase), `fn mark(a: Agent) -> Mark`
  exhaustive with `include_str!`, `AgentRow.mark`, and the unit test `every_agent_has_a_mark`.
- `crates/ralphy-daemon/src/tests/agents_repos.rs` - the route test `the_agents_route_serves_each_mark`.
- `docs/WORKBENCH-BUILD-GUIDE.md` - only if its vendored-library list names every library: add Simple Icons.

<!-- STAGE 1: order -->
**Order of operations:**
1. Read `roster.rs`, `tests/vendor_manifest.rs` (what the manifest needs) and an existing manifest entry; read ADR-0040 amendment 7 and the
   vendored-material part of ADR-0072.
2. Download `https://registry.npmjs.org/simple-icons/-/simple-icons-16.40.0.tgz` into a new empty directory under `target/`, take the five
   `icons/<slug>.svg` files unchanged, and compute each SHA-256. Do not run anything from the download.
3. Write the tests `every_agent_has_a_mark` (roster.rs) and `the_agents_route_serves_each_mark` (agents_repos.rs) first.
4. Add `Mark`, `fn mark`, the field, the files and the manifest entry. The comment on `mark` says it is exhaustive on purpose, as the one on
   `accelerator` does.
5. See each new test red alone (for example, map one agent to an empty SVG string, or skip the field in the route); note the mutations.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — Every roster row has a mark: an SVG that starts with `<svg`, or a one-letter monogram; Antigravity's is the monogram `A` and Codex's the monogram `C`
  · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(every_agent_has_a_mark)'`
- C1.2 — `GET /api/agents` returns a `mark` object on each of its rows
  · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_agents_route_serves_each_mark)'`
- C1.3 — Each vendored SVG is in the manifest with a matching SHA-256 (the existing test stays green over the five new files)
  · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(vendored_files_match_the_manifest)'`
Verify script: `docs/plans/consoles-view-1142-pins-1206-b-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Show the adapter's mark on each row
<!-- STAGE 2: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** One pure helper and one binding; the security care (sanitized SVG) is fixed by `setSanitizedSvg`.
<!-- STAGE 2: size -->
**Size:** ~14k tokens (`wb-agents.ts`, `wb-html.ts`, `wb-api.ts` route types, the view files).
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1145
<!-- STAGE 2: scope -->
**Scope:** Each row of the Consoles view shows its adapter's logo or monogram in the row's text color, and a plain console shows `bi-terminal`.
**Commit subject:** `feat(ade): show each console's adapter mark`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-agents.ts` - `AgentRow.mark?: { svg: string } | { monogram: string }`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-mark.ts` - new, pure: `markOf(roster, agent, plain)` → logo SVG, monogram letter, or `bi-terminal`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts` - expose the mark per row and `paintMark(el, row)`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html` - the mark slot replaces the fixed `bi-terminal`.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` - the mark size; `fill: currentColor` for the SVG; the monogram's rounded square.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-mark.test.mjs` - new harness tests for C2.1–C2.4.
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file.
- `docs/design-system/consoles-view.md` - Status line: marks are built.
- `changelog.d/1145.md` - new fragment, `kind: feature`: each console in the list shows its agent's logo.

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the tests of C2.1–C2.4 in `crates/ralphy-daemon/ui-tests/wb-consoles-view-mark.test.mjs` and import it.
2. Add the type, `markOf`, `paintMark` (through `setSanitizedSvg`) and the binding.
3. See each new test red alone; note the mutations.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — A Claude row whose roster row has `{svg}` renders that SVG inside the row's mark
  · Proof: `node --test --test-name-pattern="a row shows its adapter logo" crates/ralphy-daemon/ui-tests`
- C2.2 — An Antigravity row whose roster row has `{monogram: "A"}` shows the letter `A`
  · Proof: `node --test --test-name-pattern="a row shows the monogram" crates/ralphy-daemon/ui-tests`
- C2.3 — A plain console, and an agent whose roster row has no `mark`, show `bi-terminal`
  · Proof: `node --test --test-name-pattern="a row without a mark shows the terminal icon" crates/ralphy-daemon/ui-tests`
- C2.4 — The SVG goes through the sanitizer: a `<script>` inside the served SVG is not in the row
  · Proof: `node --test --test-name-pattern="the mark svg is sanitized" crates/ralphy-daemon/ui-tests`
- C2.5 — No vendor id is written in the view's modules · Proof: `V.assert_grep_zero over wb-consoles-view.ts, -rows.ts and -mark.ts (verify script)`
Verify script: `docs/plans/consoles-view-1142-pins-1206-b-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---
