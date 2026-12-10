# Agent worktrees 3/3: consoles, the Worktrees modal and the repo setting (#1187) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/worktrees-vault-1184-1004-w3.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/worktrees-vault-1184-1004-w3-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/worktrees-vault-1184-1004-w3.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/worktrees-vault-1184-1004-w3.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/worktrees-vault-1184-1004-w3-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/worktrees-vault-1184-1004-w3/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/worktrees-vault-1184-1004-w3.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/worktrees-vault-1184-1004-w3.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close worktrees-vault-1184-1004-w3 with end-to-end summary`, so the tree ends clean.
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
- Worktree root: `C:/Dev/ralphy/.claude/worktrees/` — the repo already keeps its worktrees there
  (`git worktree list`), and `.git/info/exclude` ignores `**/.claude/worktrees/`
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
- Reviewer: light  # public contract: two daemon verbs and two attention kinds the page reads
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
`chore(plans): land worktrees-vault-1184-1004-w3 staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase W3 of program `worktrees-vault-1184-1004`, issue #1187 (epic #1184). Decision: ADR-0100 D5, D6, D9, D10, D12,
D13. Base: the tip of phase W1 (which holds P0); branch `feat/1187-worktrees-modal`. W2 runs beside it.

Facts read by the planner on 2026-12-09:
- The daemon does not import `ralphy-core` and runs no git (Global conventions). So the console's snapshot and
  comparison (D5) are `ralphy` invocations the daemon spawns, as its verbs do (`dispatch::collect`), and the
  inventory reaches the page through the existing `worktree.list` verb (ARCHITECTURE.md §7 names `ralphy worktree
  list --format json` as the way to get the fact).
- Consoles: `SessionManager::spawn_attached` / `spawn_attached_as` and `close` (`session/manager.rs`, 492 lines);
  `retire` in `session/manager/pump.rs` on child exit. `SessionInfo.repo` is the registry slug; a console with no
  repo has the label `"~"`. `fn live_console_refusal` (`routes/ws_command/oneshot/collect.rs`) already refuses
  `worktree.remove` while a console lives in a Checkout.
- The attention list (`attention.rs`) is computed on each read from sources; a new kind is an `enum Kind` variant and
  a member of `AttentionKind` in `wb-attention-kinds.ts` (moved there by P0), matched exhaustively on both sides.
- ADE: the project row is `wb-project-row.part.html` (41 lines; no menu today); the design system lists the dropdown
  menu (`docs/design-system/dropdown.md`) and the modal (`modal.md`, `$store.modals`, `askConfirm()`); a new icon is
  Lucide. Settings: `wb-settings.ts` (489 lines) holds the `WB_SETTINGS` items; a key is saved through `config.set`.

Decisions taken in planning:
- **Two CLI verbs for consoles:** `ralphy worktree origin start --repo <file path> --id console:<id> --vendor <name>
  --owner-pid <daemon pid>` and `ralphy worktree origin end --repo <file path> --id console:<id> --format json` (prints the
  new trees, each with `outside_root`). The owner pid is the daemon's, so a daemon restart ends the origin.
- **Remove of one tree:** `ralphy worktree gc --path <p> [--discard]`. Without `--discard` it is the safe removal.
  With `--discard` (sent only after the operator confirmed the loss in the modal) it removes the tree even with pending
  changes (`git worktree remove --force` for that one Agent worktree) and still deletes its branch with `branch -d`
  only, so commits on a branch stay; the confirmation names the path and what would be lost by its state (ruling 2026-12-10)
  It refuses a Checkout, a tree of the operator, and a tree whose origin is live. This is the one place
  `--force` appears, and only behind an explicit operator choice; the collector never uses it (D9).
- **"A live console or run in it" (D12)** is the tree's state `origin-live` from the inventory; the page computes
  nothing.
- **Findings reach the attention list** through an in-memory notice list in the daemon (`worktree_notices.rs`), filled
  from the JSON of `origin end` and `gc`; kinds `worktree-outside` and `worktree-kept`, dismissable.
- **The icon** of the project menu is Lucide `ellipsis`, not `bi-three-dots` as the issue says: the design system rules
  that a new icon is Lucide (icon.md). Recorded conflict; the design system wins.
- **One browser verb**, `worktree.gc` (Spawn), with closed params `path` (string), `discard`, `dryRun` (bools).

Out of scope: the guard and the queue-run check (W2). The issue's criterion "the repo setting changes the queue-run
result of #1186" holds once W2 and W3 are both merged.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.3, C1.4 (`gc --path` refuses a Checkout and a tree of the operator); C2.1 (closed params only)
- failure modes: C1.5 (without `--discard` a tree with changes is kept); a failed spawn at console end is logged and
  the console still closes
- idempotency / retry: C2.4 (the collector at each daemon start; a second run finds nothing to remove)
- authorization: existing: verbs pass the daemon's guard; C1.6 (a live origin's tree cannot be removed); C3.6
- concurrency / ordering: C1.7 (a run and a console overlapping both record a tree, through W1's record); the origin
  calls run off the console's PTY path
- data lifecycle: C3.7 (Clean finished removes every finished tree); notices live in memory and end with the daemon
- external-dependency failure: existing: `dispatch::collect` bounds the children and their reply time
- state transitions: C2.2 (start then end of a console's origin), C2.5
- observability: C2.5, C2.6 (notices on the attention list), C3.2 (kind, origin, state per row)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **`ralphy worktree origin start|end`** — shape of `--format json` of `end`: `{"trees": [{"path", "outside_root",
  "vendor"}]}`. Rejected: the daemon running git itself — ADR-0069 and the spawn-site ratchet.
- **`ralphy worktree gc --path <p> --discard`** — shape: by `## Context`. Rejected: `--force` as the flag name —
  it would read as the collector's force, which D9 forbids.
- **Daemon verb `worktree.gc` and attention kinds `worktree-outside`, `worktree-kept`** — shape: Spawn verb with the
  closed params above; kinds in kebab case, as the existing kinds. Rejected: a new route — ADR-0036 §1.

## Global conventions
- Stage gates: while working, run only the stage's named proofs (`cargo nextest run -p <crate> --locked -E
  'test(<name>)'`, `node --test crates/ralphy-daemon/ui-tests`). After the commit, the verify script runs ONE `cargo
  run -q -p xtask -- gate --fast` (8–10 min on Windows: every lint row, the UI suite, the daemon's source pins), then
  the whole nextest suite of each crate the stage changes, which is also the proof run. At integration the parent
  re-runs the proofs (`STAGED_PLAN_PROOFS_ONLY=1`) but not the gate when the stage's gate log at the same commit is
  green (the operator approved this on 2026-12-06); a cherry-picked stage keeps the full gate.
- Final gates: `cargo run -q -p xtask -- gate --fast`, then the Windows suite `cargo nextest run --workspace --locked`
  and `cargo test --doc --workspace --locked`, then `cargo run -q -p xtask -- changelog --check` (AGENTS.md: the local
  run is the only Windows test before a merge; a pull request runs the Linux suite).
- Known traps (each one cost a re-run before):
- Size caps: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines; a `.rs` or `.ts` line at most 100
    characters. A file a stage grows within ~10% of the cap is split first, in its own commit that changes no behavior
    (ADR-0022; ADE modules by ADR-0073), as the stage's `Files:` line says. New behavior goes into new modules.
- Complexity: a production function scores at most 10 (`cargo run -q -p xtask -- complexity --check --base main`;
    oxlint for TypeScript). Split with guard clauses or a table of cases; no new exception line.
- Rust baseline (AGENTS.md): no `unwrap`/`expect` on a recoverable path, no `let _ =` on a `Result`, errors lowercase
    with `.context()`; a closed set is an `enum` matched exhaustively, a TypeScript union with a `never` default. No
    new trait, generic or crate without a second caller.
- Every new test is seen red alone: apply one production mutation, see only the new test fail, revert, and write `red:
    <file> <mutation> fails <test>` in the commit body. Tests live next to the code (`#[cfg(test)]`, a sibling
    `tests.rs`); a test helper child binary is `src/bin/<name>_test_child.rs`.
- Changelog: one fragment per phase, `changelog.d/<issue>.md`, in the phase's last stage (`kind: internal` for a
    refactor); check with `cargo run -q -p xtask -- changelog --check`. Never edit `CHANGELOG.md`.
- Line endings: write every file with LF (Python `newline='\n'`); CRLF failed oxfmt and editorconfig before. A working
    copy with CRLF under `eol=lf`: `git rm --cached <f>` then `git checkout <f>`. Write scripts and multi-line files
    with the editor tool, never a Bash heredoc (it mangles `\`). When the `oxfmt` step fails, the first command of its
    log without `--check` writes the format.
- Judge a command by its exit code, never through `| tail`: log to a file and print `$?`.
- Processes: never stop a process by its name (`taskkill /IM ralphy.exe` and the like): the operator's own daemon runs
    on this machine. Stop only a PID your own script started, through its handle. Never run
    `scripts/update-ralphy.ps1` and never restart the installed daemon.
- Browser checks of the ADE (`tests/browser/<area>/`, rules in docs/TESTING.md → Browser checks) run against a scratch
    daemon: `RALPHY_DAEMON_DIR` set to a fresh temp dir, a port the script finds free at run time (bind
    `127.0.0.1:0`), never 7257. In a phase tree, `unset CARGO_TARGET_DIR` before the first build; then
    `RALPHY_TEST_SKIP_BUILD=1`. Screenshots go to `.ralphy/screenshots/` (gitignored).
- Vendor CLIs are never run live in this plan, with or without bypass flags: a vendor's behavior is proven by unit
    tests of the command line, the generated config or the guard's answer. A live probe is a post-merge item for the
    operator.
- The daemon does not import `ralphy-core` and runs no git of its own (ADR-0032 §10, ADR-0069; the spawn-site ratchet
    baseline is zero in `crates/ralphy-daemon/src`): a change to a repo is a `ralphy` invocation (a Spawn verb's
    argv), a read-only git fact goes through `ralphy-git-read` and its `READ_ONLY` list. A new browser capability is a
    verb in the registry (`crates/ralphy-daemon/src/dispatch/verb.rs` after phase P0), not a new route (ADR-0036 §1).
- ADE code: new code is a `.ts` module, never `.js`; `import type` for a type; the markup holds bindings only (no HTML
    comment; an Alpine attribute is one member read or one call); a new `*.test.mjs` runs only when
    `crates/ralphy-daemon/ui-tests/index.mjs` imports it; build from a component docs/DESIGN-SYSTEM.md lists, and a
    new icon is Lucide (`<svg x-icon="'…'">`). jscpd fails a pull request on a new duplicated block.
- Text a user reads (UI, log lines, `--help`, errors, changelog) never cites an ADR or an issue number and uses plain,
    literal English with no tool jargon; cite the ADR in a `//` comment next to the code.
- Cross-platform: build paths with `std::path`, temp dirs with `tempfile`, spawn programs directly with their
    arguments. Windows is proven here; `cfg(unix)` code is proven by the release workflow before the tag, or in WSL
    Ubuntu-22.04 with `CARGO_TARGET_DIR=$HOME/ralphy-target-wsl` when a stage names it.
- Subagents read the AGENTS.md of the session start: this list carries the rules that matter here.
- Ratchets met in earlier phases (parent ruling 2026-12-10): a new daemon verb that answers with the CLI's text
  (Query or Mutate) must reply with a catalog failure and be listed in `MOVED_VERBS`
  (`routes/ws_command/oneshot/failure.rs`), or `failure_cli_text_verbs_match_the_baseline` rises; a new failure text in
  the daemon is a `DaemonFailure` entry (`crates/ralphy-daemon/src/wording.rs`, `assets/wording/daemon.json`), never a
  free `"message"`/`"reason"`/`"error"` key; a new verb gets its shared reply fixture
  `crates/ralphy-daemon/ui-tests/fixtures/` and a UI test that reads it. These files are consequences. Before the
  verify run, run `cargo nextest run -p xtask --locked --no-fail-fast` once, so no ratchet hides behind another.
- Learned in W1 (reviewer 001): the origin record `.ralphy/agent-worktrees.json` is read, changed and saved with no
  lock between processes. W3 adds the console as a second writer beside the queue run: serialize the CLI's
  read-modify-write of the record (an exclusive lock file beside it, or a retry on a changed file), with a test
  where two writers race and neither update is lost.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Checkout**, **Agent worktree**, the
  **primary**, **Vault**, **Vault entry**, **Vault secret**, **peer**; a tree no agent made is a tree of the
  operator). `ralphy-core` stays vendor-free (no vendor name in core strings either, ADR-0100 D14). The public Rust
  API of each crate keeps its paths (add or re-export, never move). The ADR-0040 vendor inventory does not change.
  Where the code and the ADR differ, the ADR wins unless this plan records an amendment.
- Commit style: one commit per stage, holding the code and its report
  `worktrees-vault-1184-1004-w3-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:`
  line says `split first` makes that split commit before its stage commit, with the subject
  `refactor(<crate>): split <file> by <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME
  $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no
  trailer). The body carries one `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is `git worktree add C:/Dev/ralphy/.claude/worktrees/worktrees-vault-1184-1004-w3 -b
  feat/1187-worktrees-modal feat/1185-agent-worktree-inventory`, made by the parent before Stage 1; the plan and the
  verify scripts are tracked, so the tree has them. Every shell in the tree runs with `CARGO_TARGET_DIR` unset (cargo
  then builds in `<tree>/target`; the verify scripts set it so), so two phases never share a target dir and a test
  never runs the binary of another tree. A stage isolated inside the phase gets its own worktree from the phase
  branch, with the same rule.
- Shared runtime: the daemon tests start loopback daemons on `127.0.0.1:0` with their own temp `RALPHY_DAEMON_DIR`
  (precedent `crates/ralphy-daemon/tests/command_worktree_remove.rs`, `RALPHY_EXE_OVERRIDE`); the browser check of
  Stage 3 picks its own free port and store.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Agent worktrees 3/3: consoles, the Worktrees modal and the repo setting (#1187).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/worktrees-vault-1184-1004-w3.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1187-worktrees-modal` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/worktrees-vault-1184-1004-w3-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/worktrees-vault-1184-1004-w3-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/worktrees-vault-1184-1004-w3-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-worktrees-vault-1184-1004-w3-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/worktrees-vault-1184-1004-w3_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-cli/src/mutate.rs` | 1 |
| `crates/ralphy-cli/src/mutate/worktree_origin.rs` | 1 |
| `crates/ralphy-cli/src/mutate/worktree_gc.rs` | 1 |
| `crates/ralphy-core/src/agent_worktrees.rs` | 1 |
| `crates/ralphy-core/src/agent_worktrees/remove_one.rs` | 1 |
| `crates/ralphy-cli/tests/verbs/worktree_origin.rs` | 1 |
| `crates/ralphy-cli/tests/verbs/main.rs` | 1 |
| `crates/ralphy-daemon/src/dispatch/verb.rs` | 2 |
| `crates/ralphy-daemon/src/dispatch/argv.rs` | 2 |
| `crates/ralphy-daemon/src/dispatch/tests.rs` | 2 |
| `crates/ralphy-daemon/src/session/manager.rs` | 2 |
| `crates/ralphy-daemon/src/session/manager/worktree_origin.rs` | 2 |
| `crates/ralphy-daemon/src/session/manager/pump.rs` | 2 |
| `crates/ralphy-daemon/src/worktree_notices.rs` | 2 |
| `crates/ralphy-daemon/src/worktree_gc.rs` | 2 |
| `crates/ralphy-daemon/src/lib.rs` | 2 |
| `crates/ralphy-daemon/src/serve.rs` | 2 |
| `crates/ralphy-daemon/src/attention.rs` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` | 2 |
| `crates/ralphy-daemon/ui-tests/wb-attention.test.mjs` | 2 |
| `crates/ralphy-daemon/tests/worktree_console_origin.rs` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-project-row.part.html` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-project.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.part.html` | 3 |
| `crates/ralphy-daemon/assets/ui/index.html` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-settings.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-settings-worktree.ts` | 3 |
| `crates/ralphy-daemon/ui-tests/wb-worktrees-dialog.test.mjs` | 3 |
| `crates/ralphy-daemon/ui-tests/index.mjs` | 3 |
| `docs/design-system/dropdown.md` | 3 |
| `docs/ARCHITECTURE.md` | 3 |
| `tests/browser/worktree/wb_worktrees_modal_1187.py` | 3 |
| `changelog.d/1187.md` | 3 |

## End-to-end verification (after final stage)
Manual, for the operator after the merge and `scripts/update-ralphy.ps1 -Yes`: in a console of a project, `git
worktree add ../x` gives a notice when the console closes; the project's `⋯` → Worktrees lists it with the console as
origin.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The CLI records a console's trees and removes one tree | judgment | extended | opus | 7/7 | cefcd637 | green | stage-1-report |
| 2 | The daemon follows console trees and runs the collector | judgment | extended | opus | 7/7 | 094f4601 | green | stage-2-report |
| 3 | The project menu and the Worktrees modal | standard | extended | sonnet | 10/10 | 2162031f | green | stage-3-report |

Ruled at Stage 3: the remove confirmation names the path and what the tree's state would lose (no file list).
Reviewer (light): pass-with-fixes, fix c7569b5e (plain notice words, help text, `spawn` reports `error` when its
channel closes early), report `docs/plans/reports/worktrees-vault-1184-1004-w3_reviewer_001.md`. Final: `gate --fast`
green, daemon suite 1486 passed, doctests green, `verify-all` 3/3 green.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The CLI records a console's trees and removes one tree on request
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A removal that may drop changes after a confirmation: the refusals (Checkout, operator, live
origin) protect the operator's work.
<!-- STAGE 1: size -->
**Size:** ~20k tokens (`mutate.rs`, `mutate/worktree_gc.rs`, `agent_worktrees.rs`, `tests/verbs/checkouts.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1187
<!-- STAGE 1: scope -->
**Scope:** The CLI records a console's trees by origin and removes one Agent worktree on request.
**Commit subject:** `feat(cli): worktree origin start and end, and gc of one tree on request`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-cli/src/mutate.rs` - `WorktreeCommand::Origin(..)`; `WorktreeGcArgs` gains `--path` and `--discard`
- `crates/ralphy-cli/src/mutate/worktree_origin.rs` - new: `origin start` and `origin end`
- `crates/ralphy-cli/src/mutate/worktree_gc.rs` - `--path` and `--discard`
- `crates/ralphy-core/src/agent_worktrees.rs` - `pub use remove_one::{remove_one, Discard}`
- `crates/ralphy-core/src/agent_worktrees/remove_one.rs` - new: the removal of one tree, by `## Context`
- `crates/ralphy-cli/tests/verbs/worktree_origin.rs` - new: CLI tests of `origin` and `gc --path`
- `crates/ralphy-cli/tests/verbs/main.rs` - one `mod worktree_origin;` line

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.7 first, driving the binary on temp repos.
2. `remove_one(start, path, Discard)`: refuse a Checkout, a tree of the operator, a live origin; without
   `Discard::Yes` call W1's safe removal; with it, `git worktree remove --force <file path>` then `branch -d` for a branch
   the agent created.
3. The two `origin` verbs over W1's `open_origin` and `close_origin`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(origin_end_lists_a_tree_made_since_origin_start)'`
  Claim: `origin end` prints exactly the one tree added after `origin start`
- C1.2 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(origin_end_marks_a_tree_outside_the_primary)'`
  Claim: a tree in a sibling dir is printed with `outside_root: true`
- C1.3 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(gc_path_refuses_a_tree_of_the_operator)'`
  Claim: `gc --path` on a tree no origin made exits non-zero and the tree stays
- C1.4 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(gc_path_refuses_a_checkout)'`
  Claim: `gc --path` on a Checkout exits non-zero
- C1.5 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(gc_path_without_discard_keeps_a_tree_with_changes)'`
  Claim: without `--discard` a tree with one changed file stays and the reason is `pending changes`
- C1.6 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(gc_path_with_discard_removes_it_and_keeps_an_unmerged_branch)'`
  Claim: with `--discard` the tree is gone and its unmerged branch still exists
- C1.7 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(gc_path_refuses_a_tree_whose_origin_is_live)'`
  Claim: a tree whose origin is open with a live owner pid is refused
Verify script: `docs/plans/worktrees-vault-1184-1004-w3-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The daemon follows console trees, runs the collector and lists the findings
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Hooks in the console lifecycle and at daemon start must never delay or fail a console, and a new
attention source crosses the daemon/page contract.
<!-- STAGE 2: size -->
**Size:** ~45k tokens (`session/manager.rs`, `pump.rs`, `attention.rs`, `attention/tick.rs`, `dispatch/argv.rs`,
`serve.rs`, `oneshot/collect.rs`, `wb-attention-kinds.ts`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1187
<!-- STAGE 2: scope -->
**Scope:** The daemon records each console's trees, collects at console end and daemon start, and shows trees left
outside or kept on the attention list.
**Commit subject:** `feat(daemon): consoles record their agent worktrees and the collector runs at console end`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/dispatch/verb.rs` - `Verb::WorktreeGc` (`worktree.gc`, Spawn)
- `crates/ralphy-daemon/src/dispatch/argv.rs` - `worktree_gc_argv` with the closed params
- `crates/ralphy-daemon/src/dispatch/tests.rs` - the new verb's rows in the registry tests
- `crates/ralphy-daemon/src/session/manager.rs` - no split: two calls into `worktree_origin` (492 → at most 495)
- `crates/ralphy-daemon/src/session/manager/worktree_origin.rs` - new: spawns `origin start` / `origin end` + `gc`
- `crates/ralphy-daemon/src/session/manager/pump.rs` - one call in `retire`
- `crates/ralphy-daemon/src/worktree_notices.rs` - new: the in-memory notices per repo, filled from the JSON replies
- `crates/ralphy-daemon/src/worktree_gc.rs` - new: the collector of each reachable registered repo at daemon start
- `crates/ralphy-daemon/src/lib.rs` - the two `mod` lines
- `crates/ralphy-daemon/src/serve.rs` - one call to `worktree_gc::collect_registered` (447 lines)
- `crates/ralphy-daemon/src/attention.rs` - `Kind::WorktreeOutside`, `Kind::WorktreeKept` and the notices source
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - the two kinds' text, action (`none`) and dot
- `crates/ralphy-daemon/ui-tests/wb-attention.test.mjs` - the row of a worktree notice
- `crates/ralphy-daemon/tests/worktree_console_origin.rs` - new: live loopback daemon test

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the tests of C2.1–C2.7 first (FakeSpawner for the argv; the loopback daemon test runs `git worktree add
   <sibling>` itself between console start and close).
2. The verb and its argv; the origin calls (skip a console whose repo is `~`; never block the console: spawn on a
   task, log a failure with context).
3. The notices and the two kinds on both sides; the collector at daemon start.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_worktree_gc_verb_spawns_gc_with_closed_params)'`
  Claim: `worktree.gc` with `path`, `discard`, `dryRun` gives `worktree gc --format json --path <p> --discard --dry-run`; any other param is refused
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_console_records_its_origin_at_start_and_end)'`
  Claim: a console of a registered repo spawns `origin start` at start, then `origin end` and `gc` at end
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_console_in_the_home_folder_records_nothing)'`
  Claim: a console with repo `~` spawns no `worktree` command
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(daemon_start_collects_each_reachable_registered_repo)'`
  Claim: two reachable repos and one unreachable give exactly two `worktree gc` spawns
- C2.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_tree_left_outside_by_a_console_is_an_attention_notice)'`
  Claim: after the console closes, `GET /api/attention` has one `worktree-outside` item naming the path
- C2.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_kept_tree_is_an_attention_notice_with_its_reason)'`
  Claim: a `gc` reply with one kept tree gives one `worktree-kept` item whose detail is its reason
- C2.7 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a worktree notice names its path and opens nothing)`
  Claim: a `worktree-outside` row shows the path and its action is `none`
Verify script: `docs/plans/worktrees-vault-1184-1004-w3-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The project menu and the Worktrees modal
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** A new modal from listed components, with confirmations that guard data; the settings file must be
split first.
<!-- STAGE 3: size -->
**Size:** ~40k tokens (`wb-project-row.part.html`, `wb-project.ts`, `wb-checkouts-store.ts`, `wb-settings.ts`,
`wb-branch-dialog.*`, its test, `dropdown.md`, `modal.md`, `wb-modals-store.ts`)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1187
<!-- STAGE 3: scope -->
**Scope:** Each project row has a `⋯` menu with Worktrees, which opens a modal that lists, removes and cleans trees,
and the repo setting is in the repo settings.
**Commit subject:** `feat(ade): the project menu opens the Worktrees modal`

<!-- STAGE 3: files -->
**Files:**
- Consequences ruled by the parent: `crates/ralphy-daemon/ui-tests/harness.mjs` (`MODULE_COMPONENTS`),
  `crates/ralphy-daemon/assets/ui/main.ts` (`Alpine.data`), `crates/ralphy-daemon/src/tests/shell_modules.rs`,
  `crates/ralphy-daemon/assets/ui/globals.d.ts` (the `trees` field), `crates/ralphy-daemon/assets/ui/styles/04-canvas.css`
  and `crates/ralphy-daemon/assets/ui/styles/08-modals.css` (menu placement, modal width)
- `crates/ralphy-daemon/assets/ui/wb-project-row.part.html` - the `⋯` button (Lucide `ellipsis`) and the dropdown with Worktrees
- `crates/ralphy-daemon/assets/ui/wb-project.ts` - the menu's open state and the finished count, one call each
- `crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.ts` - new: the modal: list, Remove, Clean finished, confirmations
- `crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.part.html` - new: the modal markup, bindings only
- `crates/ralphy-daemon/assets/ui/index.html` - one `<!-- part: wb-worktrees-dialog.part.html -->` line
- `crates/ralphy-daemon/assets/ui/wb-settings.ts` - split first (489 lines): the worktree section's items move out
- `crates/ralphy-daemon/assets/ui/wb-settings-worktree.ts` - new: the moved items plus `worktree.allow_outside`
- `crates/ralphy-daemon/ui-tests/wb-worktrees-dialog.test.mjs` - new: the modal's tests
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new test file
- `docs/design-system/dropdown.md` - the project menu as a use of the dropdown
- `docs/ARCHITECTURE.md` - §7 row of working trees: no longer planned
- `tests/browser/worktree/wb_worktrees_modal_1187.py` - new: browser check of the menu and the modal
- `changelog.d/1187.md` - one sentence: a Worktrees list per project, with cleanup

<!-- STAGE 3: order -->
**Order of operations:**
1. Split `wb-settings.ts` (its own commit, no behavior change).
2. Write the UI tests of C3.1–C3.8 first (`ui-tests` harness, fixtures from the CLI's JSON).
3. The menu, the modal (rows from `worktree.list`'s `trees`; Remove and Clean finished send `worktree.gc`;
   `askConfirm()` with the lost changes or commits before `discard`).
4. The setting item; the design-system line; the §7 row; the changelog fragment.
5. Write and run the browser check against a scratch daemon (Global conventions); save one screenshot.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the project menu shows Worktrees with the finished count)`
  Claim: with 2 finished trees the menu item reads `Worktrees` with the badge `2`
- C3.2 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the worktrees list shows path kind origin and state for each tree)`
  Claim: each of 4 fixture trees shows its path, kind, origin and state
- C3.3 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: remove on a finished tree runs at once)`
  Claim: Remove on a finished tree sends `worktree.gc` with its path and no confirmation
- C3.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: remove on a tree with changes asks first and names what would be lost)`
  Claim: the confirmation names the tree's path and what would be lost by its state (uncommitted changes for
  `pending-changes`, commits no branch holds for `unique-commits`); `discard` is sent only after yes (parent ruling
  2026-12-10: ADR-0100 D12 wording; no file or commit list exists in the inventory)
- C3.5 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a tree of the operator has no remove)`
  Claim: an `operator` row renders no Remove button
- C3.6 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: remove is off for a tree whose origin is live, with the reason)`
  Claim: an `origin-live` row has Remove disabled and its title gives the reason
- C3.7 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: clean finished removes every finished tree)`
  Claim: Clean finished (2) sends one `worktree.gc` with no path
- C3.8 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the setting allow agent worktrees outside the project is in the repo settings)`
  Claim: the settings list has the `worktree.allow_outside` item
- C3.9 · Proof: `python tests/browser/worktree/wb_worktrees_modal_1187.py`
  Claim: in a real browser the menu opens the modal and a finished tree's Remove empties its row
- C3.10 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragment `changelog.d/1187.md` passes the changelog check
Verify script: `docs/plans/worktrees-vault-1184-1004-w3-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** the operator looks at the menu and the modal in the pull request's screenshot.
<!-- END STAGE 3 -->
---
