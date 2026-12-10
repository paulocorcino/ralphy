# Vault 3/7: view, compare and restore an entry, and conflicts (#1000) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/worktrees-vault-1184-1004-v3.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/worktrees-vault-1184-1004-v3-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/worktrees-vault-1184-1004-v3.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/worktrees-vault-1184-1004-v3.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/worktrees-vault-1184-1004-v3-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/worktrees-vault-1184-1004-v3/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/worktrees-vault-1184-1004-v3.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/worktrees-vault-1184-1004-v3.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close worktrees-vault-1184-1004-v3 with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # security: owner-only restore and the choice of one side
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
`chore(plans): land worktrees-vault-1184-1004-v3 staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase V3 of program `worktrees-vault-1184-1004`, issue #1000. Decision: ADR-0092 D15, D16 and the V1 amendment.
Base: the tip of phase V2; branch `feat/1000-vault-restore`. V6 starts from this phase's tip; V4 runs beside it.

Facts read by the planner on 2026-12-09:
- `owner_only.rs` (389 lines) writes owner-only files (`write_owner_only`; `set_owner_only` is crate-private); a
  restored file with the execute bit needs mode `0700` on unix; Windows has no execute bit (the protected DACL is
  the owner-only form, ADR-0072 D7).
- The Monaco module `wb-monaco.ts` has `create` (with `readOnly`) and `createDiff` (read-only); the file viewer uses
  them (`wb-file-viewer-read-only.ts`).
- Unmerged state: `ralphy-git-read` reads `git status --porcelain=v2 -z` (`Read::Status`); a `u` record is a conflict.
  The two sides are the index stages 2 and 3 (`git show :2:.ralphy.vault`, `:3:`), a read-only read.

Decisions taken in planning:
- **Restore** is operator-only; it writes nothing without `confirm: true`; over an existing file it also needs
  `overwrite: true`, and without it replies the difference (text) or the two sizes and hashes (binary).
- **The two sides** are read from the index stages; picking one writes its bytes to `.ralphy.vault` in the working
  tree. The operator marks the merge resolved with git; Ralphy runs no git command that changes the repo (D2).
- **The other side** is kept as `<store>/vaults/<id>.other.ralphy.vault` (owner-only) until the operator discards it.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.2, C1.3 (no write without the confirmations)
- failure modes: C2.5 (a side with another identity closes the vault)
- idempotency / retry: C2.2 (recapture by hash adds a version only where the file differs)
- authorization: C1.6 (restore refused to a bearer)
- concurrency / ordering: existing: verbs of one socket run in order
- data lifecycle: C2.3, C2.7 (the other side is kept owner-only until discarded)
- external-dependency failure: existing: a failed git read is an error reply, and nothing is written
- state transitions: C2.5, C2.6 (closed until the password, then the old identity is deleted)
- observability: C3.1–C3.7 (what the operator sees before each write)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Verbs `vault.read`, `vault.restore`, `vault.sides`, `vault.pick`, `vault.other`, `vault.copy`, `vault.discard`** —
  shape: operator-only; `vault.read` replies text content, or `{size, hash, times}` plus base64 for download.
  Rejected: restore from the CLI — D10 keeps it in the ADE.
- **A read of an index stage in `ralphy-git-read`** — shape: `index_stage(repo, path, stage: u8) -> Result<Vec<u8>>`,
  on `READ_ONLY` (`show`). Rejected: parsing conflict markers — a binary file has none.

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
  `worktrees-vault-1184-1004-v3-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:`
  line says `split first` makes that split commit before its stage commit, with the subject
  `refactor(<crate>): split <file> by <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME
  $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no
  trailer). The body carries one `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is `git worktree add C:/Dev/ralphy/.claude/worktrees/worktrees-vault-1184-1004-v3 -b
  feat/1000-vault-restore feat/999-vault-entries`, made by the parent before Stage 1; the plan and the verify scripts
  are tracked, so the tree has them. Every shell in the tree runs with `CARGO_TARGET_DIR` unset (cargo then builds in
  `<tree>/target`; the verify scripts set it so), so two phases never share a target dir and a test never runs the
  binary of another tree. A stage isolated inside the phase gets its own worktree from the phase branch, with the same
  rule.
- Shared runtime: the daemon tests start loopback daemons on `127.0.0.1:0`, each with its own temp `RALPHY_DAEMON_DIR`
  (the key store lives there); a checkout under test is a temp git repo. The browser check picks its own free port and
  store. No proof reads or writes `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Vault 3/7: view, compare and restore an entry, and conflicts (#1000).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/worktrees-vault-1184-1004-v3.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1000-vault-restore` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/worktrees-vault-1184-1004-v3-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/worktrees-vault-1184-1004-v3-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/worktrees-vault-1184-1004-v3-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-worktrees-vault-1184-1004-v3-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/worktrees-vault-1184-1004-v3_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/vault/restore.rs` | 1 |
| `crates/ralphy-daemon/src/vault/verbs/restore.rs` | 1 |
| `crates/ralphy-daemon/src/vault/verbs.rs` | 1, 2 |
| `crates/ralphy-daemon/src/vault.rs` | 1, 2 |
| `crates/ralphy-daemon/src/owner_only.rs` | 1 |
| `crates/ralphy-daemon/src/dispatch/verb.rs` | 1, 2 |
| `crates/ralphy-daemon/src/dispatch/tests.rs` | 1, 2 |
| `crates/ralphy-daemon/src/vault/tests/restore.rs` | 1 |
| `crates/ralphy-daemon/src/vault/tests.rs` | 1, 2 |
| `crates/ralphy-daemon/src/vault/conflict.rs` | 2 |
| `crates/ralphy-daemon/src/vault/verbs/conflict.rs` | 2 |
| `crates/ralphy-daemon/src/vault/keystore.rs` | 2 |
| `crates/ralphy-git-read/src/lib.rs` | 2 |
| `crates/ralphy-daemon/src/vault/tests/conflict.rs` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-vault-view.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-vault-restore.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-vault-conflict.ts` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` | 3 |
| `crates/ralphy-daemon/ui-tests/wb-vault-restore.test.mjs` | 3 |
| `crates/ralphy-daemon/ui-tests/index.mjs` | 3 |
| `tests/browser/files/wb_vault_restore_1000.py` | 3 |
| `changelog.d/1000.md` | 3 |

## End-to-end verification (after final stage)
Before the tag: the release workflow on this branch runs the unix mode test (`gh workflow run release.yml --ref
feat/1000-vault-restore`). Manual, for the operator: restore a deleted `.env` from the modal.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | Read and restore an entry | critical | extended | opus | 7/7 | de359259 | green | stage-1-report |
| 2 | A merge conflict picks one whole vault | critical | extended | opus | 7/7 | c0172741 | green | stage-2-report |
| 3 | The ADE: view, compare, restore and the conflict choice | standard | extended | sonnet | 9/9 | d985788e | green | stage-3-report |

Splits before Stage 2: c78bd8aa (`Verb::ALL`), b837cef5 (git-read pointer). Reviewer (light): fail on `vault.restore`
outside the clear-text rule, fixed with six more in 5f455b5d; report
`docs/plans/reports/worktrees-vault-1184-1004-v3_reviewer_001.md`. Final: Windows suite 4074 passed (daemon + git-read
1550 after the fix), `gate --fast` green, doctests green, `verify-all` 3/3 green. Open: D16's unreadable vault
without a git conflict; the unix mode test on the release workflow before the tag.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Read and restore an entry
<!-- STAGE 1: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Restore writes files on the host, possibly over existing ones, with owner-only modes (ADR-0072 D7,
ADR-0092 D15).
<!-- STAGE 1: size -->
**Size:** ~20k tokens (`owner_only.rs`, `vault/entries.rs`, `vault/verbs.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1000
<!-- STAGE 1: scope -->
**Scope:** The daemon reads an entry's versions and restores one to its path or another, owner-only, only after the
confirmations.
**Commit subject:** `feat(daemon): read and restore a vault entry`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/restore.rs` - new: the target, the confirmations, the owner-only write with the execute bit
- `crates/ralphy-daemon/src/vault/verbs/restore.rs` - new: `vault.read` and `vault.restore`
- `crates/ralphy-daemon/src/vault/verbs.rs` - the arms of the two verbs
- `crates/ralphy-daemon/src/vault.rs` - `mod restore;`
- `crates/ralphy-daemon/src/owner_only.rs` - an owner-only write that keeps the execute bit on unix (389 lines)
- `crates/ralphy-daemon/src/dispatch/verb.rs` - the two verbs
- `crates/ralphy-daemon/src/dispatch/tests.rs` - their rows
- `crates/ralphy-daemon/src/vault/tests/restore.rs` - new: restore tests
- `crates/ralphy-daemon/src/vault/tests.rs` - one `mod restore;` line

**Learned in V1 and V2 (parent, 2026-12-10):**
- Every write of the vault file goes through `capture::change` (`vault/capture.rs`): it holds the process-wide
  `WRITES` lock across load, change and write, and drops a write when the vault file changed on disk since it was
  read. Never write the vault file another way.
- A restore target is confined by the same rule as an entry path: `read_entry`/`confine` in `vault/capture.rs`
  and `verbs/entries.rs`; reuse it, do not write a second path rule.
- `vault/capture.rs` is at 475 lines: split it first (its own commit) if this stage grows it.
- A new vault verb is covered by the bearer and peer refusal tests through `every_vault_verb()`
  (`src/tests/vault_access.rs`); add its arm to `vault/access.rs` `bearer_reaches`. Two tests in
  `dispatch/tests.rs` pin the verb count.
- New Rust lines take no `[]` indexing (the gate's `lint-added`); new TS uses `toSorted()`, not `sort()`.
- gitleaks flags `let password = "..."` in a test: pass the literal straight into the call.
- The report's Deviations take one path per bullet (the verify scope check reads them).
- Stage 0 baseline: V2's final gates at `beda6a87` (Windows suite 4052 passed, `gate --fast` green); not re-run.

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.7 first; the mode test has a `cfg(unix)` body for the bits and a Windows body that reads
   the DACL with `is_owner_only`, so it runs (and is named) on both.
2. `restore.rs` and the verbs.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(read_gives_text_or_size_hash_and_dates)'`
  Claim: a text entry reads as its text; a binary one as size, hash and dates
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(restore_without_confirmation_writes_nothing)'`
  Claim: without `confirm` the target is not written
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(restore_over_an_existing_file_needs_the_second_confirmation)'`
  Claim: an existing target without `overwrite` is unchanged and the reply holds the difference
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_restored_file_is_owner_only)'`
  Claim: the restored file is owner-only (`is_owner_only` on Windows, mode 0600 on unix)
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_restored_file_is_executable_only_when_the_captured_one_was)'`
  Claim: on unix an executable entry restores as 0700 and another as 0600
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(restore_is_refused_to_a_bearer_caller)'`
  Claim: `vault.restore` with the daemon token is refused
- C1.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(restore_to_another_path_writes_there)'`
  Claim: a target path writes there and not at the entry's path
Verify script: `docs/plans/worktrees-vault-1184-1004-v3-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - A merge conflict picks one whole vault
<!-- STAGE 2: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A merge conflict can lose a vault: picking a side and changing identity must keep every item the
operator may still want (D16).
<!-- STAGE 2: size -->
**Size:** ~25k tokens (`ralphy-git-read/src/lib.rs`, `vault/keystore.rs`, `vault/format.rs`, `vault/capture.rs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1000
<!-- STAGE 2: scope -->
**Scope:** An unmerged or unreadable vault offers two sides; the pick is recaptured by hash, the other side is kept to
copy from, and another identity closes the vault until the password.
**Commit subject:** `feat(daemon): a vault merge conflict picks one whole side`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/conflict.rs` - new: sides, pick, recapture, the other side, copy, discard
- `crates/ralphy-daemon/src/vault/verbs/conflict.rs` - new: `vault.sides`, `vault.pick`, `vault.other`, `vault.copy`, `vault.discard`
- `crates/ralphy-daemon/src/vault/verbs.rs` - the arms of the five verbs
- `crates/ralphy-daemon/src/vault.rs` - `mod conflict;`
- `crates/ralphy-daemon/src/vault/keystore.rs` - a closed state for another identity; delete the old identity after open
- `crates/ralphy-daemon/src/dispatch/verb.rs` - the five verbs
- `crates/ralphy-daemon/src/dispatch/tests.rs` - their rows
- `crates/ralphy-git-read/src/lib.rs` - split first (481 lines); then `index_stage`, on `READ_ONLY`
- `crates/ralphy-daemon/src/vault/tests/conflict.rs` - new: tests on a temp repo with a real merge conflict
- `crates/ralphy-daemon/src/vault/tests.rs` - one `mod conflict;` line
- `crates/ralphy-daemon/src/dispatch/verb/all.rs` - new: `Verb::ALL` moves here, split first (449 lines; ruling)
- `crates/ralphy-daemon/src/vault/access.rs` - `vault.read` refused where a secret may not travel (ruling)
- `crates/ralphy-daemon/src/wording.rs` - the `VaultSecretInClear` failure (ruling)
- `assets/wording/daemon.json` - its entry, text below (ruling)

**Rulings for this stage (parent, 2026-12-10):**
- Splits first, each in its own commit that changes no behavior, before the stage commit:
  `refactor(daemon): split the verb registry by its list of every verb` moves `pub const ALL` into an `impl Verb`
  block in the child module `dispatch/verb/all.rs` (V3, V4 and V5 together add about 60 lines to `verb.rs`; the
  ratchets read `from_query` and `effect_class` from `verb.rs`, so those stay). And `refactor(git-read): split ...`
  moves a group the file already has (the pointer / git-dir helpers) to a child module, re-exported at the same path.
- `vault.read` replies entry content in clear. ADR-0092 D14 keeps a hidden value off a connection that may not be
  encrypted, and V4 refuses `vault.reveal` and `vault.secret.save` there with `DaemonFailure::VaultSecretInClear`.
  Do the same for `VaultVerb::Read` (and `vault.other` if its reply carries content): in `vault/access.rs` add
  `carries_hidden_value` (exhaustive match, no wildcard), refused when `!secret_ok`, after the password rule. Add the
  variant with code `vault-secret-in-clear` to `wording.rs` and this exact entry to `assets/wording/daemon.json`
  after `vault-password-in-clear` (V4 adds the same lines, so the merge sees one entry):
  `"vault-secret-in-clear": {"cause": "a hidden value is never sent over a connection that is not encrypted",`
  `"remedy": "Open Ralphy on this computer, or through an https address.", "note": "A vault verb that carries a`
  `hidden value came on a request that may have crossed a network in clear text, so the daemon did not run it."}`
  (one JSON object, formatted like its neighbours). Test: `refusal(Read, Operator, false)` gives it; `true` gives
  `None`.

**Learned in Stage 1:** a version is picked by `hash`; only a JSON `true` confirms; `checkout_path(raw)` in
`verbs/entries.rs` is the one path rule (reuse it for any path from a payload); `entry_path`, `body_refusal` are
`pub(super)`, `hash_of` is `pub(crate)`. clippy refuses `map_err` that drops the error (`map_err_ignore`) and
`some_filter` in new lines. C2.4's "secret" is any item of the body: build it in the test body if the secret
verbs are not on this branch (they come with V4).

<!-- STAGE 2: order -->
**Order of operations:**
1. The two splits (rulings above), each its own commit.
2. Write the tests of C2.1–C2.7 first: two branches each change the vault, a merge leaves it unmerged.
3. The git read; `conflict.rs`; the verbs; the key store's closed state.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_unmerged_vault_offers_two_sides)'`
  Claim: `vault.sides` replies `ours` and `theirs`
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(picking_a_side_writes_it_and_recaptures_changed_files)'`
  Claim: after the pick, an entry whose file differs on this host gets a new version
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_other_side_is_kept_owner_only)'`
  Claim: `<id>.other.ralphy.vault` exists and is owner-only
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_item_only_in_the_other_side_can_be_copied_in)'`
  Claim: a secret only in the other side is in the vault after `vault.copy`
- C2.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_picked_side_with_another_identity_closes_the_vault)'`
  Claim: `vault.state` replies `closed` until `vault.open` with that side's password
- C2.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_old_identity_is_deleted_after_the_password_opens_the_side)'`
  Claim: after `vault.open` only the new identity file is in the store
- C2.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(discard_removes_the_kept_side)'`
  Claim: after `vault.discard` the other-side file is gone
Verify script: `docs/plans/worktrees-vault-1184-1004-v3-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The ADE: view, compare, restore and the conflict choice
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** UI from the existing Monaco module and the modal store, with confirmations that guard files on
disk.
<!-- STAGE 3: size -->
**Size:** ~25k tokens (`wb-monaco.ts`, `wb-file-viewer-read-only.ts`, the vault modal and store)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1000
<!-- STAGE 3: scope -->
**Scope:** The modal shows an entry read-only, compares two versions, restores with confirmations, and asks to pick a
side of a conflict.
**Commit subject:** `feat(ade): view, compare and restore a vault entry, and pick a side of a conflict`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-vault-view.ts` - new: the read-only view, the version list and the diff
- `crates/ralphy-daemon/assets/ui/wb-vault-restore.ts` - new: Restore, Restore to, and their confirmations
- `crates/ralphy-daemon/assets/ui/wb-vault-conflict.ts` - new: the side choice and the other side's items
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - the three section blocks
- `crates/ralphy-daemon/ui-tests/wb-vault-restore.test.mjs` - new: tests of view, restore and conflict
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new test file
- `tests/browser/files/wb_vault_restore_1000.py` - new: browser check of view and restore
- `changelog.d/1000.md` - one sentence: vault entries can be viewed, compared and restored

**Learned in Stages 1 and 2:**
- Read the reply shapes from the fixtures, not from guesses: `vault.read(--binary)`, `vault.restore(--confirm,
  --overwrite)`, `vault.sides`, `vault.pick`, `vault.other`, `vault.copy`, `vault.discard` in
  `ui-tests/fixtures/`. A version is named by `hash`; only a JSON `true` confirms (`restore`, `overwrite`).
- The conflict is known from `vault.sides` (`conflict: true` with `ours` and `theirs`); C3.6's "state unmerged"
  means that reply. A pick is refused while an earlier other side is still kept (`vault-other-side-kept`): the
  section offers Discard first. `vault.other` may reply `opens: false` (another identity): then the section says the
  other side opens after its password, and shows no Copy.
- `vault.read` is refused where a secret may not travel (`vault-secret-in-clear`); the browser check runs on
  loopback, so it is not refused there.
- `assets/ui/globals.d.ts` is at 493 lines and `ui-tests/harness.mjs` at 479: if this stage grows either past the
  cap, split it first in its own commit. A new module is registered in `main.ts`, `harness.mjs`
  (`MODULE_COMPONENTS`) and `src/tests/shell_modules.rs` (`SHELL_FAMILY`): consequences, one path per bullet under
  Deviations. New TS uses `toSorted()`, not `sort()`, and no component method is named `valueOf`.

<!-- STAGE 3: order -->
**Order of operations:**
1. Write the UI tests of C3.1–C3.7 first.
2. The three sections; the browser check on a scratch daemon; the changelog fragment.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a text entry opens read-only)`
  Claim: the Monaco view of an entry is created with `readOnly: true`
- C3.2 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: two versions of a text entry show as a diff)`
  Claim: choosing two versions opens the diff view
- C3.3 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a binary entry shows size hash and dates with restore and download and no compare)`
  Claim: a binary entry shows the three facts and no Compare
- C3.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: restore shows its target and asks first)`
  Claim: the confirmation names the target path
- C3.5 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: restore over an existing file shows the difference and asks again)`
  Claim: a reply that needs `overwrite` opens a second confirmation with the difference
- C3.6 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: an unmerged vault asks to pick one side)`
  Claim: state `unmerged` shows Ours and Theirs
- C3.7 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: an item only in the other side has copy into the vault)`
  Claim: each other-side item has a Copy button that sends `vault.copy`
- C3.8 · Proof: `python tests/browser/files/wb_vault_restore_1000.py`
  Claim: in a real browser a deleted file is restored from the modal
- C3.9 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragment `changelog.d/1000.md` passes the changelog check
Verify script: `docs/plans/worktrees-vault-1184-1004-v3-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---
