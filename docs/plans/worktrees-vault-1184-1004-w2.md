# Agent worktrees 2/3: the guard and the end-of-run check (#1186) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/worktrees-vault-1184-1004-w2.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/worktrees-vault-1184-1004-w2-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/worktrees-vault-1184-1004-w2.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/worktrees-vault-1184-1004-w2.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/worktrees-vault-1184-1004-w2-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/worktrees-vault-1184-1004-w2/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/worktrees-vault-1184-1004-w2.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/worktrees-vault-1184-1004-w2.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close worktrees-vault-1184-1004-w2 with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # public contract: the guard's answer to Codex and the queue item's reason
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
`chore(plans): land worktrees-vault-1184-1004-w2 staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase W2 of program `worktrees-vault-1184-1004`, issue #1186 (epic #1184). Decision: ADR-0100 D1, D3, D4, D4a, D6.
Base: the tip of phase W1; branch `feat/1186-worktree-guard`. W3 runs beside it from W1's tip.

Facts read by the planner on 2026-12-09:
- `QueueRun::issue` (`runner/queue_run.rs`, 396 lines) runs `execute`, `stop_if_requested`, then `protocol`. The
  precedent of "the item fails, the queue goes on" is the verify gate: `emit::verify_gate_failed`, then
  `SkipReason::VerifyFailed`, then `Early::Next`. Events are messages: a `*_MSG` constant in `emit.rs` (440 lines),
  decoded in `crates/ralphy-cli/src/runstate/event.rs` (497 lines), with a roundtrip pin in
  `runstate/roundtrip/issue.rs` and the ratchet `every_decoder_arm_has_a_pin`.
- The guard: `guard/rules.rs` has the Workflow row `(?i)\bgit\s+worktree\b` (every subcommand denied) and the pin
  `the_workflow_rules_are_the_four_the_adr_names`; `guard.rs` (466) has `run_guard_hook(vendor)` with
  `GuardVendor { Claude, Antigravity }` (`cli/hook.rs`); Antigravity answers JSON (`guard/antigravity.rs`); the module
  comment at the top of `guard.rs` says the other vendor CLIs offer no `PreToolUse` equivalent. Workflow rules are
  skipped in a console the daemon marked (ADR-0093 D3): a console gets the notice of W3, not a block.
- Codex hooks are `-c hooks.<Event>=[...]` flags from `ralphy-proc-util/src/hook_form/codex.rs`
  (`codex_hook_args`); the codex adapter adds them in `build_codex_command` unless `codex_project_has_hooks`.
  `hook_form.rs` says "only exit 2 blocks", which codex-cli 0.173.0 contradicts (measured 2026-12-06, ADR-0100).
- OpenCode: `opencode_config` injects `permission.bash`, built from `DENIED_FORGE_WRITES`.
- Copilot: `build_copilot_command` passes `--allow-all-tools`; no test pins the absence of `--allow-all-paths` or
  `--allow-all`; its tests are inline in `command.rs` (468 lines).

Decisions taken in planning:
- **The end-of-item check compares with the trees at the start of the item**, not of the run: a tree an earlier item
  left (with the setting on) does not fail the next item. The list is taken right before `execute`.
- **The reason** is `SkipReason::AgentWorktreeOutside { path }`, emitted by a new `emit::agent_worktree_outside(number,
  path)`, as the verify gate does. Text a user reads: `the agent left a working tree outside the project: <file path>`.
- **The guard keeps one Workflow row for `git worktree`** (the pin of four Workflow rules stays green); the row now
  matches `add|remove|move|prune`, and an `add` whose target is inside the primary root, or any `add` when
  `worktree.allow_outside` is on, is exempted by `guard/worktree.rs`.
- **Codex gets its own guard answer**, `GuardVendor::Codex`: allow prints nothing and exits 0; deny prints
  `{"decision":"block","reason":"..."}` and exits 0. The guard rides in the same `-c hooks.PreToolUse=[...]` value as
  the status hook (a second `-c` on one key would replace the first), first in the list, and is added even when
  `codex_project_has_hooks` skips the status hooks.
- **OpenCode conflict, recorded:** ADR-0100 measured `permission.shell` on 2.3.2; the adapter injects
  `permission.bash`, which its forge denies use. The worktree rules go into the map the adapter already injects, so one
  key holds every rule; an ignored live test `debug_config_of_2x_shows_the_deny_map` (ignored; it shows the deny map, it does not prove a refusal) beside
  `a_denied_call_is_refused_under_auto_on_2x` lets the operator confirm the key. If it shows `bash` is ignored on 2.x,
  both lists move to `shell` in one follow-up.
- Cursor and Kimi get no guard here (D4a: only the end-of-item check).

Left for the operator after the merge (not authorized in this plan): the live probe of the issue on the lab repo
(`C:/Dev/FinCal`): Codex and OpenCode refuse `git worktree add ../x` in a queue run; then the Cursor probe.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C2.1 (each subcommand form, 7 rows), C2.2
- failure modes: C1.1 (the item ends non-green and names the path), C1.2 (the tree stays)
- idempotency / retry: C1.4 (a tree left by an earlier item does not fail the next one)
- authorization: C2.1–C2.5, C3.1–C3.4 (who may make a tree, per vendor)
- concurrency / ordering: existing: one item at a time in a queue run; the check runs after `stop_if_requested`
- data lifecycle: not in scope — this phase deletes nothing; the collector of W1 does
- external-dependency failure: existing: a failed `git worktree list` in the check is logged and the item goes on to
  the protocol gate (the check never turns a green item red on its own error)
- state transitions: C1.3 (the setting on turns the failure off)
- observability: C1.1 (the reason names the path), C1.5 (the event decodes)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **`ralphy hook guard --vendor codex`** — shape: a new `GuardVendor::Codex`; deny prints one JSON line
  `{"decision":"block","reason":"<text>"}` on stdout and exits 0; allow prints nothing and exits 0. Rejected: exit 2 —
  codex-cli 0.173.0 reports it as Failed and runs the command.
- **`SkipReason::AgentWorktreeOutside { path: String }` and `emit::agent_worktree_outside`** — shape: a new variant and
  a new `*_MSG` constant with its decoder arm and pin. Rejected: reusing `verify_gate_failed` — two rules that change
  for different reasons.
- **OpenCode deny patterns** — shape, added to the injected map: `git worktree remove*`, `git worktree move*`,
  `git worktree prune*`, `git worktree add ..*`, `git worktree add /*`, `git worktree add ~*`, `git worktree add ?:*`,
  each `deny`. Rejected: a resolved path rule — OpenCode matches text, not paths (ADR-0100 Context).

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
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Checkout**, **Agent worktree**, the
  **primary**, **Vault**, **Vault entry**, **Vault secret**, **peer**; a tree no agent made is a tree of the
  operator). `ralphy-core` stays vendor-free (no vendor name in core strings either, ADR-0100 D14). The public Rust
  API of each crate keeps its paths (add or re-export, never move). The ADR-0040 vendor inventory does not change.
  Where the code and the ADR differ, the ADR wins unless this plan records an amendment.
- Commit style: one commit per stage, holding the code and its report
  `worktrees-vault-1184-1004-w2-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:`
  line says `split first` makes that split commit before its stage commit, with the subject
  `refactor(<crate>): split <file> by <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME
  $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no
  trailer). The body carries one `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is `git worktree add C:/Dev/ralphy/.claude/worktrees/worktrees-vault-1184-1004-w2 -b
  feat/1186-worktree-guard feat/1185-agent-worktree-inventory`, made by the parent before Stage 1; the plan and the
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
You are executing Stage {{N}} of Agent worktrees 2/3: the guard and the end-of-run check (#1186).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/worktrees-vault-1184-1004-w2.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1186-worktree-guard` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/worktrees-vault-1184-1004-w2-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/worktrees-vault-1184-1004-w2-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/worktrees-vault-1184-1004-w2-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-worktrees-vault-1184-1004-w2-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/worktrees-vault-1184-1004-w2_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-core/src/runner/queue_run.rs` | 1 |
| `crates/ralphy-core/src/runner/queue_run/worktree_check.rs` | 1 |
| `crates/ralphy-core/src/runner/types.rs` | 1 |
| `crates/ralphy-core/src/repo.rs` | 1 |
| `crates/ralphy-core/src/emit.rs` | 1 |
| `crates/ralphy-cli/src/runstate/event.rs` | 1 |
| `crates/ralphy-cli/src/runstate/event/worktree.rs` | 1 |
| `crates/ralphy-cli/src/runstate/roundtrip/issue.rs` | 1 |
| `crates/ralphy-core/tests/queue/agent_worktree.rs` | 1 |
| `crates/ralphy-cli/src/guard.rs` | 2 |
| `crates/ralphy-cli/src/guard/answer.rs` | 2 |
| `crates/ralphy-cli/src/guard/codex.rs` | 2 |
| `crates/ralphy-cli/src/guard/rules.rs` | 2 |
| `crates/ralphy-cli/src/guard/worktree.rs` | 2 |
| `crates/ralphy-cli/src/cli/hook.rs` | 2 |
| `crates/ralphy-cli/src/guard/tests.rs` | 2 |
| `crates/ralphy-cli/src/guard/tests/worktree.rs` | 2 |
| `crates/ralphy-agent-claude/src/settings.rs` | 2 |
| `crates/ralphy-agent-claude/src/settings/tests.rs` | 2 |
| `crates/ralphy-proc-util/src/hook_form/codex.rs` | 3 |
| `crates/ralphy-proc-util/src/hook_form.rs` | 3 |
| `crates/ralphy-agent-codex/src/command.rs` | 3 |
| `crates/ralphy-agent-codex/src/command/tests.rs` | 3 |
| `crates/ralphy-agent-opencode/src/command.rs` | 3 |
| `crates/ralphy-agent-opencode/src/command/tests.rs` | 3 |
| `crates/ralphy-agent-opencode/src/command/tests/worktree.rs` | 3 |
| `crates/ralphy-agent-copilot/src/command.rs` | 3 |
| `crates/ralphy-agent-copilot/src/command/tests.rs` | 3 |
| `changelog.d/1186.md` | 3 |

## End-to-end verification (after final stage)
Manual, for the operator after the merge: the live probe of `## Context` (Codex and OpenCode in a queue run on the lab
repo), and `cargo nextest run -p ralphy-agent-opencode --locked --run-ignored only -E
'test(a_worktree_add_outside_is_refused_under_auto_on_2x)'`.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The end-of-item check | judgment | extended | opus | 5/5 | 04869c6d | green | stage-1-report |
| 2 | The guard by subcommand, Codex | critical | extended | opus | 7/7 | 7ade890d | green | stage-2-report |
| 3 | Codex, OpenCode, Copilot | standard | standard | sonnet | 5/5 | 8df3196c | green | stage-3-report |

Found at integration: the console Codex hooks got the guard (fixed in 79a6332c). Reviewer (light): pass-with-fixes,
fix 4a3ee057, report `docs/plans/reports/worktrees-vault-1184-1004-w2_reviewer_001.md`. Final: `gate --fast` green,
Windows suite 4052 passed, doctests green.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The queue run fails an item whose agent left a tree outside the project
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A new item outcome in the queue run, with an event that crosses the core/CLI decoder seam and two
near-cap files to split first.
<!-- STAGE 1: size -->
**Size:** ~45k tokens (`queue_run.rs`, `runner/types.rs`, `types.rs`, `emit.rs`, `runstate/event.rs`,
`roundtrip/issue.rs`, `repo.rs`, the queue harness)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1186
<!-- STAGE 1: scope -->
**Scope:** An item whose agent left a tree outside the primary root ends non-green with the path in its reason, unless
the repo setting allows it.
**Commit subject:** `feat(core): a queue item fails when its agent leaves a working tree outside the project`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-core/src/runner/queue_run.rs` - takes the tree list before `execute`; calls the check before `protocol`
- `crates/ralphy-core/src/runner/queue_run/worktree_check.rs` - new: the check, by the decisions of `## Context`
- `crates/ralphy-core/src/runner/types.rs` - `SkipReason::AgentWorktreeOutside { path }`
- `crates/ralphy-core/src/repo.rs` - default method `worktree_paths` (the list the check compares)
- `crates/ralphy-core/src/emit.rs` - `agent_worktree_outside(number, path)` and its `_MSG` (440 lines; adds ~8, no split)
- `crates/ralphy-cli/src/runstate/event.rs` - split first (497 lines): one family of decoder arms moves to a child module; then the new arm
- `crates/ralphy-cli/src/runstate/event/worktree.rs` - new: the child module of the split, holding the new arm too
- `crates/ralphy-cli/src/runstate/roundtrip/issue.rs` - the roundtrip pin of the new event
- `crates/ralphy-core/tests/queue/agent_worktree.rs` - the end-of-item cases (file of W1)

<!-- STAGE 1: order -->
**Order of operations:**
1. Split `runstate/event.rs` along a family of arms it already has (its own commit, no behavior change).
2. Write the queue tests of C1.1–C1.4 first: a scripted agent runs `git worktree add <sibling dir>`.
3. Add the variant, the event and its decoder arm and pin; `cargo build --workspace` lists every match the variant
   reaches: each is in scope.
4. Add the check and its two calls in `QueueRun::issue`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(an_item_that_left_a_tree_outside_ends_non_green_with_its_path)'`
  Claim: the item's result is skipped with `AgentWorktreeOutside` and the path of the tree
- C1.2 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(the_tree_left_outside_is_still_there_after_the_item)'`
  Claim: the folder of that tree still exists and `git worktree list` names it
- C1.3 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(with_allow_outside_on_the_same_item_ends_green_and_is_recorded)'`
  Claim: with `worktree.allow_outside` true the item closes green and the record names the tree
- C1.4 · Proof: `cargo nextest run -p ralphy-core --locked -E 'test(a_tree_left_by_an_earlier_item_does_not_fail_the_next)'`
  Claim: with the setting on, item 2 after item 1 left a tree outside closes green
- C1.5 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(every_decoder_arm_has_a_pin)'`
  Claim: the new event has its decoder arm and its pin (the ratchet passes)
Verify script: `docs/plans/worktrees-vault-1184-1004-w2-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The guard judges git worktree by subcommand and answers Codex
<!-- STAGE 2: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** The guard is a security boundary and its Codex answer is a contract with another vendor's CLI; a
wrong target rule either blocks valid work or lets a tree out.
<!-- STAGE 2: size -->
**Size:** ~25k tokens (`guard.rs`, `guard/rules.rs`, `guard/antigravity.rs`, `cli/hook.rs`,
`ralphy-agent-claude/src/settings.rs`, `guard/tests/workflow.rs`)
**Depends on:** none
<!-- STAGE 2: items -->
**Items:** #1186
<!-- STAGE 2: scope -->
**Scope:** The guard allows `git worktree list` and `add` inside the project, denies the rest, allows `EnterWorktree`,
and answers Codex in JSON.
**Commit subject:** `feat(cli): the guard judges git worktree by subcommand and answers codex`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-cli/src/guard.rs` - split first (466 lines): `run_guard_hook` and its vendor arms move to `guard/answer.rs`; the module comment names Codex
- `crates/ralphy-cli/src/guard/answer.rs` - new: the per-vendor answer, with the Codex arm
- `crates/ralphy-cli/src/guard/codex.rs` - new: Codex's JSON block answer
- `crates/ralphy-cli/src/guard/rules.rs` - the `git worktree` row matches `add|remove|move|prune` only
- `crates/ralphy-cli/src/guard/worktree.rs` - new: the `add` target rule (inside the primary root, or the setting on)
- `crates/ralphy-cli/src/cli/hook.rs` - `GuardVendor::Codex` (`--vendor codex`)
- `crates/ralphy-cli/src/guard/tests.rs` - no split: one `mod worktree;` line (491 → 492)
- `crates/ralphy-cli/src/guard/tests/worktree.rs` - new: the table tests of the rule and the Codex answer
- `crates/ralphy-agent-claude/src/settings.rs` - the `PreToolUse` matcher gains `EnterWorktree`
- `crates/ralphy-agent-claude/src/settings/tests.rs` - no split: the two matcher pins change in place (461 lines)

<!-- STAGE 2: order -->
**Order of operations:**
1. Split `guard.rs` (its own commit, no behavior change).
2. Write the tests of C2.1–C2.5 first.
3. `guard/worktree.rs`: parse `git [-C <dir>] worktree add [flags] <file path> [<commit>]`, resolve the path against the
   payload `cwd`, compare with `ralphy_core::checkouts::primary(cwd)`; read `worktree.allow_outside` with
   `Settings::load` of the primary.
4. `GuardVendor::Codex` and its answer; `EnterWorktree` in the Claude matcher, allowed by the guard.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(git_worktree_is_judged_by_subcommand)'`
  Claim: a table of 7 commands: `list` and `add .claude/worktrees/x` allowed; `add ../x`, `add C:/x`, `remove x`, `move x y`, `prune` denied
- C2.2 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(add_outside_is_allowed_when_the_repo_setting_is_on)'`
  Claim: with `worktree.allow_outside` true, `git worktree add ../x` is allowed
- C2.3 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(enter_worktree_is_allowed)'`
  Claim: a `PreToolUse` payload for `EnterWorktree` with `{"name": "x"}` is allowed
- C2.4 · Proof: `cargo nextest run -p ralphy-agent-claude --locked -E 'test(the_guard_matcher_names_enter_worktree)'`
  Claim: the generated settings' `PreToolUse` matcher contains `EnterWorktree`
- C2.5 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(the_codex_answer_blocks_with_json_and_exit_zero)'`
  Claim: for Codex a denied command prints `{"decision":"block",...}` and the exit code is 0
- C2.6 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(the_workflow_rules_are_the_four_the_adr_names)'`
  Claim: the Workflow group still has exactly its four rules (the pin passes unchanged)
- C2.7 · Proof: `grep -nE 'offer no `PreToolUse` equivalent' crates/ralphy-cli/src/guard.rs crates/ralphy-cli/src/guard/answer.rs (none)`
  Claim: the outdated module comment is gone
Verify script: `docs/plans/worktrees-vault-1184-1004-w2-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - Codex, OpenCode and Copilot each get their prevention
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Three adapters each get a small, pinned change; the one trap is the single Codex `PreToolUse`
value shared with the status hook.
<!-- STAGE 3: size -->
**Size:** ~25k tokens (`hook_form.rs`, `hook_form/codex.rs`, the codex, opencode and copilot `command.rs` files and
their tests)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1186
<!-- STAGE 3: scope -->
**Scope:** Codex runs the guard on `PreToolUse`, OpenCode denies the worktree commands, and Copilot is pinned to never
get `--allow-all-paths` or `--allow-all`.
**Commit subject:** `feat(adapters): codex, opencode and copilot keep agent worktrees inside the project`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-proc-util/src/hook_form/codex.rs` - the guard first in the one `PreToolUse` value
- `crates/ralphy-proc-util/src/hook_form.rs` - the "only exit 2 blocks" comment states the measured fact
- `crates/ralphy-agent-codex/src/command.rs` - adds the guard even when the project has its own hooks
- `crates/ralphy-agent-codex/src/command/tests.rs` - the guard is on the command line
- `crates/ralphy-agent-opencode/src/command.rs` - the deny patterns of `## One-way doors`
- `crates/ralphy-agent-opencode/src/command/tests.rs` - no split: one `mod worktree;` line (496 → 497)
- `crates/ralphy-agent-opencode/src/command/tests/worktree.rs` - new: config test + ignored live test
- `crates/ralphy-agent-copilot/src/command.rs` - split first (468 lines): the inline `mod tests` moves out
- `crates/ralphy-agent-copilot/src/command/tests.rs` - new (the moved tests) + the absent-flags pin
- `changelog.d/1186.md` - one sentence: agents are kept from making working trees outside the project

<!-- STAGE 3: order -->
**Order of operations:**
1. Split Copilot's inline tests out of `command.rs` (its own commit, no behavior change).
2. Write the tests of C3.1–C3.4 first.
3. Codex: put `<exe> hook guard --vendor codex` first in the `PreToolUse` list; keep the status hook after it; correct
   the comment of `hook_form.rs`.
4. OpenCode: add the patterns to the injected map; add the ignored live test.
5. Write the changelog fragment.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-agent-codex --locked -E 'test(a_run_puts_the_guard_on_pre_tool_use)'`
  Claim: the codex command line has one `hooks.PreToolUse` value whose first command is `hook guard --vendor codex`
- C3.2 · Proof: `cargo nextest run -p ralphy-agent-codex --locked -E 'test(a_project_with_its_own_hooks_gets_no_hook_arguments)'`
  Claim: with `codex_project_has_hooks` true no hook argument is passed and the project's hooks stay (parent ruling
  2026-12-10, W2 reviewer: without the trust flag Codex runs no hook, and a guard `-c` could replace the project's own)
- C3.3 · Proof: `cargo nextest run -p ralphy-agent-opencode --locked -E 'test(every_session_denies_the_worktree_commands)'`
  Claim: the injected config denies the 7 patterns of `## One-way doors`
- C3.4 · Proof: `cargo nextest run -p ralphy-agent-copilot --locked -E 'test(the_command_never_allows_all_paths)'`
  Claim: the built command has neither `--allow-all-paths` nor `--allow-all`
- C3.5 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragment `changelog.d/1186.md` passes the changelog check
Verify script: `docs/plans/worktrees-vault-1184-1004-w2-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---
