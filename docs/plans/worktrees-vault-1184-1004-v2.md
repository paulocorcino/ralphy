# Vault 2/7: add a checkout file and capture its versions (#999) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/worktrees-vault-1184-1004-v2.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/worktrees-vault-1184-1004-v2-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/worktrees-vault-1184-1004-v2.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/worktrees-vault-1184-1004-v2.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/worktrees-vault-1184-1004-v2-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/worktrees-vault-1184-1004-v2/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/worktrees-vault-1184-1004-v2.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/worktrees-vault-1184-1004-v2.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close worktrees-vault-1184-1004-v2 with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # persisted body fields and the limits of the vault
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
`chore(plans): land worktrees-vault-1184-1004-v2 staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase V2 of program `worktrees-vault-1184-1004`, issue #999. Decision: ADR-0092 D3, D8, D9, D14 and the V1
amendment. Base: the tip of phase V1; branch `feat/999-vault-entries`. V3 and V4 start from this phase's tip.

Facts read by the planner on 2026-12-09:
- The watcher (`watch.rs`, 489 lines) watches directories of a repo, non-recursively, with a 300 ms debounce, and
  broadcasts `(repo slug, rel dir)` nudges (`WatcherManager::watch(repo, root, rel) -> DirtyRx`). It does not need to
  change: capture watches the directory of each entry and hashes the entries of a nudged directory.
- Git facts the warnings need: whether a path is tracked, and whether `.ralphy.vault` is ignored. Neither read exists
  in `ralphy-git-read` (`lib.rs`, 425 lines, `READ_ONLY` list pinned by `every_read_is_on_the_read_only_list`); both
  are read-only (`git ls-files --error-unmatch -- <p>`, `git check-ignore -q -- <p>`).
- The attention list derives items from sources on each read (`attention.rs`); P0 moved the page's kind tables to
  `wb-attention-kinds.ts`. W3 adds two kinds there too (files that meet at merge).
- The tree menu is `wb-files-menu.ts` (`treeMenu`, items `{label, icon, run}`; rows under `.git` and `.ralphy`
  dropped); a node's class is set in `wb-files-levels.ts` (`treeNodes`, e.g. `wb-ignored`).

Decisions taken in planning:
- **The 20 MB limit is measured on the serialized body** (JSON with base64 content), which is within age's small
  overhead of the file size; the 2 MB limit on a file's bytes.
- **The debounce of capture** is the watcher's own (300 ms) plus a second, per-entry quiet time of 1 s, so an editor
  that saves many times gives one version.
- **"Add to .gitignore"** is a vault verb (`vault.ignore`) that appends the path to the checkout's `.gitignore`: bytes
  in the working tree, no git command.
- **A full vault** (current values past 20 MB) is the attention kind `vault-full`.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.3 (a file over 2 MB is refused); C2.4 (a tracked file warns)
- failure modes: C1.6 (a full vault refuses the capture and marks the entry), C2.6
- idempotency / retry: C1.1, C2.2 (no version without a content change)
- authorization: existing: V1's access rule; the new verbs are operator-only until V7
- concurrency / ordering: C2.1 (one version after the debounce of a burst of writes)
- data lifecycle: C1.2 (10 earlier versions), C1.5 (oldest dropped first), C1.8 (remove keeps the file on disk)
- external-dependency failure: existing: a failed git read in a warning is logged and the warning is left out
- state transitions: C1.4, C1.7 (current, over the limit, missing on disk)
- observability: C2.7 (no content in any log line), C3.6 (the dropped count)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Vault verbs `vault.list`, `vault.add`, `vault.remove`, `vault.ignore`** — shape: payload `{repo, checkout?, path}`;
  `vault.list` replies `{entries: [{path, state, last: <RFC 3339>, size}], dropped: n, warnings: [...]}` with no
  content. Rejected: content in the list — only the read verb of V3 carries content (D14).
- **Two reads in `ralphy-git-read`** — shape: `is_tracked(repo, path) -> Result<bool>`, `is_ignored(repo, path) ->
  Result<bool>`, both on `READ_ONLY`. Rejected: a `ralphy` spawn for a read — ADR-0069 sends read-only facts here.
- **Attention kind `vault-full`** — shape: kebab case, dismissable false while the vault is full.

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
- Vault secrets in tests: every test that writes a password or a hidden value uses a value no other test uses (e.g.
    `correct-horse-vault-<test>`), so a leak check can grep logs, audit records and replies for it. A password or
    hidden value never goes into a log line, an event, an error, an audit record or a panic message (ADR-0092 D14):
    format errors say what failed, never with what.
- The vault verbs live in `crates/ralphy-daemon/src/vault/`; each phase puts its verbs in its own child module of
    `vault/verbs/` and adds only its arms to `vault/verbs.rs`, and its ADE logic in its own `wb-vault-*.ts` module
    with one section block at the end of the body of `wb-vault-dialog.part.html` (parts cannot nest), so parallel
    phases meet only at those lines.
- The access rule is one function over `VaultCaller` (`vault/access.rs`, from V1): a verb decides its caller scope
    there, never in a handler.
- Vault verbs (parent ruling 2026-12-10, from V1 Stage 2): a vault verb that changes state is `EffectClass::Native`
  (in-daemon, answered only by the daemon the browser talks to), never `Mutate`; reads are `Observe`. A refusal or
  failure of a vault verb is a `DaemonFailure` variant (`crates/ralphy-daemon/src/wording.rs`) with its entry in
  `assets/wording/daemon.json`, never a free-text `"message"`/`"reason"`/`"error"` key: the
  ratchets `failure_cli_text_verbs_match_the_baseline` and `failure_free_text_matches_the_baseline` may not rise.
  Both files are a consequence of any stage that adds a vault verb or refusal.
  A new vault verb also gets its shared reply fixture `crates/ralphy-daemon/ui-tests/fixtures/<verb>[--variant].json`
  and a UI test that calls `fixture("<name>")` on it, in the same stage (ratchet
  `message_types_without_a_shared_reply_match_the_baseline`); the fixtures, the test and `ui-tests/index.mjs` are a
  consequence. The catalog is `assets/wording/daemon.json` at the repo root.
  A flat vault reply also needs its row in `FLAT_REPLIES` (`crates/xtask/tests/ui_contract/reply_fields.rs`),
  pointing at the file that writes it. Prove a fixture is the real reply by comparing a daemon test's reply with it
  (`assert_shared` in `vault/tests/keystore.rs`). Run `cargo nextest run -p xtask --locked --no-fail-fast` once
  before the verify run.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Checkout**, **Agent worktree**, the
  **primary**, **Vault**, **Vault entry**, **Vault secret**, **peer**; a tree no agent made is a tree of the
  operator). `ralphy-core` stays vendor-free (no vendor name in core strings either, ADR-0100 D14). The public Rust
  API of each crate keeps its paths (add or re-export, never move). The ADR-0040 vendor inventory does not change.
  Where the code and the ADR differ, the ADR wins unless this plan records an amendment. The vault is written in the
  working tree and never committed or pushed by Ralphy, and no git command changes it (ADR-0092 D2); git facts are
  read through `ralphy-git-read` only.
- Commit style: one commit per stage, holding the code and its report
  `worktrees-vault-1184-1004-v2-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:`
  line says `split first` makes that split commit before its stage commit, with the subject
  `refactor(<crate>): split <file> by <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME
  $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no
  trailer). The body carries one `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is `git worktree add C:/Dev/ralphy/.claude/worktrees/worktrees-vault-1184-1004-v2 -b
  feat/999-vault-entries feat/998-vault-create-open`, made by the parent before Stage 1; the plan and the verify
  scripts are tracked, so the tree has them. Every shell in the tree runs with `CARGO_TARGET_DIR` unset (cargo then
  builds in `<tree>/target`; the verify scripts set it so), so two phases never share a target dir and a test never
  runs the binary of another tree. A stage isolated inside the phase gets its own worktree from the phase branch, with
  the same rule.
- Shared runtime: the daemon tests start loopback daemons on `127.0.0.1:0`, each with its own temp `RALPHY_DAEMON_DIR`
  (the key store lives there); a checkout under test is a temp git repo. The browser check picks its own free port and
  store. No proof reads or writes `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Vault 2/7: add a checkout file and capture its versions (#999).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/worktrees-vault-1184-1004-v2.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/999-vault-entries` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/worktrees-vault-1184-1004-v2-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/worktrees-vault-1184-1004-v2-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/worktrees-vault-1184-1004-v2-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-worktrees-vault-1184-1004-v2-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/worktrees-vault-1184-1004-v2_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/vault/entries.rs` | 1 |
| `crates/ralphy-daemon/src/vault.rs` | 1, 2 |
| `crates/ralphy-daemon/src/vault/tests/entries.rs` | 1 |
| `crates/ralphy-daemon/src/vault/tests.rs` | 1, 2 |
| `crates/ralphy-daemon/src/vault/capture.rs` | 2 |
| `crates/ralphy-daemon/src/vault/verbs/entries.rs` | 2 |
| `crates/ralphy-daemon/src/vault/verbs.rs` | 2 |
| `crates/ralphy-daemon/src/dispatch/verb.rs` | 2 |
| `crates/ralphy-daemon/src/dispatch/tests.rs` | 2 |
| `crates/ralphy-git-read/src/lib.rs` | 2 |
| `crates/ralphy-daemon/src/attention.rs` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` | 2 |
| `crates/ralphy-daemon/src/serve.rs` | 2 |
| `crates/ralphy-daemon/src/vault/tests/capture.rs` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-files-menu.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-files-levels.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-vault-entries.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-vault-store.ts` | 3 |
| `crates/ralphy-daemon/ui-tests/wb-vault-entries.test.mjs` | 3 |
| `crates/ralphy-daemon/ui-tests/index.mjs` | 3 |
| `docs/DESIGN-SYSTEM.md` | 3 |
| `tests/browser/files/wb_vault_entries_999.py` | 3 |
| `changelog.d/999.md` | 3 |

## End-to-end verification (after final stage)
Manual, for the operator after the merge: add a `.env` to the vault, change it twice, and see two versions.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The vault model: entries, versions and limits | judgment | extended | opus | 8/8 | 3b0d8a18 | green | stage-1-report |
| 2 | Capture: add, remove, watch and the git warnings | judgment | extended | opus | 8/8 | dc222163 | green | stage-2-report |
| 3 | The ADE: Add to vault, the tree mark and the entry list | standard | standard | sonnet | 9/9 | 61844e6b | green | stage-3-report |

Decided in Stage 1: the 20 MiB limit sums content bytes. Reviewer (light): pass-with-fixes, split 95db20c5 and fix
1b3c02db (capture reads only inside the checkout, capped reads, refused path forms, literal pathspec, no overwrite
of a replaced vault file), report `docs/plans/reports/worktrees-vault-1184-1004-v2_reviewer_001.md`. Final:
`gate --fast` green, Windows suite 4052 passed (daemon + git-read 1531 after the fix), doctests green, `verify-all`
3/3 green. Open for the program: no lock between a body write and a V5 password change.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The vault model: entries, versions and limits
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** The limits decide what the vault drops: a current value must never be lost (D8).
<!-- STAGE 1: size -->
**Size:** ~12k tokens (`vault/body.rs`, `vault/format.rs`, the ADR)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #999
<!-- STAGE 1: scope -->
**Scope:** The vault model adds entries, records a version on each content change, and keeps its limits with no
current value ever dropped.
**Commit subject:** `feat(daemon): the vault model of entries, versions and limits`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/entries.rs` - new: the rules of entries, versions, limits and states (no I/O)
- `crates/ralphy-daemon/src/vault.rs` - `mod entries;`
- `crates/ralphy-daemon/src/vault/tests/entries.rs` - new: the model tests
- `crates/ralphy-daemon/src/vault/tests.rs` - one `mod entries;` line

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.8 first.
2. The model over `body.rs`'s types; the limits are named constants (2 MB, 20 MB, 10 versions).

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_version_is_recorded_only_when_the_hash_changes)'`
  Claim: the same bytes twice give one version; new bytes give a second
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(ten_earlier_versions_are_kept_per_entry)'`
  Claim: after 12 changes an entry holds 11 versions
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_file_over_2_mb_is_refused)'`
  Claim: adding 2 MB + 1 byte fails and adds no entry
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_entry_that_grows_over_2_mb_keeps_its_last_good_version)'`
  Claim: the entry keeps its last version and its state is `over-limit`
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_past_20_mb_drops_the_oldest_earlier_versions_first)'`
  Claim: the oldest earlier versions go, the dropped count is returned, and every current value stays
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(current_values_past_20_mb_refuse_the_capture_and_mark_the_entry)'`
  Claim: the capture fails with `VaultFull` and no current value is dropped
- C1.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_missing_file_marks_its_entry_missing_on_disk)'`
  Claim: the entry stays with state `missing`
- C1.8 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(remove_takes_the_entry_out_of_the_body)'`
  Claim: after remove the body has no entry for the path
Verify script: `docs/plans/worktrees-vault-1184-1004-v2-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Capture: add, remove, watch and the git warnings
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Capture runs on file events in the background and must never write content into a log; two new git
reads join the read-only list.
<!-- STAGE 2: size -->
**Size:** ~30k tokens (`watch.rs`, `ralphy-git-read/src/lib.rs`, `attention.rs`, `serve.rs`, `vault/`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #999
<!-- STAGE 2: scope -->
**Scope:** The daemon adds and removes checkout files as entries, captures each content change, catches up at open and
at start, and warns on tracked files and an ignored vault.
**Commit subject:** `feat(daemon): the vault captures the files the operator adds`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/capture.rs` - new: watches, debounce, hash, scan at open and at start
- `crates/ralphy-daemon/src/vault/verbs/entries.rs` - new: `vault.list`, `vault.add`, `vault.remove`, `vault.ignore`
- `crates/ralphy-daemon/src/vault/verbs.rs` - the arms of the four verbs
- `crates/ralphy-daemon/src/vault.rs` - `mod capture;`
- `crates/ralphy-daemon/src/dispatch/verb.rs` - the four verbs
- `crates/ralphy-daemon/src/dispatch/tests.rs` - their rows
- `crates/ralphy-git-read/src/lib.rs` - `is_tracked`, `is_ignored`, on `READ_ONLY`
- `crates/ralphy-daemon/src/attention.rs` - `Kind::VaultFull` and its source
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - the `vault-full` kind
- `crates/ralphy-daemon/src/serve.rs` - one call: the capture of open vaults starts with the daemon
- `crates/ralphy-daemon/src/vault/tests/capture.rs` - new: capture tests on temp dirs
- `crates/ralphy-daemon/src/vault/tests.rs` - one `mod capture;` line
- `crates/ralphy-daemon/src/vault/entries.rs` - drop the Stage 1 `expect(dead_code)` once capture calls it
- `crates/ralphy-daemon/src/wording.rs` - the refusals of the four verbs (ruling)
- `assets/wording/daemon.json` - their catalog entries (ruling)
- `crates/ralphy-daemon/ui-tests/fixtures/vault.*.json` - the shared reply fixtures (ruling)
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` - reads them (ruling)
- `crates/xtask/tests/ui_contract/reply_fields.rs` - `FLAT_REPLIES` rows of the flat replies (ruling)

**Learned in Stage 1:** the gate's `lint-added` step refuses `[]` indexing (`clippy::indexing_slicing`) on new lines;
use `get`/`find`/`get_mut`. Every `capture` that fits resets the entry to `current`; a refused `capture` changes only
the entry's `state`; a refused `add` leaves no entry. A full vault marks the entry `over-limit` (the body has no
"full" state): the `vault-full` attention item comes from a refused capture, not from a stored state.

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the tests of C2.1–C2.7 first (a temp checkout, a short debounce through the manager's `with_debounce`).
2. The git reads; capture; the verbs; the attention kind on both sides.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(one_content_change_gives_one_version_after_the_debounce)'`
  Claim: five writes within 200 ms give exactly one new version
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_touch_with_no_content_change_gives_no_version)'`
  Claim: a new modification time with the same bytes adds no version
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_change_while_the_daemon_was_stopped_is_captured_at_start)'`
  Claim: a change made before the capture starts is a new version after its first scan
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(adding_a_tracked_file_warns_with_add_to_gitignore)'`
  Claim: `vault.add` of a tracked file replies the warning `tracked`
- C2.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_ignored_vault_file_warns)'`
  Claim: `vault.state` replies the warning `vault-ignored`
- C2.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_full_vault_is_an_attention_item)'`
  Claim: a refused capture gives one `vault-full` item
- C2.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(no_log_line_of_a_capture_carries_content)'`
  Claim: the log lines of a capture of a file holding a marker string do not contain it
- C2.8 · Proof: `cargo nextest run -p ralphy-git-read --locked -E 'test(every_read_is_on_the_read_only_list)'`
  Claim: the two new reads are on the read-only list (the pin passes)
Verify script: `docs/plans/worktrees-vault-1184-1004-v2-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The ADE: Add to vault, the tree mark and the entry list
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Three ADE changes from listed patterns (a tree menu item, a node class, a list in the modal).
<!-- STAGE 3: size -->
**Size:** ~15k tokens (`wb-files-menu.ts`, `wb-files-mount.ts`, `wb-files-levels.ts`, the V1 modal)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #999
<!-- STAGE 3: scope -->
**Scope:** The operator adds a file from the tree, sees a mark on it, and reads the entry list with its states and
warnings in the modal.
**Commit subject:** `feat(ade): add to vault from the tree, the vault mark and the entry list`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-files-menu.ts` - "Add to vault" on a file row (not a folder, not under `.git`/`.ralphy`)
- `crates/ralphy-daemon/assets/ui/wb-files-levels.ts` - the class of a node in the vault
- `crates/ralphy-daemon/assets/ui/wb-vault-entries.ts` - new: the entry list section
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - the entry list section block
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts` - the entries of the open checkout
- `crates/ralphy-daemon/ui-tests/wb-vault-entries.test.mjs` - new: tests of the list and the menu
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new test file
- `docs/DESIGN-SYSTEM.md` - the tree mark of a file in the vault
- `tests/browser/files/wb_vault_entries_999.py` - new: browser check of add and capture
- `changelog.d/999.md` - one sentence: files of a checkout are kept in the vault with their versions
- `crates/ralphy-daemon/ui-tests/fixtures/vault.list--three.json` - new: three entries, one per state (ruling)
- `crates/ralphy-daemon/src/vault/tests/capture.rs` - the daemon test that produces that fixture (ruling)

**Learned in Stage 1:** no `[]` indexing on new Rust lines (`lint-added`).

**Learned in Stage 2:** the four entry verbs reply `{status, entries: [{path, state, last, size}], dropped, warnings}`
(`vault.ignore` replies `{status, ignored}`); a warning is an object `{"kind":"tracked","path":...}` or
`{"kind":"vault-ignored"}` (on `vault.state`). `vault.list.json` holds one entry; C3.3 and C3.4 read the new
`vault.list--three.json` (current, over-limit, missing), which a daemon test next to
`the_entry_verbs_reply_their_shared_fixtures` produces from a real vault. The UI tests read fixtures, never inline
replies. `Array#sort()` is refused by oxlint in new code: use `toSorted()`. Capture waits 1 s of quiet per folder,
so the browser check waits for the second version rather than sleeping a fixed time.

<!-- STAGE 3: order -->
**Order of operations:**
1. Write the design entry of the mark first, then the UI tests of C3.1–C3.7.
2. The menu item, the class, the section; the browser check on a scratch daemon; the fragment.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: add to vault is in the menu of a file and not of a folder)`
  Claim: a file row's menu has "Add to vault"; a folder row's has not
- C3.2 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a file in the vault has the tree mark)`
  Claim: the node of an entry's path carries the vault class
- C3.3 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the entry list shows path state and the time of the last version)`
  Claim: each of 3 fixture entries shows its path, state and time
- C3.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: each state shows in the list)`
  Claim: `current`, `over-limit` and `missing` each show their own text
- C3.5 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a tracked file shows the warning with add to gitignore)`
  Claim: the warning row has the "Add to .gitignore" button, which sends `vault.ignore`
- C3.6 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the modal says how many earlier versions were dropped)`
  Claim: `dropped: 3` shows a line with the number 3
- C3.7 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: remove takes an entry out and says the file stays on disk)`
  Claim: Remove sends `vault.remove` after a confirmation that says the file stays
- C3.8 · Proof: `python tests/browser/files/wb_vault_entries_999.py`
  Claim: in a real browser a file is added from the tree and a change gives a second version
- C3.9 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragment `changelog.d/999.md` passes the changelog check
Verify script: `docs/plans/worktrees-vault-1184-1004-v2-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---
