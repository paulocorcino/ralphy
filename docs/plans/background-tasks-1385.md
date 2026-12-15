# A background task keeps the console working (epic #1385) - Staged Execution Plan

<!-- scaffolded 2026-12-14 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/background-tasks-1385.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/background-tasks-1385-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/background-tasks-1385.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/background-tasks-1385.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/background-tasks-1385-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/background-tasks-1385/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/background-tasks-1385.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/background-tasks-1385.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close background-tasks-1385 with end-to-end summary`, so the tree ends clean.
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
- Worktree root: `C:/Dev/ralphy/worktrees/` — the repo's own root, already ignored by `/worktrees/` in
  `.gitignore`. Only Stage 2 (TypeScript and docs, no cargo build) can run isolated.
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
- Reviewer: light  # one signal: the agent block of /api/sessions gains an additive field that the
  ADE and a peer's main daemon read; 3 stages, no CI, auth or migration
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
`chore(plans): land background-tasks-1385 staged plan + verify scripts`: the plan, `_verify.py`,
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
**Why.** A vendor ends the lead's turn (`Stop`) as soon as the lead starts a subagent or a shell in
the background, and the fold makes that `done`. Every later line of the subagent has an `agent_id`,
so by ADR-0085 D7.1 it never sets the state: the console shows `done` while the agent works. The
design is the ADR-0085 amendment of 2026-12-14 (rules E1-E6, fold rule D7.7), at the end of
`docs/adr/0085-the-daemon-keeps-one-attention-list.md`, and the glossary term **Background task**
in `CONTEXT.md`. Its table holds the measured vendor facts; every stage reads that amendment.

**What ships.** Epic #1385 and its five issues, in one plan and ONE pull request:
- #1386 (Stage 1 + Stage 2): `ralphy hook status claude` keeps `background` and
  `background_subagents` from `background_tasks` of a `Stop`; fold rule D7.7 in both fold copies;
  the agent block of `/api/sessions` carries the count; the Consoles view row shows it.
- #1387 (Stage 1): `ralphy hook status antigravity` keeps `fullyIdle: false` as
  `background: null, background_busy: true`; D7.7 gives `working`, detail "background task".
- #1388, #1389, #1390 (Stage 3): OpenCode, Copilot and Codex are folded from subagent start and
  end events by `agent_id` (E4). The fold engine for E4 lands in Stage 1, so Stage 3 only maps.

**The fold design** is in `## Global conventions` (every brief carries it).

**PR and branch.** The plan runs on `feat/1385-background-tasks`, created from
`docs/adr-0085-background-tasks` (PR #1384, the ADR amendment, not merged when the plan landed).
Open the implementation PR after #1384 merges, against `main`; or before that, against
`docs/adr-0085-background-tasks`. A retarget starts no CI in this repo: close and reopen the PR
after a retarget. The parent never pushes or opens the PR; a person does.

**Live checks: one final human step, never a stage.** Each issue has a live check in a real
console, and #1390 opens with a measurement in an interactive Codex console. A live check needs
the daemon rebuilt with `scripts/update-ralphy.ps1 -Yes`, which restarts the daemon and ends every
console, the parent's too. So after the run completes, the operator:
1. runs `scripts/update-ralphy.ps1 -Yes` and reads the result with `-Status` (0 is OK);
2. in a Claude console: a background subagent keeps the row `working` with "1" until it ends;
3. in an `agy` console: a background command keeps the row `working` (no number) until it ends;
4. in an OpenCode console and a Copilot console: a background subagent keeps the row `working`
   with "1" until it ends;
5. in an interactive Codex console with `multi_agent` on: spawn a subagent and do not wait for
   it. Record on #1390, with the Codex version, whether `SubagentStop` comes with the same
   `agent_id` and whether Codex starts a new turn by itself. If no `SubagentStop` comes, the row
   stays `working` until it ages into `unknown`: report that on #1390 for a decision.

**Decision without gate (Codex, #1390).** Stage 3 builds the Codex support on the measured
`SubagentStart` and the documented `SubagentStop`; `codex.rs` already names both events. E4's rule
("done when the last subagent ends after the turn ended") is right with or without a new turn
from Codex. The interactive measurement moves to the human step above.

**Other recorded decisions.**
- Copilot's `SubagentStart` has no `hook_event_name`. `ralphy hook status <vendor>` gains
  `--event <name>`, which fills the event only when the payload has none. The Copilot plugin
  passes it on `SubagentStart` and on `SubagentStop` (zero cost, and safe if a later Copilot drops
  the name from the end event too).
- Copilot has no adapter copy and no shared fixture file (ADR-0085 amendment of 2026-12-09:
  `agent_state/copilot.rs` tests the map). Its table tests in `copilot.rs` are its fixture for
  the issue's acceptance rows; the ADR's Compliance line "the same fixtures for Copilot" is read
  that way.
- OpenCode: both state plugins already write a child session's busy and idle lines with
  `agent_id`. The map turns a child `session.status` into `SubagentStart` and a child
  `session.idle` into `SubagentEnd`; the plugins change only if the new plugin test is red.
- The Claude map does not change: Claude's `SubagentStop` stays unmapped (the amendment measured
  899 internal-agent stops with no start), and D7.7 reads the line's `background` field.

**Out of scope.** A count from Claude's start and stop events; a Copilot or Codex background shell
(E6); subagents of `agy`; the console tab dot (`wb-console-tabs.part.html`): E5 names the
Consoles view row only. Text a user reads never cites an ADR or an issue number.

**Gate warnings carried here.** The gate warns of 5 backlog items (past 3) and suggests phase plans. Kept as one
plan on purpose: the operator asked for one pull request and few reviews, and the five issues share the fold, so phase
plans would chain anyway. Three stages; widest wave 2 (Stage 1 and Stage 2).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.2, C1.3, C1.4 (what the hook keeps of a payload); C3.10 (the `--event` fill);
  existing: `StatusLine::parse` drops a field of the wrong type, and a payload that is not JSON
  still yields a line with an empty event.
- failure modes: existing: `run_status_hook` prints its reply first and always exits 0; a write
  error goes to stderr. A malformed `background_tasks` (not an array) writes no `background`.
- idempotency / retry: C1.6 (the next `Stop` decides again, E3); C3.1 (OpenCode writes a child's
  busy line many times: the set insert is idempotent).
- authorization: not in scope — no new endpoint; the hook runs as the agent, and the new
  `/api/sessions` field is behind the existing session auth.
- concurrency / ordering: C1.8, C3.1, C3.7 (a subagent's end before and after the lead's turn
  end); existing: `append_line` writes one line in one `write_all`, so parallel hooks never mix.
- data lifecycle: not in scope — the agent state is never persisted; it dies with the PTY.
- external-dependency failure: C3.2 (a child that never ends keeps `working`); existing: `render`
  ages a `working` past `STALE_AFTER` into `unknown` (ADR-0059 §6).
- state transitions: C1.5-C1.11, C3.1-C3.8.
- observability: C1.10 (the count on the agent block), C2.1-C2.3 (the count on the row); the
  detail ("1 subagent") is in the tooltip the console tab already draws from `detail`.

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The status line gains three fields** — shape: `"background": <u32>`, `"background_subagents": <u32>`,
  `"background_busy": true`, each written only when the vendor gives it (agy writes
  `"background": null, "background_busy": true`). Forced: ADR-0085 E2 names them; a peer daemon
  of another version reads the same status file format.
- **`/api/sessions` agent block gains `background`** — shape: `"background": <u32>` on
  `AgentState`, `#[serde(default, skip_serializing_if = "Option::is_none")]`, set only while the
  shown state is `working` with a counted background task. Rejected: the ADE parses the count out
  of `detail` — `detail` is prose for a person, and a wording change would break the row.
- **`ralphy hook status <vendor> --event <name>`** — shape: an optional long flag; it fills
  `event` only when the payload has no `hook_event_name`. Rejected: a new `HookVendor` value per
  event (`copilot-subagent-start`) — it mixes two axes in one enum, and every match on
  `HookVendor` would grow.
- **`Signal::SubagentStart` / `Signal::SubagentEnd`, folded by `agent_id` in the fold** —
  rejected: counting in a vendor map — a `MapFn` is a pure `fn` with no memory, and the fold is
  the one owner of the D7 rules in both copies.

## Alternatives considered
- One stage per issue (five stages, five reviews): rejected — #1387 to #1390 each touch the fold
  or the CLI hook that #1386 changes, so they would chain anyway and read the same files five times.
- The fold engine for E4 in Stage 3 with the maps: rejected — then the fold copies change in two
  stages; with the whole engine in Stage 1, Stage 3 only adds map arms and fixture rows.

## Global conventions
- Stage gates (each verify script runs its own, once, after the commit): `cargo fmt --all --check`;
  `cargo clippy --locked -p <changed crates> --all-targets --all-features -- -D warnings`;
  `cargo run -q -p xtask -- oversized --check`; `cargo run -q -p xtask -- complexity --check --base main`;
  for a stage that edits a jscpd-marked copy, `npx -y jscpd@5.4.3 --baseline-from-ref main
  --fail-on-new-clones 0 crates`; the changed crates' tests in ONE `cargo nextest run --locked`
  (daemon and CLI filtered to the agent-state tests, since their whole suites take many minutes on
  Windows). An ADE stage runs `node --test crates/ralphy-daemon/ui-tests`, `tsc`, `oxlint` and
  `oxfmt` with the exact commands of `crates/xtask/src/gate/steps.rs`. Never the whole xtask gate
  per stage. Check the exit code, never a piped `tail`.
- Final gates (the parent, once, at the final `HEAD`): `cargo run -q -p xtask -- gate --fast`
  (every row `ok` or `skipped`, exit 0; the log of a step is `target/gate/<step>.log`, and its
  first line is the command that reruns that step alone), then the Windows suite
  `cargo nextest run --workspace --locked` and `cargo test --doc --workspace --locked`, then
  `cargo run -q -p xtask -- changelog --check`.
- Known traps:
  - **CARGO_TARGET_DIR.** The session that runs the parent has `CARGO_TARGET_DIR` set to the target
    of another worktree (`.claude/worktrees/row-off/target`). Unset it in every shell before cargo
    (`unset CARGO_TARGET_DIR` in bash, `Remove-Item Env:CARGO_TARGET_DIR` in PowerShell); each
    verify script drops it itself. The gate prints where its logs are: check that path is this tree.
  - **File size: at most 500 lines** per Rust, TypeScript, HTML and `.mjs` file (every line counts),
    and at most 100 characters per Rust or TypeScript line. Measured at plan time:
    `crates/ralphy-adapter-support/src/agent_state.rs` 471, `crates/ralphy-daemon/src/agent_state.rs`
    473, `crates/ralphy-daemon/src/agent_state/fold.rs` 399, `crates/ralphy-daemon/src/agent_state/tests.rs`
    488 (do not grow it: new daemon tests go in the vendor module or a new file),
    `crates/ralphy-daemon/src/session/manager/tests/agent_state.rs` 491 (only a `mod` line may be
    added), `crates/ralphy-cli/src/hook.rs` 319. A split is its own commit with no behaviour change
    (ADR-0022), and the moved code keeps its public path through a `pub use` in the parent.
  - **Function complexity at most 10** (Rust cognitive, oxlint `complexity` in TS); a closure and
    every `#[cfg]` branch count. Give each D7.7 case its own small function.
  - **The fold exists twice on purpose** (`ralphy-adapter-support/src/agent_state*` and
    `ralphy-daemon/src/agent_state/fold.rs`), between `// jscpd:ignore-start` and
    `// jscpd:ignore-end`; the vendor maps are copied the same way. Every edit to a copy stays
    inside its markers, and the two copies stay equal: an edit inside an old clone outside the
    markers fails the PR's jscpd step. The shared mapping fixtures pin both copies.
  - **Exhaustive matches on `Signal`:** a new variant breaks `next_tool` in the daemon's fold and
    every `match` over `Signal`. Grep `Signal::` in `crates/` and place each hit.
  - **Every new test is seen red alone**: before the commit, apply one mutation to the production
    code, watch the new test fail, revert, and write `red: <file> <mutation> fails <test>` in the
    commit body. Pick a mutation only the new test catches.
  - **ADE:** new code is `.ts`; `import type` for a type; the markup holds bindings only (no HTML
    comment; an Alpine attribute is one member read or one call); JSON of the daemon is typed in
    `globals-sessions.d.ts`; no `any`, no cast. A new visual sign gets its entry in the design
    system docs first.
  - **Plain English** in comments, commit messages, docs and the changelog; text a user reads never
    cites an ADR or an issue number (`--help` doc comments of the CLI structs included).
  - **Line endings:** write files with LF (the Write and Edit tools); a CRLF copy trips oxfmt and
    editorconfig. Write scripts with the Write tool, never a bash heredoc (it mangles backslashes).
  - **Never stop a process by its name** (`taskkill /IM`, `pkill ralphy`, `Stop-Process -Name`):
    the operator's own ralphy daemon runs on this machine. Stop only a process you started, by id.
  - **Never run `scripts/update-ralphy.ps1`**: it restarts the daemon and ends every console,
    the parent's too. Live checks are the operator's final step (`## Context`).
  - `target/` fills the disk: no `--release` build.
- Fold design (ADR-0085 D7.7, E2, E4), vendor-neutral, in BOTH fold copies, inside the jscpd
  markers:
  - `StatusLine` gains `background: Option<u32>`, `background_subagents: Option<u32>` and
    `background_busy: bool` (E2). `parse` reads them as JSON numbers and a JSON bool; any other type
    is absent.
  - `Signal` gains `SubagentStart` and `SubagentEnd`. The subagent is the line's `agent_id`; a line
    with no `agent_id` changes nothing. They are matched in `Fold::next` BEFORE the
    `_ if !self.is_lead(line)` arm, because every such line has an `agent_id`.
  - `Fold` keeps the set of open subagents (`BTreeSet<String>`) and whether the lead's turn ended.
    A lead `SessionBoundary` empties the set. `TurnStart` clears the turn-ended flag; the set stays.
  - D7.7 at a lead `TurnEnd`: `background > 0` is `working` with the count as the detail;
    `background_busy` is `working`, detail "background task"; else an open subagent set is
    `working`, detail "N subagent(s)"; else `done` with cause `turn-end` as today.
  - Detail words: "1 subagent", "2 subagents", "1 shell", "2 shells", "1 subagent, 1 shell"
    (shells = `background - background_subagents`).
  - `SubagentEnd` after the turn ended: the set shrinks; the last one gives `done`, cause `turn-end`,
    so the done mark (D11) fires then. Before the turn ended it changes no state. With a `waiting`
    open, the end changes what the wait gives back (as `work` does), not the shown state.
  - `Shown` carries the count (`background: Option<u32>`: the number of tasks, `None` for
    "busy, no count"). The daemon's `Fold::background()` (outside the jscpd block, beside `model()`
    and `tool()`) reads it, and `AgentStatus::shown_at` copies it into `AgentState.background`.
  - The count shows only after the lead's turn ended; during a turn the spinner alone shows.
- Invariants: `ralphy-core` imports no vendor; the daemon imports no adapter crate (ADR-0059 §5);
  the public API of each crate keeps its paths; no `.unwrap()`/`.expect()` on a recoverable error;
  English only.
- Commit style: one commit per stage, holding the code and its report
  `background-tasks-1385-stage-{N}-report.md` (Stage 1 adds one split
  commit before it, by ADR-0022); the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: none for Stage 2 (node and npx only, no install: `ui-tests/package.json` has no
  dependencies). Any cargo command in a worktree runs with `CARGO_TARGET_DIR` unset.
- Shared runtime: none — no proof binds a port or a shared file; the cargo target dir of the main
  tree is used only by in-place stages, which never run two at once.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of A background task keeps the console working (epic #1385).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/background-tasks-1385.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: feat/1385-background-tasks
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes; `python`, not `python3`)
Before any cargo command: `unset CARGO_TARGET_DIR`. Never stop a process by its name.
Read the ADR-0085 amendment of 2026-12-14 (end of
`docs/adr/0085-the-daemon-keeps-one-attention-list.md`) and the fold design in `Global conventions`.

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/background-tasks-1385-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/background-tasks-1385-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/background-tasks-1385-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-background-tasks-1385-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/background-tasks-1385_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-adapter-support/src/agent_state.rs`, `agent_state/fold.rs`, `agent_state/tests.rs` | 1 |
| `crates/ralphy-daemon/src/agent_state/fold.rs`, `fold/console.rs` | 1 (Stage 3 reads them) |
| `crates/ralphy-daemon/src/agent_state.rs`, `agent_state/tail.rs`, `agent_state/antigravity.rs` | 1 |
| `crates/ralphy-daemon/tests/fixtures/antigravity_agent_state_mapping.json` | 1 |
| `crates/ralphy-agent-claude/tests/fixtures/agent_state_mapping.json` | 1 |
| `crates/ralphy-cli/src/hook.rs`, `crates/ralphy-cli/src/hook/tests.rs` | 1, 3 |
| `crates/ralphy-daemon/src/session/manager/agent_status.rs` | 1 |
| `crates/ralphy-daemon/src/session/manager/tests/agent_state.rs`, `tests/agent_state/background.rs` | 1 |
| `crates/ralphy-daemon/src/attention/tests.rs` | 1 |
| `docs/design-system/consoles-view.md` | 2 |
| `crates/ralphy-daemon/assets/ui/globals-sessions.d.ts`, `wb-consoles-view-state.ts`, `wb-consoles-view.ts` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`, `styles/02-rail-sidebar.css` | 2 |
| `crates/ralphy-daemon/ui-tests/wb-consoles-view-state.test.mjs` | 2 |
| `crates/ralphy-daemon/src/agent_state/opencode.rs`, `codex.rs`, `copilot.rs` | 3 |
| `crates/ralphy-agent-opencode/src/status.rs` and its fixture | 3 |
| `crates/ralphy-agent-codex/src/status.rs` and its fixture | 3 |
| `crates/ralphy-proc-util/src/hook_form.rs`, `hook_form/tests.rs` | 3 |
| `crates/ralphy-cli/src/cli/hook.rs`, `crates/ralphy-cli/src/main.rs` | 3 |
| `crates/ralphy-daemon/ui-tests/opencode-state-plugin.test.mjs`, `assets/opencode/*` | 3 |
| `changelog.d/1385.md` | 3 |

## End-to-end verification (after final stage)
Nothing beyond the Final gates and `verify-all`: the Windows suite runs every pin the stages move (the Codex
argument tests and `session_ws_agent_state` iterate `CODEX_STATUS_EVENTS`), and the gate's `jscpd` step checks that no
edit left the jscpd markers. What no command proves is the live behaviour in a real console: that is the operator's final
step in `## Context` (update the daemon, five live checks, the Codex measurement on #1390). The hand-off of the run names
that step and the PR rule (open after #1384 merges, or against `docs/adr-0085-background-tasks`).

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Fold, hook, agent block (Claude, agy) | judgment | extended | opus | 15/15 | b2ff78f62, e71f3777a | green | stage-1-report |
| 2 | The count on the console row | standard | standard | sonnet | 5/5 | 8bcc66105 | green | stage-2-report |
| 3 | OpenCode, Copilot, Codex subagents | standard | standard | sonnet | 13/13 | d913f12fe | green | stage-3-report |

After the stages, the parent and the reviewer gate added:
- `993f4cc53` — the hook doc links point at `status_line_for_event`. `status_line` became test-only
  in Stage 3, and the rustdoc step of the gate failed.
- `1b4ad2ed0` — the reviewer's must-fix: a subagent end after the lead acted is `working`, not `done`.
  Fix round, sonnet. See `reports/background-tasks-1385_reviewer_001.md`.

Final gates at `1b4ad2ed0`, all exit 0:
- `gate --fast`.
- The Windows suite: 4784 tests passed.
- The doctests.
- `changelog --check`.
- `verify-all`: 23/23, 10/10 and 20/20.

The parent ruled one change from the plan: the worktree root is `.claude/worktrees/`, because the Ralphy
guard blocks `worktrees/`.

Left for the operator (`## Context`, live checks):
1. Run `scripts/update-ralphy.ps1 -Yes`.
2. Do the five console checks.
3. Record the Codex measurement on #1390.

PR: open it after #1384 merges, or open it against `docs/adr-0085-background-tasks`. The run used the
branch `feat/1385-background-tasks-impl`.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The fold keeps a console working while a background task runs (Claude, agy)
<!-- STAGE 1: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** the fold rule D7.7 and the open-subagent set change the state machine in two copies that must stay
  equal, with ordering cases (a wait open, a turn start, a session boundary); three near-cap files split first.
<!-- STAGE 1: size -->
**Size:** ~56k tokens (both fold copies, daemon `agent_state.rs`, `hook.rs` and its tests, `agent_status.rs`, the Claude
  and agy fixtures, the ADR amendment). Past ~50k because the two fold copies must change in one commit to stay equal.
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1386 (hook, fold, agent block), #1387
<!-- STAGE 1: scope -->
**Scope:** a Claude or agy turn end with a background task folds to `working` with the count as the detail, in both fold
  copies, and the agent block of `/api/sessions` carries the count; the E4 engine (open subagents) lands unwired.
**Commit subject:** `feat(agent-state): a background task keeps the console working`
  (after the split commit `refactor(agent-state): split the fold files before the background rule`)

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-adapter-support/src/agent_state.rs` - split first (471 lines): the jscpd-marked fold block moves to
  `agent_state/fold.rs`, and `pub use fold::{Cause, Fold, MapFn, Observed, Signal, State, StatusLine, WaitKind};` keeps
  every public path. Its jscpd comment over `read_lines` names the daemon's new `agent_state/tail.rs`.
- `crates/ralphy-adapter-support/src/agent_state/fold.rs` - new (moved), then the fold design of `Global conventions`.
- `crates/ralphy-adapter-support/src/agent_state/tests.rs` - the D7.7 and E4 unit tests (C1.5, C1.8, C1.9, C1.15).
- `crates/ralphy-daemon/src/agent_state/fold.rs` - split first (399 lines): the daemon-only part after `jscpd:ignore-end`
  (`APPROVED`, `operator_input`, `apply_line`, `model`, `tool`, `lead`, `next_tool`) moves to `fold/console.rs`
  (`mod console;` + `pub use console::APPROVED;`); then the fold design, the same text as the adapter copy.
- `crates/ralphy-daemon/src/agent_state/fold/console.rs` - new (moved); then `Fold::background()` beside `model()`, and
  `next_tool` arms for `SubagentStart` and `SubagentEnd` (they keep the tool).
- `crates/ralphy-daemon/src/agent_state.rs` - split first (473 lines): `Tail` and its impl move to `agent_state/tail.rs`
  (`mod tail; pub use tail::Tail;`); then `AgentState` gains `background: Option<u32>` (serde default, skipped when
  `None`), set to `None` in `unreported` and `render`.
- `crates/ralphy-daemon/src/agent_state/tail.rs` - new (moved `Tail`, its jscpd-marked `read_lines` included).
- `crates/ralphy-daemon/src/agent_state/antigravity.rs` - a `#[cfg(test)] mod tests` with C1.11; the map does not change.
- `crates/ralphy-daemon/tests/fixtures/antigravity_agent_state_mapping.json` - the agy rows of C1.10.
- `crates/ralphy-agent-claude/tests/fixtures/agent_state_mapping.json` - the Claude rows of C1.6 (lines carry the
  `background` fields as `ralphy hook status claude` writes them).
- `crates/ralphy-cli/src/hook.rs` - `status_line` adds the background keys: Claude from `background_tasks` (an array:
  `background` = its length, `background_subagents` = entries with `type` `subagent`); agy from `fullyIdle: false`
  (`background: null`, `background_busy: true`). No key when the vendor did not send the field.
- `crates/ralphy-cli/src/hook/tests.rs` - C1.2, C1.3, C1.4 (payloads inline).
- `crates/ralphy-daemon/src/session/manager/agent_status.rs` - `shown_at` sets `block.background` from
  `fold.background()` only when `block.state` is `working`.
- `crates/ralphy-daemon/src/session/manager/tests/agent_state.rs` - one line: `mod background;`.
- `crates/ralphy-daemon/src/session/manager/tests/agent_state/background.rs` - new: C1.12, C1.13.
- `crates/ralphy-daemon/src/attention/tests.rs` - consequence: its `AgentState { .. }` literal gains `background: None`.
- `docs/plans/background-tasks-1385-stage-1-report.md` - the stage report.

<!-- STAGE 1: order -->
**Order of operations:**
1. Split commit, no behaviour change: the three splits above, `cargo fmt`, then
   `cargo nextest run --locked -p ralphy-adapter-support -p ralphy-daemon -E "test(/agent_state/)"` green; commit it as
   `refactor(agent-state): split the fold files before the background rule` with only the six split files.
2. Write the failing tests: C1.2-C1.4 in `hook/tests.rs`; C1.5, C1.8, C1.9, C1.15 in the adapter's
   `agent_state/tests.rs`; the Claude and agy fixture rows (C1.6, C1.7, C1.10); C1.11 in `antigravity.rs`; C1.12 and
   C1.13 in `session/manager/tests/agent_state/background.rs` (feed Claude lines through `AgentStatus::on_tick`, as
   `claude_tail` in the parent test file does).
3. `hook.rs`: the background keys. Insert them into the line's JSON object only when present, so a `Stop` without the
   field writes neither key.
4. The adapter fold copy, by the fold design in `Global conventions`: the `StatusLine` fields, the two `Signal` variants,
   the open set and the turn-ended flag, D7.7 at a lead turn end, the subagent end, `Shown.background`. One small
   function per case keeps every function at complexity 10 or less.
5. The daemon fold copy: the same text inside its markers. Then `Fold::background()` and the `next_tool` arms in
   `fold/console.rs`, `AgentState.background`, and `shown_at`. Grep `Signal::` and `AgentState {` in `crates/` and
   place every hit.
6. Run the narrow proofs, then the stage's verify script once after the commit.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — the adapter crate keeps the fold types at `ralphy_adapter_support::agent_state::*` through a re-export of
  `fold` · Proof: `V.assert_grep_nonzero(r"pub use fold::", ["crates/ralphy-adapter-support/src/agent_state.rs"])`
- C1.2 — a Claude `Stop` with two `background_tasks` (one `subagent`, one `shell`) writes `background` 2 and
  `background_subagents` 1 · Proof: `ralphy-cli test the_status_line_counts_claude_background_tasks`
- C1.3 — a Claude `Stop` with no `background_tasks` writes neither `background` key ·
  Proof: `ralphy-cli test a_stop_without_background_tasks_writes_no_background_key`
- C1.4 — an agy `Stop` with `fullyIdle: false` writes `background: null` and `background_busy: true` · Proof:
  `ralphy-cli test an_agy_stop_that_is_not_fully_idle_is_busy`
- C1.5 — a lead turn end with `background` 2 and `background_subagents` 1 folds to `working`, detail
  "1 subagent, 1 shell" · Proof: `ralphy-adapter-support test a_turn_end_with_background_tasks_keeps_working`
- C1.6 — the Claude fixture's new row (a `Stop` with one subagent is `working` "1 subagent", the `Stop` with `[]` is
  `done` `turn-end`) passes on the adapter copy · Proof: `ralphy-agent-claude test fold_matches_the_shared_mapping_fixture`
- C1.7 — the same Claude fixture passes on the daemon copy · Proof: `ralphy-daemon test fold_matches_the_claude_mapping_fixture`
- C1.8 — with one open subagent, a lead turn end is `working` "1 subagent", and that subagent's end is `done` with cause
  `turn-end` · Proof: `ralphy-adapter-support test the_last_subagent_end_after_the_turn_end_is_done`
- C1.9 — a lead session boundary empties the open set: the next lead turn end is `done` · Proof:
  `ralphy-adapter-support test a_session_boundary_closes_open_subagents`
- C1.10 — the agy fixture rows pass: `Stop` with `fullyIdle: false` is `working`, the late `PostToolUse` changes
  nothing, `Stop` with `fullyIdle: true` is `done:turn-end`, and a `Stop` without `fullyIdle` is `done:turn-end` ·
  Proof: `ralphy-daemon test the_antigravity_map_matches_its_fixture`
- C1.11 — an agy `Stop` with `background_busy` folds to `working` with detail "background task" ·
  Proof: `ralphy-daemon test a_stop_that_is_not_fully_idle_reads_background_task`
- C1.12 — the agent block shows `background` 1 after a Claude `Stop` with one background task and no `background` after
  the `Stop` with none · Proof: `ralphy-daemon test the_agent_block_carries_the_background_count`
- C1.13 — a `Stop` with background tasks counts no turn end (the done mark does not fire), and the later `Stop` with
  none counts one · Proof: `ralphy-daemon test a_stop_with_background_tasks_is_not_a_turn_end`
- C1.14 — no file is over 500 lines or a Rust line over 100 characters · Proof:
  `cargo run -q -p xtask -- oversized --check`
- C1.15 — a subagent end behind an open `waiting` keeps the `waiting` shown · Proof: `ralphy-adapter-support test a_subagent_end_behind_a_wait_keeps_the_wait`
Verify script: `docs/plans/background-tasks-1385-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none (the live check of a Claude and an agy console is the operator's final step).
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The Consoles view row shows the background count
<!-- STAGE 2: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** a pure row function, one binding and one CSS rule inside a built component, with its design entry;
  the wire field is fixed by the One-way doors, so no contract choice is left.
<!-- STAGE 2: size -->
**Size:** ~24k tokens (the Consoles view modules and part, its state test, `globals-sessions.d.ts`, the design doc of
  the view, the CSS rules of the row).
**Depends on:** none
<!-- STAGE 2: items -->
**Items:** #1386 (the console row)
<!-- STAGE 2: scope -->
**Scope:** a Consoles view row whose agent block is `working` with `background` above zero shows that number next to
  the spinner, and no number otherwise.
**Commit subject:** `feat(ade): the console row shows how many background tasks run`

<!-- STAGE 2: files -->
**Files:**
- `docs/design-system/consoles-view.md` - first: under "A row" → State, the count: `.console-row-count`, the number of
  background tasks in `--live` at `--fs-2xs`, left of the spinner, only while the state is `working` and the count is
  above zero; no word.
- `crates/ralphy-daemon/assets/ui/globals-sessions.d.ts` - `AgentStateBlock` gains `background?: number` (the number of
  background tasks; absent when none).
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-state.ts` - `agentOf` also returns `background`; a pure
  `countText(state, background)` gives `String(n)` for a `working` state with `n > 0`, else `""`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts` - `rows()` adds `count` to each row.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html` - `<span class="console-row-count" x-show="r.count"
  x-text="r.count"></span>` right before `<span class="console-row-state">`.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` - the `.console-row-count` rule beside `.console-row-spin`.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-state.test.mjs` - C2.1-C2.3 (already imported by `index.mjs`).
- `docs/plans/background-tasks-1385-stage-2-report.md` - the stage report.

<!-- STAGE 2: order -->
**Order of operations:**
1. The design entry in `docs/design-system/consoles-view.md`.
2. Write C2.1-C2.3 in `wb-consoles-view-state.test.mjs` with its `view(t, { block })` helper; see them fail.
3. The type, `countText`, `agentOf`, `rows()`, the binding and the CSS rule. No `any`, no cast; `import type` for a type.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — a `working` row whose block has `background: 2` has `count` "2" · Proof: `ui-test: a working row with background tasks shows their count`
- C2.2 — a `working` row whose block has no `background` has `count` "" · Proof: `ui-test: a working row with no background task shows no count`
- C2.3 — a `done` row whose block has `background: 1` has `count` "" · Proof: `ui-test: only a working row shows the count`
- C2.4 — the markup binds the count with one member read · Proof:
  `V.assert_grep_nonzero(r'x-text="r\.count"', ["crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html"])`
- C2.5 — the design system names the sign · Proof:
  `V.assert_grep_nonzero(r"console-row-count", ["docs/design-system/consoles-view.md"])`
Verify script: `docs/plans/background-tasks-1385-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none (the row is seen live in the operator's final step).
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - OpenCode, Copilot and Codex fold subagents by start and end
<!-- STAGE 3: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** map arms and fixture rows on the engine Stage 1 built, one CLI flag fixed by the One-way doors, and
  one event list; no fold logic changes here.
<!-- STAGE 3: size -->
**Size:** ~44k tokens (the OpenCode, Codex and Copilot maps in both copies, their fixtures, `hook_form.rs`, the CLI
  hook and its arguments, the plugin test, the daemon fold for reference).
**Depends on:** Stage 1
<!-- STAGE 3: items -->
**Items:** #1388, #1389, #1390
<!-- STAGE 3: scope -->
**Scope:** an OpenCode, Copilot or Codex console stays `working` "N subagent(s)" while a subagent runs after the lead's
  turn ended, and turns `done` when the last one ends.
**Commit subject:** `feat(agent-state): OpenCode, Copilot and Codex follow their subagents`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/agent_state/opencode.rs` - inside the markers: `session.status` with an `agent_id` is
  `SubagentStart`, `session.idle` with an `agent_id` is `SubagentEnd`; the lead's arms stay.
- `crates/ralphy-agent-opencode/src/status.rs` - the same map copy.
- `crates/ralphy-agent-opencode/tests/fixtures/agent_state_mapping.json` - the rows of C3.1 and C3.2. The old D7.1 row
  (a child busy and idle inside the lead's turn) keeps its states.
- `crates/ralphy-daemon/ui-tests/opencode-state-plugin.test.mjs` - C3.3 for the 1.x file and the 2.x folder.
- `assets/opencode/ralphy-state-plugin.js` - change only if C3.3 is red: a child session's busy and end lines carry
  `agent_id`. Unchanged is the expected result.
- `assets/opencode/ralphy-state-plugin-v2/index.js` - the same rule for the 2.x plugin.
- `crates/ralphy-daemon/src/agent_state/codex.rs` - inside the markers: `SubagentStart` and `SubagentStop` arms; the doc
  comment no longer lists them as stateless.
- `crates/ralphy-agent-codex/src/status.rs` - the same map copy and doc comment.
- `crates/ralphy-agent-codex/tests/fixtures/agent_state_mapping.json` - the rows of C3.4 and C3.5. The old rows (a
  subagent inside the turn; "the events with no state") keep their states.
- `crates/ralphy-proc-util/src/hook_form.rs` - `CODEX_STATUS_EVENTS` becomes `[&str; 9]` with `SubagentStart` and
  `SubagentStop`; its comment says why.
- `crates/ralphy-proc-util/src/hook_form/tests.rs` - C3.6.
- `crates/ralphy-daemon/src/agent_state/copilot.rs` - `EVENTS` gains both events; the map gains both arms; the handler
  of these two events runs `hook status copilot --event <name>` (bash and PowerShell forms); C3.7-C3.9.
- `crates/ralphy-cli/src/cli/hook.rs` - `Status` gains `#[arg(long)] event: Option<String>`; its doc comment: the event
  name, for an agent whose payload does not carry it. No ADR in the doc comment (it is `--help` text).
- `crates/ralphy-cli/src/main.rs` - passes `event` to `run_status_hook`.
- `crates/ralphy-cli/src/hook.rs` - `run_status_hook(vendor, event)`; the line's `event` is the payload's
  `hook_event_name`, else the argument. Keep `status_line(vendor, payload, ts)` for its callers and add the event
  parameter through a second function, so the 13 test call sites do not change.
- `crates/ralphy-cli/src/hook/tests.rs` - C3.10-C3.12.
- `changelog.d/1385.md` - `kind: fix`, one line under 140 characters that names the capability, for example "A console
  stays working while its agent runs a subagent or a command in the background, and its row shows how many."
- `docs/plans/background-tasks-1385-stage-3-report.md` - the stage report.

<!-- STAGE 3: order -->
**Order of operations:**
1. Write the failing tests and fixture rows: C3.1-C3.12.
2. The OpenCode maps (both copies), then run C3.3; touch a plugin only if C3.3 is red.
3. The Codex maps (both copies) and `CODEX_STATUS_EVENTS`. The tests that iterate the list
   (`ralphy-agent-codex` command tests, `ralphy-daemon` `session_ws_agent_state`) follow it with no edit.
4. The CLI `--event` flag, `run_status_hook`, then the Copilot map, `EVENTS` and `plugin_files`.
5. The changelog fragment; `cargo run -q -p xtask -- changelog --check`.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — the OpenCode fixture rows pass on the adapter copy: a lead idle with an open child is `working` "1 subagent",
  the child's idle is `done` `turn-end`; a lead turn after the child ended is `done` at the lead's idle; a lead
  `session.created` closes an open child · Proof: `ralphy-agent-opencode test fold_matches_the_shared_mapping_fixture`
- C3.2 — the same rows pass on the daemon copy, and so does a row where the child never ends and the last state is
  `working` · Proof: `ralphy-daemon test fold_matches_the_opencode_mapping_fixture`
- C3.3 — the 1.x and the 2.x plugin write a child session's busy line and its end line with `agent_id` equal to the
  child's id · Proof: `ui-test: a child session's busy and end lines carry its agent_id`
- C3.4 — the Codex fixture rows pass on the adapter copy: a lead `Stop` with an open subagent is `working`
  "1 subagent", its `SubagentStop` is `done` `turn-end` · Proof: `ralphy-agent-codex test fold_matches_the_shared_mapping_fixture`
- C3.5 — the same Codex rows pass on the daemon copy · Proof: `ralphy-daemon test fold_matches_the_codex_mapping_fixture`
- C3.6 — `CODEX_STATUS_EVENTS` holds `SubagentStart` and `SubagentStop` · Proof: `ralphy-proc-util test the_codex_status_events_include_the_subagent_events`
- C3.7 — Copilot: a lead `Stop` with an open subagent is `working` "1 subagent", and its `SubagentStop` is `done` ·
  Proof: `ralphy-daemon test a_background_subagent_keeps_the_copilot_lead_working`
- C3.8 — Copilot: a subagent's own `Stop` (with `agent_id`) ends neither the lead's turn nor the subagent · Proof:
  `ralphy-daemon test a_copilot_subagent_own_stop_does_not_end_it`
- C3.9 — the Copilot `hooks.json` registers `SubagentStart` and `SubagentStop`, each running
  `hook status copilot --event <name>` · Proof: `ralphy-daemon test the_copilot_plugin_names_the_subagent_events`
- C3.10 — with `--event SubagentStart` and a payload with no `hook_event_name`, the line's `event` is `SubagentStart` ·
  Proof: `ralphy-cli test the_event_argument_fills_a_missing_event_name`
- C3.11 — a payload's own `hook_event_name` wins over `--event` · Proof: `ralphy-cli test the_payload_event_name_wins_over_the_argument`
- C3.12 — `ralphy hook status copilot --event SubagentStart` parses · Proof: `ralphy-cli test hook_status_takes_an_event_argument`
- C3.13 — the changelog fragments parse · Proof: `cargo run -q -p xtask -- changelog --check`
Verify script: `docs/plans/background-tasks-1385-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none here; the OpenCode, Copilot and Codex live checks and the Codex measurement are
  the operator's final step (`## Context`).
<!-- END STAGE 3 -->
---
