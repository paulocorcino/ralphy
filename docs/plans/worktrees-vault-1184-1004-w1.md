# Agent worktrees 1/3: inventory, origin record, safe removal and worktree gc (#1185) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/worktrees-vault-1184-1004-w1.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/worktrees-vault-1184-1004-w1-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/worktrees-vault-1184-1004-w1.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/worktrees-vault-1184-1004-w1.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/worktrees-vault-1184-1004-w1-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/worktrees-vault-1184-1004-w1/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/worktrees-vault-1184-1004-w1.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/worktrees-vault-1184-1004-w1.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close worktrees-vault-1184-1004-w1 with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # public contract: the list JSON, the gc verb, the origin record file and a
  settings key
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
`chore(plans): land worktrees-vault-1184-1004-w1 staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase W1 of program `worktrees-vault-1184-1004`, issue #1185 (epic #1184). Decision: ADR-0100 (proposed), D1–D11;
term **Agent worktree** in CONTEXT.md. Base: the tip of phase P0; branch `feat/1185-agent-worktree-inventory`.
Phases W2 and W3 start from this phase's tip.

Facts read by the planner on 2026-12-09:
- `crates/ralphy-core/src/checkouts.rs` (471 lines) holds `parse_porcelain` (crate-private; its `Entry` keeps
  `locked: bool` but drops the lock reason), `select_workbench`, `entries`, and `pub fn remove(start, name)` with its
  gates (found, not locked, folder exists, `git::is_clean_ignoring_ralphy`, `unlink_shares`, `git worktree remove`
  without `--force`, `branch -d` with `RemoveError::BranchKept`). Its tests: `checkouts/tests.rs` (401) and
  `checkouts/tests/remove.rs` (161, `remove_applies_the_gates_in_order`).
- `ralphy_proc_util::pid::pid_is_alive(pid)` exists, and core already depends on `ralphy-proc-util`.
- The queue run: `runner.rs::run_queue_with` calls `prepare_branch` before its loop and `close_branch` after it; git
  goes through `trait Repo` (`repo.rs`, default methods), with `FakeRepo` in `runner/tests.rs`. The agent port has
  `fn name(&self) -> &'static str` (`agent.rs`): the origin's vendor is that string, so no vendor name is written in
  core (ADR-0100 D14).
- The precedent of a record in `.ralphy/` is `cmdcost.rs` (`.ralphy/cmd-costs.json`: load fails open to a default,
  save is pretty JSON). The repo settings are `.ralphy/settings.json` (`settings.rs`, `WorktreeSettings { copy, share }`).
- `ralphy worktree list --format json` prints core's `Listing` (`primary`, `worktrees`); the ADE's
  `wb-checkouts-store.ts` reads it, so those two fields keep their shape.

Decisions taken in planning (the issue does not settle them):
- **Module:** `ralphy_core::agent_worktrees`, beside `checkouts`; it reuses `checkouts`' parser (made to keep the lock
  reason) and the one safe removal (D11).
- **An origin has ended** when it is no longer open in the record, or when the process that opened it (`owner_pid`)
  is dead. A queue run opens `run:<run id>` with its own pid; W3's console opens `console:<id>` with the daemon's
  pid, so a daemon restart ends its consoles' origins. This is D9a's own liveness rule, applied to origins.
- **A branch the agent created** is one that did not exist when the origin opened: the open snapshot keeps the branch
  names too. The collector deletes only such a branch, with `branch -d`.
- **Unique commits** are the commits of the tree's HEAD found on no other branch and no remote-tracking branch
  (`git rev-list <head> --not --exclude=refs/heads/<own branch> --branches --remotes`, non-empty).
- **The repo setting** is `worktree.allow_outside` (bool, absent means off) in `.ralphy/settings.json`. This phase
  stores it and shows it in `ralphy config`; W2 makes it change the guard and the run.

Out of scope: the guard and the end-of-item check (W2), consoles and the ADE (W3), the Cursor and Kimi hooks.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C2.5 (an unreadable lock reason counts as alive); C4.5 (`config set worktree.allow_outside` takes only
  `true`/`false`, as every bool key does)
- failure modes: C1.1, C3.2 (each refusal keeps the tree and names its reason)
- idempotency / retry: C3.5 (`--dry-run` changes nothing); a second `gc` finds nothing left to remove
- authorization: not in scope — the CLI runs as the operator; `worktree gc` takes the run lock as `add` and `remove`
  do (`guard_run_lock`)
- concurrency / ordering: C2.7 (two overlapping origins both record a tree); the record is written whole by temp file
  and rename
- data lifecycle: C2.6 (an entry whose tree git no longer lists is dropped); C3.4 (a gone folder is pruned)
- external-dependency failure: existing: every git call returns its error with context; C1.1
- state transitions: C2.4 (finished, pending changes, unique commits, live lock), C3.3 (dead lock: unlock then remove)
- observability: C4.3 (`worktree list` shows kind, origin and state); C3.2 (each kept tree carries its reason)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The origin record `.ralphy/agent-worktrees.json`** — shape: `{"version": 1, "open": {"run:<id>": {"vendor": "<name>",
  "owner_pid": 1234, "started": "<RFC 3339>", "trees": ["<abs path>"], "branches": ["<name>"]}}, "trees": {"<abs path>":
  [{"origin": "run:<id>", "vendor": "<name>", "created": "<RFC 3339>", "branch_created": true}]}}`, written whole
  (temp file and rename), read fail-open as empty. Rejected: a list kept by Ralphy of every tree — D2 keeps git's list
  as the only list; a record in the daemon's store — a queue run has no daemon.
- **`ralphy worktree list --format json` gains `trees`** — shape: the old `primary` and `worktrees` fields unchanged,
  plus `"trees": [{"path", "kind": "primary"|"checkout"|"agent-worktree"|"operator", "branch", "origins": [...],
  "state": "finished"|"pending-changes"|"unique-commits"|"locked-live"|"origin-live"|"not-agent", "outside_root": bool}]`.
  Rejected: changing the shape of `worktrees` — `wb-checkouts-store.ts` reads it.
- **`ralphy worktree gc [--dry-run] [--format json]`** — shape: text one line per tree (`removed`, `pruned`, `kept:
  <reason>`); JSON `{"removed": [...], "pruned": [...], "kept": [{"path", "reason"}]}`. Rejected: `ralphy gc` at the
  top level — the issue and ADR-0100 D10 name `worktree gc`.
- **Settings key `worktree.allow_outside`** — shape: `Option<bool>` in `WorktreeSettings`, dotted key in `ralphy config
  set`. Rejected: a key in the daemon's registry — the run reads `.ralphy/settings.json` and has no daemon.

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
- Git test repos: tests build real repos in `tempfile` dirs with `git init` and a local `user.name`/`user.email`; a
    tree outside the root is a sibling temp dir, never a path next to the phase tree.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Checkout**, **Agent worktree**, the
  **primary**, **Vault**, **Vault entry**, **Vault secret**, **peer**; a tree no agent made is a tree of the
  operator). `ralphy-core` stays vendor-free (no vendor name in core strings either, ADR-0100 D14). The public Rust
  API of each crate keeps its paths (add or re-export, never move). The ADR-0040 vendor inventory does not change.
  Where the code and the ADR differ, the ADR wins unless this plan records an amendment.
- Commit style: one commit per stage, holding the code and its report
  `worktrees-vault-1184-1004-w1-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:`
  line says `split first` makes that split commit before its stage commit, with the subject
  `refactor(<crate>): split <file> by <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME
  $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no
  trailer). The body carries one `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is `git worktree add C:/Dev/ralphy/.claude/worktrees/worktrees-vault-1184-1004-w1 -b
  feat/1185-agent-worktree-inventory refactor/verb-registry-room`, made by the parent before Stage 1; the plan and the
  verify scripts are tracked, so the tree has them. Every shell in the tree runs with `CARGO_TARGET_DIR` unset (cargo
  then builds in `<tree>/target`; the verify scripts set it so), so two phases never share a target dir and a test
  never runs the binary of another tree. A stage isolated inside the phase gets its own worktree from the phase
  branch, with the same rule.
- Shared runtime: no test binds a fixed port: a daemon a test starts binds `127.0.0.1:0` or a port it finds free, with
  its own temp `RALPHY_DAEMON_DIR`, and is stopped through its handle. No proof touches `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Agent worktrees 1/3: inventory, origin record, safe removal and worktree gc (#1185).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/worktrees-vault-1184-1004-w1.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1185-agent-worktree-inventory` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/worktrees-vault-1184-1004-w1-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/worktrees-vault-1184-1004-w1-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/worktrees-vault-1184-1004-w1-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-worktrees-vault-1184-1004-w1-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/worktrees-vault-1184-1004-w1_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-core/src/checkouts.rs` | 1 |
| `crates/ralphy-core/src/checkouts/remove.rs` | 1 |
| `crates/ralphy-core/src/checkouts/tests.rs` | 1 |
| `crates/ralphy-core/src/checkouts/tests/remove_tree.rs` | 1 |
| `crates/ralphy-core/src/lib.rs` | 2 |
| `crates/ralphy-core/src/agent_worktrees.rs` | 2, 3 |
| `crates/ralphy-core/src/agent_worktrees/record.rs` | 2 |
| `crates/ralphy-core/src/agent_worktrees/state.rs` | 2 |
| `crates/ralphy-core/src/agent_worktrees/tests.rs` | 2, 3 |
| `crates/ralphy-core/src/agent_worktrees/collect.rs` | 3 |
| `crates/ralphy-core/src/agent_worktrees/tests/collect.rs` | 3 |
| `crates/ralphy-core/src/repo.rs` | 3 |
| `crates/ralphy-core/src/runner.rs` | 3 |
| `crates/ralphy-core/tests/queue/agent_worktree.rs` | 3 |
| `crates/ralphy-core/tests/queue/main.rs` | 3 |
| `crates/ralphy-cli/src/mutate.rs` | 4 |
| `crates/ralphy-cli/src/mutate/worktree_gc.rs` | 4 |
| `crates/ralphy-core/src/settings.rs` | 4 |
| `crates/ralphy-cli/src/config.rs` | 4 |
| `crates/ralphy-cli/src/config/write.rs` | 4 |
| `crates/ralphy-cli/src/config/view.rs` | 4 |
| `crates/ralphy-cli/tests/verbs/worktree_gc.rs` | 4 |
| `crates/ralphy-cli/tests/verbs/main.rs` | 4 |
| `changelog.d/1185.md` | 4 |

## End-to-end verification (after final stage)
Manual, for the operator after the merge: `ralphy worktree list` and `ralphy worktree gc --dry-run` in this repo list
the trees under `.claude/worktrees/` and `C:/Dev/ralphy-pr-1132-1137` as trees of the operator and remove nothing.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | One safe removal by path | judgment | extended | opus | 4/4 | 83eb3831 | green | stage-1-report |
| 2 | Inventory and origin record | judgment | extended | opus | 8/8 | 411a739e | green | stage-2-report |
| 3 | The collector and the queue run | judgment | extended | opus | 8/8 | 1276ff78 | green | stage-3-report |
| 4 | worktree gc, list, setting | standard | standard | sonnet | 7/7 | 3c870052 | green | stage-4-report |

Final gates: Windows suite 4034 passed, doctests, `changelog --check`, `verify-all` all green. Reviewer (light):
pass-with-fixes, `docs/plans/reports/worktrees-vault-1184-1004-w1_reviewer_001.md`; fix 9cc4549f, then Stage 4
proofs 13/13 and the Windows suite 4035 passed.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - One safe removal by path, shared with the Checkout removal
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Cuts `checkouts::remove` into a removal by path that ADR-0100 D11 makes the one rule, with no
change to its behavior, its errors or its public API.
<!-- STAGE 1: size -->
**Size:** ~15k tokens (`checkouts.rs`, `checkouts/tests.rs`, `checkouts/tests/remove.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1185
<!-- STAGE 1: scope -->
**Scope:** One safe removal by path (clean tree, no `--force`, `branch -d`) serves the Checkout removal, and the
porcelain parser keeps the lock reason.
**Commit subject:** `refactor(core): one safe removal of a working tree by path`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-core/src/checkouts.rs` - split first (471 lines): `remove` and its helpers move to `checkouts/remove.rs`; `pub use` keeps the paths
- `crates/ralphy-core/src/checkouts/remove.rs` - new: `remove` by name, and `pub(crate) fn remove_tree(primary, path, branch)` by path, which it calls
- `crates/ralphy-core/src/checkouts/tests.rs` - one `mod remove_tree;` line; `parse_porcelain_keeps_the_lock_reason`
- `crates/ralphy-core/src/checkouts/tests/remove_tree.rs` - new: the tests of `remove_tree` by path

<!-- STAGE 1: order -->
**Order of operations:**
1. Split: move `remove` and the helpers only it uses to `checkouts/remove.rs`, no behavior change (its own commit).
2. Write `parse_porcelain_keeps_the_lock_reason` and `remove_tree_refuses_a_dirty_tree_by_path` first.
3. `Entry` gains `lock_reason: Option<String>` (`locked <reason>`; a bare `locked` gives `None`).
4. Cut `remove_tree(primary, path, branch: Option<&str>) -> Result<(), RemoveError>` out of `remove`: folder exists,
   clean tree, `unlink_shares`, `git worktree remove` without `--force`, then `branch -d` when a branch is given.
   `remove` keeps its own gates (found by name, not locked) and calls it.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(remove_tree_refuses_a_dirty_tree_by_path)'`
  Claim: `remove_tree` on a tree with one untracked file returns `RemoveError::Dirty`, and the folder is still there
- C1.2 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(parse_porcelain_keeps_the_lock_reason)'`
  Claim: a `locked claude session x (pid 4242)` record gives `lock_reason` `claude session x (pid 4242)`
- C1.3 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(remove_applies_the_gates_in_order)'`
  Claim: the Checkout removal test passes unchanged (gates in order: not found, locked, dirty, removed)
- C1.4 · Proof: `grep -nE '"--force"|"-D"' crates/ralphy-core/src/checkouts/remove.rs (none)`
  Claim: the safe removal names neither `--force` nor `-D`
Verify script: `docs/plans/worktrees-vault-1184-1004-w1-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The inventory of working trees and the origin record
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A new persisted record and the rules of D5, D7, D8 and D9a: what counts as finished decides which
trees the collector may delete.
<!-- STAGE 2: size -->
**Size:** ~21k tokens (`checkouts.rs`, `cmdcost.rs` for the record precedent, `proc-util/pid.rs`, `lib.rs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1185
<!-- STAGE 2: scope -->
**Scope:** Core lists every working tree of a repo with its kind, origins and state, and records the trees an origin
created.
**Commit subject:** `feat(core): an inventory of working trees and the record of their origin`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-core/src/lib.rs` - `pub mod agent_worktrees;`
- `crates/ralphy-core/src/agent_worktrees.rs` - new: `Tree`, `TreeKind`, `TreeState`, `Origin`, `inventory(start)`, `open_origin`, `close_origin`
- `crates/ralphy-core/src/agent_worktrees/record.rs` - new: the record file, read fail-open, written whole
- `crates/ralphy-core/src/agent_worktrees/state.rs` - new: pending changes, unique commits, lock liveness, outside root
- `crates/ralphy-core/src/agent_worktrees/tests.rs` - new: tests against real git repos in `tempfile`

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the tests of C2.1–C2.8 first, each against a real repo in a temp dir.
2. `state.rs`: `pending_changes` (`git::is_clean_ignoring_ralphy`), `unique_commits` (the `rev-list` of Context),
   `lock_is_live` (the `pid <n>` of the lock reason through `pid_is_alive`; no readable pid means alive),
   `outside_root` (canonical path not under the canonical primary).
3. `record.rs` and the public functions, by the record door of `## One-way doors`.
4. `inventory`: the first entry is the primary; `select_workbench` names the Checkouts; a tree with an origin in the
   record is an Agent worktree; any other tree belongs to the operator (D7).

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(inventory_sorts_checkout_agent_and_operator_trees)'`
  Claim: a repo with one Checkout, one recorded tree and one tree made by hand lists the kinds `checkout`, `agent-worktree` and `operator`
- C2.2 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(a_closed_origin_records_only_new_trees_that_are_not_checkouts)'`
  Claim: open `run:r1`, add one tree and one Checkout, close: exactly one tree is recorded, with origin `run:r1`
- C2.3 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(a_tree_made_by_hand_has_no_origin)'`
  Claim: a tree added outside any open origin has an empty `origins` list
- C2.4 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(states_name_changes_commits_live_locks_and_finished_trees)'`
  Claim: a table of 4 trees gives `pending-changes`, `unique-commits`, `locked-live` and `finished`
- C2.5 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(an_unreadable_lock_reason_counts_as_alive)'`
  Claim: a lock reason with no `pid <n>` gives `locked-live`
- C2.6 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(a_record_entry_whose_tree_git_no_longer_lists_is_dropped)'`
  Claim: after `git worktree remove` by hand, the next write of the record holds no entry for that path
- C2.7 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(two_overlapping_origins_both_record_the_tree)'`
  Claim: a tree made while `run:r1` and `console:c1` are both open has both origins
- C2.8 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(a_tree_outside_the_primary_root_is_marked_outside)'`
  Claim: a tree in a sibling dir has `outside_root: true`; one under `<primary>/.claude/worktrees/` has `false`
Verify script: `docs/plans/worktrees-vault-1184-1004-w1-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The collector, and the queue run records and collects its trees
<!-- STAGE 3: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** The collector deletes trees: the gates of D9 and D9a must hold for every case, and the queue run
gains two calls behind `trait Repo` that its fakes must not feel.
<!-- STAGE 3: size -->
**Size:** ~30k tokens (`runner.rs`, `queue_run.rs`, `repo.rs`, `runner/tests.rs`, `runner/tests/queue_run.rs`, the
queue harness)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1185
<!-- STAGE 3: scope -->
**Scope:** A collector removes finished Agent worktrees and reports kept ones, and a queue run records its trees and
collects when it ends.
**Commit subject:** `feat(core): the collector of finished agent worktrees runs when a queue run ends`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-core/src/agent_worktrees/collect.rs` - new: `collect(start, Mode::{Apply, DryRun}) -> CollectReport`
- `crates/ralphy-core/src/agent_worktrees.rs` - `pub use collect::{collect, CollectReport, KeepReason, Mode}`
- `crates/ralphy-core/src/agent_worktrees/tests/collect.rs` - new: the collector's tests; `mod` line in `tests.rs`
- `crates/ralphy-core/src/agent_worktrees/tests.rs` - one `mod collect;` line
- `crates/ralphy-core/src/repo.rs` - default methods `open_worktree_origin` and `close_worktree_origin_and_collect`
- `crates/ralphy-core/src/runner.rs` - opens `run:<run id>` after `prepare_branch`; closes and collects after the loop
- `crates/ralphy-core/tests/queue/agent_worktree.rs` - new: queue runs whose scripted agent makes a tree
- `crates/ralphy-core/tests/queue/main.rs` - one `mod agent_worktree;` line

<!-- STAGE 3: order -->
**Order of operations:**
1. Write the tests of C3.1–C3.5 and C3.7–C3.8 first.
2. `collect`: for each Agent worktree, `finished` → `remove_tree` (after `git worktree unlock` when its lock names a
   dead pid) and `branch -d` only for a branch the agent created; a folder that is gone → `git worktree prune`;
   anything else → `kept` with its `KeepReason` (`PendingChanges`, `UniqueCommits`, `LockedLive`, `OriginLive`,
   `Checkout`, `Operator`). `DryRun` computes the same report and runs no command that changes the repo.
3. `Repo` default methods call the real functions; `FakeRepo` inherits the defaults or overrides them to no-ops, so
   the existing runner tests stay unchanged.
4. `run_queue_with`: open after `prepare_branch`, close and collect after the loop and before `close_branch`; a
   failure of either is logged with context and does not fail the run.
5. Learned in Stage 1 (83eb3831): `checkouts::remove_tree(primary, path, branch)` returns `anyhow::Result<()>`, a
   refusal is a `RemoveError` to downcast; it returns `NotFound` when the folder is gone, so prune such a tree first;
   its `BranchKept` text names the folder, not the branch: the collector's report names the branch itself.
6. Learned in Stage 2 (411a739e): `agent_worktrees::Tree` has no lock reason and no `prunable` flag; read them from
   the crate-private `checkouts::entries`. Unique commits use `--exclude=` with the bare branch name (no `refs/heads/`), as fixed there.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(collect_removes_a_finished_tree_and_its_merged_branch)'`
  Claim: a finished Agent worktree on a merged branch the agent created is gone, and so is the branch
- C3.2 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(collect_keeps_each_unfinished_tree_with_its_reason)'`
  Claim: a table of 5 trees (changes, unique commit, live lock, Checkout, operator) is kept, each with its reason
- C3.3 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(collect_unlocks_and_removes_a_tree_locked_by_a_dead_process)'`
  Claim: a tree locked as `(pid <pid of an exited child>)` is unlocked and removed
- C3.4 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(collect_prunes_a_tree_whose_folder_is_gone)'`
  Claim: after the tree's folder is deleted, `git worktree list` no longer names it
- C3.5 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(a_dry_run_removes_nothing_and_lists_what_it_would_remove)'`
  Claim: with `Mode::DryRun` the finished tree is still on disk and listed under `removed`
- C3.6 · Proof: `grep -nE '"--force"|"-D"' crates/ralphy-core/src/agent_worktrees/ (none)`
  Claim: no file of `agent_worktrees` names `--force` or `-D`
- C3.7 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(a_queue_run_records_the_tree_its_agent_made_with_the_run_as_origin)'`
  Claim: after a run whose agent made one tree, the record names it with origin `run:<run id>`
- C3.8 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(a_queue_run_collects_a_finished_tree_when_it_ends)'`
  Claim: a clean tree on a merged branch made during the run is gone when the run returns
Verify script: `docs/plans/worktrees-vault-1184-1004-w1-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - worktree gc, the richer list, and the repo setting
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** CLI wiring of the core functions and one settings key through the existing config verbs.
<!-- STAGE 4: size -->
**Size:** ~30k tokens (`mutate.rs`, `settings.rs`, `config.rs`, `config/write.rs`, `config/view.rs`,
`tests/verbs/checkouts.rs`)
**Depends on:** Stage 3
<!-- STAGE 4: items -->
**Items:** #1185
<!-- STAGE 4: scope -->
**Scope:** `ralphy worktree gc [--dry-run]` collects, `worktree list --format json` shows every tree, and
`worktree.allow_outside` is a repo setting.
**Commit subject:** `feat(cli): ralphy worktree gc, every tree in worktree list, and the allow_outside setting`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-cli/src/mutate.rs` - `WorktreeCommand::Gc(WorktreeGcArgs)` and its dispatch line
- `crates/ralphy-cli/src/mutate/worktree_gc.rs` - new: the `gc` command and the `trees` field of `list --format json`
- `crates/ralphy-core/src/settings.rs` - `WorktreeSettings.allow_outside: Option<bool>`
- `crates/ralphy-cli/src/config.rs` - `worktree.allow_outside` in `SUPPORTED_KEYS` and the help text
- `crates/ralphy-cli/src/config/write.rs` - set and unset of the key
- `crates/ralphy-cli/src/config/view.rs` - the key in the text and JSON views
- `crates/ralphy-cli/tests/verbs/worktree_gc.rs` - new: the CLI tests of `gc` and `list`
- `crates/ralphy-cli/tests/verbs/main.rs` - one `mod worktree_gc;` line
- `changelog.d/1185.md` - one sentence: finished agent worktrees are listed and collected

<!-- STAGE 4: order -->
**Order of operations:**
0. Learned in Stage 3 (1276ff78): `agent_worktrees::collect` returns `CollectReport` with `removed`, `pruned`,
   `kept`, and two more fields: `refused` (a finished tree whose removal was refused, with the error) and
   `branches_kept` (a branch `branch -d` refused). Parent ruling: `gc` prints both - text lines `refused: <error>` and
   `branch kept: <name>`, JSON keys `refused` and `branches_kept` - so nothing the collector left is silent.
1. Write the CLI tests of C4.1–C4.3 and C4.5–C4.6 first, driving the binary on temp repos.
2. Add `gc` and the `trees` field by the doors of `## One-way doors`; `gc` takes the run lock as `add` and `remove`
   do.
3. Add the setting key through settings, config, write and view.
4. Write the changelog fragment.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(worktree_gc_removes_a_finished_agent_worktree)'`
  Claim: `ralphy worktree gc` removes a finished recorded tree and prints `removed <file path>`
- C4.2 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(worktree_gc_dry_run_removes_nothing)'`
  Claim: `ralphy worktree gc --dry-run` leaves the tree on disk and lists it
- C4.3 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(worktree_list_json_gives_kind_origin_and_state_for_every_tree)'`
  Claim: `worktree list --format json` has one `trees` item per tree with `kind`, `origins` and `state`
- C4.4 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(worktree_list_prints_json_and_a_starred_primary)'`
  Claim: the old `primary` and `worktrees` fields keep their shape (the existing test passes unchanged)
- C4.5 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(allow_outside_round_trips_through_config_set_and_view)'`
  Claim: `config set worktree.allow_outside true` then `config view --format json` shows `true`
- C4.6 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(allow_outside_defaults_to_off)'`
  Claim: a `settings.json` with no key reads `allow_outside` as off
- C4.7 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragment `changelog.d/1185.md` passes the changelog check
Verify script: `docs/plans/worktrees-vault-1184-1004-w1-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none
<!-- END STAGE 4 -->
---
