# Vault profiles, vault shell, and the vault leaves git (epic #1405) - Staged Execution Plan

<!-- scaffolded 2026-12-15 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/vault-1405.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/vault-1405-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/vault-1405.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/vault-1405.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/vault-1405-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/vault-1405/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/vault-1405.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/vault-1405.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close vault-1405 with end-to-end summary`, so the tree ends clean.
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
- Working-tree policy: stash-authorized (`## Stage 0`).
- Reviewer: deep  # 7 stages + new public CLI flags and a CLI command + a new persisted field in the
  vault body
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
`chore(plans): land vault-1405 staged plan + verify scripts`: the plan, `_verify.py`,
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
Epic #1405 builds the two proposed amendments of ADR-0092 dated 2026-12-15 (PR #1403): "vault profiles, `vault
shell` and `--in`" (D17, D18, D11/D12/D10/D14 changed) and "the vault leaves git" (D2 changed, D2a–D2d, D16
changed), plus the hidden-field fix #1404. Ten issues (#1404, #1406–#1413) become seven stages, cut by the code each
one changes so that every stage ends with a testable change:

| Stage | Issues | What it builds |
|-------|--------|----------------|
| 1 | #1404 | ADE: a kept hidden field shows dots and the eye loads its value to edit |
| 2 | #1406, #1407, #1408 (daemon) | the kept copy (D2c, D16 over it), the exclude line (D2), one vault per repo (D2a), `tracked` in `vault.state` (D2d) |
| 3 | #1409 | the "only on this computer" attention request (D2b) |
| 4 | #1410, #1411 (`--dry-run`), #1413 | profiles in the body, `run` with no `--secret`, `--profile`, `--dry-run`, `--in` |
| 5 | #1406, #1407, #1408 (ADE) | two boxes for every side pick, Restore, Remove from git; the `.gitattributes` verb and warning removed |
| 6 | #1412 | `ralphy vault shell` |
| 7 | #1410, #1411, #1412 (ADE) | profile chips and menu, the collision line, the Command panel and its console row |

Decomposition details (each one cuts dispatch-registry churn; one new verb touches about ten files):
- No dispatch verb is added. The side pick of D2c reuses `vault.sides` and `vault.pick` with two new sides,
  `disk` and `saved`; Restore is `vault.pick` with `saved` when the file is gone. "Remove from git" is the existing
  `changes.untrack` (the CLI runs `git rm --cached`; the store already sends it). Profiles ride on
  `vault.secret.save` (operator only) and `vault.env`; `--in` and `--dry-run` are payload fields; `vault shell`
  calls `vault.env` with `shell: true`. One verb is removed: `vault.attributes` (Stage 5 alone, with the UI that calls it).
- Stage 2 owns the daemon half of track A, so the vault write path changes in one place. Stage 5 builds
  after Stage 4 only because both edit `vault/verbs.rs`.

Constraints: the ADR text is proposed in PR #1403; this branch is built on it. Where the code and the ADR
differ, the ADR wins unless this plan records a decision. Decisions recorded here:
- D2d's UI text follows the approved mock v4 (#1408): the button is "Remove from git", and the sentence about old
  commits lives in `docs/vault.md`, not in the modal. Stage 2 edits D2d's text in the ADR to match.
- The only-here request (D2b) sends no Telegram message: it is not urgent.
- A vault with no kept copy (made before this change) is adopted on its first read: the daemon writes the kept
  copy and asks nothing.
- `vault shell` finds the operator's shell by the rule the free ADE console uses (`default_shell`, moved to
  `ralphy-proc-util`); a test points it at a helper child through `PATH` (Windows) or `SHELL` (elsewhere), never
  through a new setting.

In scope: the seven stages below, their tests, `docs/vault.md`, `docs/DESIGN-SYSTEM.md` entries, one changelog
fragment per issue (`kind: internal`: no release has shipped the vault).
Out of scope: history rewrite of an old vault (D2d: Ralphy never rewrites history); the file template of D17's
"not decided" option; the vault marks of a worktree's FILES tree (they read `vault.list`, which after D2a lists the
registered checkout's entries at the same relative paths). Blocked externally: the per-adapter terminal
measurement of D18 needs each vendor CLI signed in (Stage 6 manual).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: a profile name outside `^[a-z0-9][a-z0-9_-]{0,31}$` is refused (C4.4); an `--in` folder outside every
  registered project fails as the current directory does (C4.12); a side other than the four is refused (C2.7);
  existing: `variable_name` in `vault/verbs/cli.rs` for variable names.
- failure modes: an outside change blocks every write until a pick (C2.5, C2.9); a collision fails before the child
  starts (C4.7, C4.14); `vault shell` without a terminal fails with the advice (C6.1); the kept-copy write fails →
  the verb fails with its context, the root file is already written (Stage 2 order step 3).
- idempotency / retry: the exclude line is written once (C2.1); a pick of the side already at the root rewrites
  the same bytes (C2.6); `changes.untrack` on an untracked file answers `NotTracked` (existing:
  `ralphy-core/src/worktree/untrack.rs`).
- authorization: a bearer cannot change profiles (C4.2); the bearer reach of `vault.env` with `shell` and `in` is
  the reach of `vault.env` (existing: `vault/access.rs` `bearer_reaches`); `--in` from an agent worktree is refused
  (C4.11); `vault.pick` with the new sides stays operator only (existing: `vault/access.rs`).
- concurrency / ordering: the kept copy is written under the WRITES lock with the root file (Stage 2 order step 3;
  existing: `vault_file::change`); a capture that runs after an outside change writes nothing (C2.9).
- data lifecycle: `profiles` is a persisted body field with a serde default, skipped when empty (C4.1); a profile
  disappears when no secret uses it (C7.2); the kept copy lives with the other `<id>.*` store files and is removed
  with them (Stage 2 files: `keystore.rs`); the record of use gains `profile` and `in` with serde defaults (C4.9).
- external-dependency failure: `git` reads (`is_tracked`, `is_ignored`) fail → `vault.state` answers without
  `tracked` and logs (Stage 2 order step 5); no cloud provider in a test (Stage 3 uses the existing test ports).
- state transitions: `vault.state` gains `changed` and `gone` beside `none | closed | open` (C2.5, C2.8); the
  only-here request starts and ends on send results and dismissals (C3.1–C3.5).
- observability: every `vault shell` and `run` is a use with its profile (C4.9, C6.4); `--dry-run` is not a use
  (C4.8); the opening line of `vault shell` names the variables (C6.3); an outside change is logged once per
  detection (Stage 2 order step 3).

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Profiles in the body.** `Secret { name, fields, profiles: Vec<String> }`, `#[serde(default, skip_serializing_if =
  "Vec::is_empty")]`, body version stays 1. Rejected: a `profiles` map at the body root (name → secrets): a rename of
  a secret must then edit two places, and an older daemon that rewrites the vault drops the map and every secret
  loses its profiles at once.
- **Profile name.** `^[a-z0-9][a-z0-9_-]{0,31}$`, `dev` always present. Rejected: free text: it must survive as a
  CLI argument and in `RALPHY_VAULT=REPO/PROFILE` in a prompt, where spaces and quotes break.
- **The kept copy.** `<store>/vaults/<id>.last.ralphy.vault`, owner-only, the exact bytes the daemon last wrote.
  Rejected: a hash only: it cannot put a deleted vault back (D2c Restore).
- **The changed state.** `vault.state` `state: "changed" | "gone"`; `vault.sides` and `vault.pick` take `side:
  "disk" | "saved"` beside `"ours" | "theirs"`. Rejected: a new verb pair: about ten registry files each, and the ADE
  then has two ways to pick a side, which D2c and the D16 change forbid.
- **The record of use.** `Use` gains `profile: Option<String>` and `in: Option<String>` (serde default); `UseVerb`
  gains `Shell`. Rejected: one free-text `detail` field: the uses list of the ADE must show the profile as a value.
- **`vault.env` payload.** `{ secrets?, profile?, dry_run?, shell?, in?, program, args }`; no flag means profile
  `dev`. Rejected: a separate `vault.shell` verb: the same reach rule written twice.
- **`default_shell` moves.** `ralphy_proc_util::default_shell() -> OsString`, used by the console spec and `vault
  shell`. Rejected: a copy in `ralphy-cli`: the console and `vault shell` would drift on Windows.
- **A dev-dependency edge.** `ralphy-cli` gets `ralphy-pty` (workspace crate) under `[dev-dependencies]` for the
  terminal test of `vault shell`. Rejected: a unit test of the spawn spec only: it cannot show that the guard lets a
  real terminal through.

## Alternatives considered
- One stage per issue (10 stages): five registry-touching stages and three UI stages on one markup file, each
  waiting for the last; rejected for the churn the decomposition details above remove.
- Daemon and ADE of each issue in one stage: each stage would read about 70k tokens and own both the registry
  and the modal markup, so no two stages could run together.

## Global conventions
- Stage gates: while working, run only the stage's named proofs (`cargo nextest run -p <crate> --locked -E
  'test(<name>)'`, `node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`). Before the commit, the whole
  suite of each crate the stage changed (Known traps). After the commit, the verify script runs ONE `cargo run -q -p
  xtask -- gate --fast` (8–10 min on Windows: every lint row, the UI suite, the daemon's source pins), then the
  crate suites with `--retries 2`, which are also the proof runs. At integration the parent re-runs the proofs
  (`STAGED_PLAN_PROOFS_ONLY=1`) but not the gate when the stage's gate log at the same commit is green (the operator
  approved this on 2026-12-06); a cherry-picked stage keeps the full gate.
- Final gates: `cargo run -q -p xtask -- gate --fast`, then the Windows suite `cargo nextest run --workspace --locked
  --retries 2` and `cargo test --doc --workspace --locked`, then `cargo run -q -p xtask -- changelog --check`
  (AGENTS.md: the local run is the only Windows test before a merge; a pull request runs the Linux suite).
- Known traps:
  - Size: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines; a `.rs` or `.ts` line at most 100
    characters. A file a stage grows near the cap is split first, in its own commit that changes no behavior
    (ADR-0022; ADE modules by ADR-0073), subject `refactor(<crate>): split <file> by <responsibility>`. Near the cap
    now: `vault/tests/cli.rs` 448, `ralphy-cli/tests/verbs/vault_cli.rs` 449, `vault/tests/capture.rs` 482,
    `vault/cloud/tests.rs` 489, `ralphy-proc-util/src/lib.rs` 490, `dispatch/tests.rs` 476. Measure with `wc -l`.
  - Complexity: a production function scores at most 10 (`cargo run -q -p xtask -- complexity --check --base main`;
    oxlint for TypeScript); no new exception line.
  - Rust baseline (AGENTS.md): no `unwrap`/`expect` on a recoverable path, no `let _ =` on a `Result`, lowercase
    errors with `.context()`; a closed set is an `enum` matched exhaustively. No new trait or crate; the one new
    dependency edge is the door above.
  - Every new test is seen red alone: one production mutation, only the new test fails, revert, and a line `red:
    <file> <mutation> fails <test>` in the commit body.
  - Before the commit, run each changed crate's whole suite (`cargo nextest run -p ralphy-daemon --locked --retries
    2`; `-p ralphy-cli`, `-p ralphy-proc-util`, `-p xtask` when touched or when a ratchet moved).
  - Load-flaky tests fail under parallel load and pass alone, on `main` too: `tests::console_usage::*`,
    `repo_facts_reads`, the mux flood test, the UI tests of `worktree.add`, Run scripts and `wb-console-frames`.
    `--retries 2` absorbs them; name one that passed only on a retry in the report.
  - Golden fixtures: a changed reply gets its fixture through `golden::check("<type>", value, &[])`, written with
    `UPDATE_GOLDEN=1` into `crates/ralphy-daemon/ui-tests/fixtures/<type>.json`; a ui-test reads it through
    `fixture("<type>")` and `ui-tests/index.mjs` imports that test.
  - Ratchets: `reply_fields` (`FLAT_REPLIES` in `crates/xtask/tests/ui_contract/reply_fields.rs`), `failure_free_text`
    (a failure is a `DaemonFailure` in `src/wording.rs` with its text in `assets/wording/daemon.json`),
    `markup_bindings`, the source pins of `src/tests/shell_modules.rs` (a new ADE module), `peer_reply_pin` (a change
    to a page type it lists, such as `VaultState`, moves its hash: the new field or value is optional, the peer
    protocol version stays, the hash and one comment line change). Only Stage 5 changes the dispatch registry (it
    removes `vault.attributes`); any other stage that needs a verb STOPs.
  - Line endings: write every file with LF; CRLF failed oxfmt before (a CRLF copy under `eol=lf`: `git rm --cached
    <f>` then `git checkout <f>`). Write files with the editor tool, never a Bash heredoc. When `oxfmt` fails, the
    first command of its log without `--check` writes the format.
  - Judge a command by its exit code, never through `| tail`. `gh` in Bash: `unset GH_TOKEN` first.
  - Never stop a process by its name: the operator's own daemon runs on this machine. Stop only a PID your script
    started. Never run `scripts/update-ralphy.ps1`. No proof touches `~/.ralphy` or the root `.ralphy.vault` of this
    repo (the operator's live vault).
  - Never reach Google or any outside host. Never read `.ralphy/spike-1325/client.json` or
    `.ralphy/gdrive-client.json` (a real OAuth secret).
  - Git in a test: a scratch repo from `tempfile`, `git init` with a local `user.email`; an agent worktree is made as
    `src/vault/tests/locate.rs` makes it. The daemon never spawns a git write (ADR-0036); reads go through
    `ralphy_git_read`, and the exclude file is found with `ralphy_git_read::{git_dir, common_dir}` + `info/exclude`.
  - ADE: a new `.ts` module, never `.js`; `import type`; the markup holds bindings only; a reply is narrowed where it
    enters; no `any`, no cast; a new `*.test.mjs` runs only when `ui-tests/index.mjs` imports it; a new component
    gets its `docs/DESIGN-SYSTEM.md` entry first; UI text is short and literal for readers of English as a second
    language (one line and a short button, no paragraph; ADR-0065 §10); jscpd fails a new duplicated block.
  - Text a user reads never cites an ADR or an issue; cite the ADR in a `//` comment.
  - Disk: each tree's `target/` grows to about 30 GB. The parent deletes an integrated stage tree's `target/` before
    it removes the tree.
  - The Ralphy guard hook refuses `git worktree add` from Bash; PowerShell with backslash paths works.
  - Subagents read the AGENTS.md of the session start: this list carries the rules that matter here.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Vault**, **Vault secret**, **Vault
  profile**, **Vault id**, **Checkout**, **Cloud copy**, **Cloud space**, **store**, **Agent worktree**); never
  "environment" or "config" for a profile. No command prints a hidden value (D11), `--dry-run` included; `vault
  shell` prints no value either. The daemon never commits (ADR-0072 D8). The public Rust API of each crate keeps its
  paths (add or re-export, never move without a re-export). The body version stays 1.
- Commit style: one commit per stage, holding the code and its report
  `vault-1405-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says
  `split first` makes that split commit before its stage commit. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails
  <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the run tree is `C:/Dev/ralphy` on branch `feat/vault-1405`. An isolated stage gets its own
  worktree of the run tree's `HEAD` under the Worktree root, made from PowerShell. Every shell in a tree runs with
  `CARGO_TARGET_DIR` unset (the verify scripts set it to `<tree>/target`), so two trees never share a target dir.
  No other setup: the checkout alone suffices.
- Shared runtime: no test binds a fixed port: a daemon a test starts binds `127.0.0.1:0` with its own temp store
  (`RALPHY_DAEMON_DIR`), and is stopped through its handle. Scratch repos come from `tempfile`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Vault profiles, vault shell, and the vault leaves git (epic #1405).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/vault-1405.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: feat/vault-1405
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/vault-1405-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/vault-1405-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/vault-1405-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -m "staged-plan-vault-1405-pre"` (tracked changes only, no `-u`: the untracked
     `.ralphy.vault` at the root is the operator's live vault and stays on disk); then add the line `/.ralphy.vault`
     to `.git/info/exclude` once (the line D2 writes anyway), so the clean-tree checks pass; record the stash ref in
     the log + parent summary.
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
`docs/plans/reports/vault-1405_reviewer_<seq>.md`, `<seq>` from `001` per run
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
|------|--------|
| `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` | 1, 5, 7 (hotspot accepted) |
| `docs/vault.md` | 2, 4, 6 (hotspot accepted) |
| `crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts` | 1, 7 |
| `crates/ralphy-daemon/src/vault/capture/vault_file.rs` | 2 |
| `crates/ralphy-daemon/src/vault/locate.rs` | 2, 4 |
| `crates/ralphy-daemon/src/vault/verbs.rs` | 4, 5 |
| `crates/ralphy-daemon/src/vault/verbs/cli.rs` | 4, 6 |
| `crates/ralphy-daemon/src/vault/uses.rs` | 4, 6 |
| `crates/ralphy-daemon/src/wording.rs`, `assets/wording/daemon.json` | 2, 4 |
| `crates/ralphy-daemon/src/vault/tests.rs`, `vault/tests/conflict.rs` | 2, 4 |
| `vault/verbs/open.rs`, `vault/tests/keystore.rs`, the `vault.state` fixtures, `ratchets/peer_reply_pin.rs` | 2, 5 |
| `crates/ralphy-daemon/src/vault/tests/cli_profiles.rs` | 4, 6 |
| `crates/ralphy-cli/src/vault.rs`, `crates/ralphy-cli/src/vault/run.rs` | 4, 6 |
| `crates/ralphy-cli/tests/verbs/main.rs` | 4, 6 |
| `docs/DESIGN-SYSTEM.md`, `crates/ralphy-daemon/assets/ui/styles/08-modals.css` | 5, 7 |
| the dispatch registry (`dispatch/verb.rs`, `verb/all.rs`, `verb/class.rs`, `argv.rs`, `dispatch/tests.rs`, `vault/access.rs`) | 5 |

## End-to-end verification (after final stage)
The Final gates and `verify-all` prove every check. Left unproven, run by hand at the final `HEAD`:
1. `git grep -n "vault.attributes\|attributesMissing\|gitattributes" -- crates/` prints nothing but the
   `.gitattributes` of the repo itself.
2. `git grep -n "At least one\|at least one --secret" -- crates/ralphy-cli docs/vault.md` prints nothing.
3. The manual checks of Stages 2, 5 and 6 are listed with their result in the End-to-end summary; the per-adapter
   terminal table of Stage 6 is `human-required` until the operator fills it.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | A hidden field shows dots and the eye loads its value | standard | standard | sonnet | 5/5 | f5f6f7b55 | integrated | `vault-1405-stage-1-report.md` |
| 2 | The daemon keeps the vault it last wrote, out of git | critical | extended | opus | 13/13 | 6987b2b15 | integrated | `vault-1405-stage-2-report.md` |
| 3 | The vault only on this computer raises a request | standard | standard | sonnet | 7/7 | 3497ef662 | integrated | `vault-1405-stage-3-report.md` |
| 4 | Vault profiles, run without --secret | critical | extended | opus | 15/15 | 457ecaf04 (+2 splits) | integrated | `vault-1405-stage-4-report.md` |
| 5 | Two boxes, Restore, Remove from git | standard | extended | opus | 7/7 | 888bb47b0 | integrated | `vault-1405-stage-5-report.md` |
| 6 | ralphy vault shell | critical | extended | opus | 6/6 | f3dfd235b | integrated | `vault-1405-stage-6-report.md` |
| 7 | Profile chips, the collision line, the Command panel | standard | extended | opus | 7/7 + C7.8 | b9400b79d | integrated | `vault-1405-stage-7-report.md` |

Checks proven come from each stage's verify stamp on the main tree at its integration, not from `verify-all`.

After the run:
- The first final-gate run stopped at the Windows workspace suite: Claude Code ended the job when the machine
  ran low on memory. It ran again, with 8 build jobs, at `7f86a1324`: Windows suite 4883/4883, doctests,
  `changelog --check` and `verify-all` all green.
- The Linux CI failed `the_first_line_of_shell_names_the_variables_and_no_value`: the PTY output closes before
  the exit can be read. Fixed in the test (`f996aad0a`); CI green.
- Reviewer gate (deep): `pass-with-fixes`, `docs/plans/reports/vault-1405_reviewer_001.md`. Fix round
  `04b05b97d` (six items). After it: Stages 2, 3, 4, 7 proofs green, `gate --fast` ok, Windows suite
  4886/4886, doctests and `changelog --check` ok.
- Parent ruling: the Stage 6 pick conflicted only in `peer_reply_pin.rs` (Stages 5 and 6 each moved the hash
  at version 7). The parent kept both comment lines and set the hash the ratchet printed for the combined
  types; Stage 6's full verify then passed.
- End-to-end grep 1 finds only the vendored Monaco file list and tests or comments that name `.gitattributes`;
  grep 2 finds nothing.
- Manual checks: Stage 2 (git switch gives `changed`, then `gone`) passed in a throwaway test; Stage 5's
  browser check passed 6/6. Stage 7: the live check of #1410 passed (`VALUE=***`; `--dry-run` prints names and
  sources only). Its browser check found the Command panel's profile selector dead (the `x-for` variable
  shadowed the component's `profile`); fixed in `cdc3f1d2c` and checked again in the browser. Open:
  Stage 6's per-adapter terminal table, its Windows console check and Ctrl+C check (human-required).
- Noticed, not touched (the agent-worktree listing of `vault/cloud/for_main.rs` was fixed in `04b05b97d`):
  `wb-vault-entries.ts` still handles the `vault-ignored` warning the daemon no longer
  sends; the only-here attention row keeps the tooltip "Open the vault password check" (`wb-attention.ts`);
  the ADE repeats the daemon's variable-name rule (`variableName` in `wb-vault-profiles.ts`), because the
  `vault.secrets` reply gives no `variable`.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - A hidden field shows dots and the eye loads its value to edit
<!-- STAGE 1: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Typical ADE work inside one component; the one risk is a revealed value left in the form after
  cancel, which C1.4 pins.
<!-- STAGE 1: size -->
**Size:** ~22k tokens (`wb-vault-secrets.ts`, `wb-vault-dialog.part.html`, `ui-tests/wb-vault-secrets.test.mjs`,
  `ui-tests/vault-page.mjs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1404
<!-- STAGE 1: scope -->
**Scope:** When the operator edits a secret, a hidden field that has a value shows the dots placeholder and an eye;
  the eye loads the value into the input through `vault.reveal`; an empty field still keeps the value on save.
**Commit subject:** `fix(ade): a hidden vault field shows dots when edited, and the eye loads its value`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts` - `FormRow` knows the field has a stored value; a method loads
  it through `vault.reveal` into `row.value`; cancel and close clear every loaded value
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - the dots placeholder and the eye button of a kept
  hidden row, as bindings only; hotspot accepted: one markup part per tab would split the one modal the DESIGN-SYSTEM
  entry describes / a closing markup-only stage cannot be tested apart from the code it binds
- `crates/ralphy-daemon/ui-tests/wb-vault-secrets.test.mjs` - the tests of C1.1–C1.4
- `changelog.d/1404.md` - new, `kind: internal`

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the four tests (C1.1–C1.4) against the existing harness of `wb-vault-secrets.test.mjs`; see them fail.
2. `rowOf`: a kept hidden field whose `set` is true starts with `value: ""` and a flag for the stored value; the
   placeholder is `DOTS`; a new hidden row keeps the placeholder `Value` and has no eye.
3. The eye: `vault.reveal` for the secret and field, its value into the input; the row then sends its value as any
   edited row does (`sendsValue`). Reuse the eye icon and class of the secrets list; no new CSS.
4. Cancel, the modal close and a save clear every loaded value from the form.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `node --test --test-name-pattern="^a kept hidden field shows the" crates/ralphy-daemon/ui-tests`
  Claim: editing a secret whose hidden field has a value shows the placeholder `••••••••` and the eye; a new hidden
    row shows `Value` and no eye (test `a kept hidden field shows the dots and the eye, and a new hidden row shows
    Value and no eye`)
- C1.2 · Proof: `node --test --test-name-pattern="^saving a kept hidden field left" crates/ralphy-daemon/ui-tests`
  Claim: a save with that field empty sends the field with no `value` key (test `saving a kept hidden field left
    empty sends no value`)
- C1.3 · Proof: `node --test --test-name-pattern="^the eye fills the field with" crates/ralphy-daemon/ui-tests`
  Claim: the eye sends `vault.reveal`, the input holds the revealed value, and a save after an edit sends the edited
    value (test `the eye fills the field with its value, and a save sends the edited value`)
- C1.4 · Proof: `node --test --test-name-pattern="^cancel and close leave no revealed" crates/ralphy-daemon/ui-tests`
  Claim: after the eye, cancel and the modal close leave no row value equal to the revealed value (test `cancel and
    close leave no revealed value in the form`)
- C1.5 · Proof: `grep -nE '^kind: internal$' changelog.d/1404.md (present)`
  Claim: the fragment is internal, as no release has shipped the vault
Verify script: `docs/plans/vault-1405-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The daemon keeps the vault it last wrote, keeps the vault out of git, and gives one vault per repo
<!-- STAGE 2: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** The kept copy decides which vault file survives an outside change; a wrong comparison either
  writes over a file the operator restored or asks on every read. It also changes which checkout a worktree's verb
  reaches (D2a).
<!-- STAGE 2: size -->
**Size:** ~48k tokens (`vault_file.rs`, `keystore.rs`, `verbs/open.rs`, `verbs.rs`, `verbs/conflict.rs`,
  `conflict.rs`, `locate.rs`, `verbs/entries.rs`, `cloud.rs` write and send part, `cloud/for_main.rs` 250–260,
  `tests/locate.rs`, `tests/conflict.rs`, `tests/keystore.rs`, `docs/vault.md`)
**Depends on:** none
<!-- STAGE 2: items -->
**Items:** #1406 (daemon), #1407 (daemon), #1408 (daemon: `tracked`, docs)
<!-- STAGE 2: scope -->
**Scope:** The daemon keeps an owner-only copy of the vault it last wrote, refuses to write a vault that changed or
  went away outside it until the operator picks `disk` or `saved` through `vault.sides`/`vault.pick`, adds the
  exclude line on create and open, says in `vault.state` whether git tracks the vault, and answers a vault verb from
  an agent worktree with the registered checkout's vault.
**Commit subject:** `feat(vault): the daemon keeps the vault it last wrote, and keeps the vault out of git`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/keystore.rs` - `last_path` (`<id>.last.ralphy.vault`) and its owner-only write
  by the D7 routine; the file goes with the other `<id>.*` files
- `crates/ralphy-daemon/src/vault/capture/vault_file.rs` - every write (`replace`, `write_whole`, `write_first`)
  refreshes the kept copy under the WRITES lock; a read compares the root file with the kept copy and answers
  `BodyError::Changed` or `BodyError::Gone`; no kept copy adopts the file
- `crates/ralphy-daemon/src/vault/capture.rs` - the capture treats `Changed` and `Gone` as "write nothing"
- `crates/ralphy-daemon/src/vault/changed.rs` - new: the `disk` and `saved` sides (time; counts when the disk file
  opens with the identity), the pick, the restore
- `crates/ralphy-daemon/src/vault.rs` - `mod changed`, `mod exclude`
- `crates/ralphy-daemon/src/vault/exclude.rs` - new: `/.ralphy.vault` in `<common git dir>/info/exclude`, once,
  unless git already ignores the file
- `crates/ralphy-daemon/src/vault/verbs/entries.rs` - `append_line` shared with `exclude.rs`; the new `BodyError`
  variants map to `DaemonFailure::VaultChanged`
- `crates/ralphy-daemon/src/vault/verbs/open.rs` - `state: "changed" | "gone"`, `tracked`, the exclude line on
  create and open
- `crates/ralphy-daemon/src/vault/verbs/conflict.rs` - `vault.sides` and `vault.pick` route to `changed.rs` when the
  state is `changed` or `gone`; any other side value is refused; `vault/verbs.rs` is not edited (Stage 4 owns it)
- `crates/ralphy-daemon/src/vault/conflict.rs` - its `write_whole` call passes the store
- `crates/ralphy-daemon/src/vault/locate.rs` - D2a: `checkout_holding` and `checkout_root` answer the registered
  checkout for a folder in one of its agent worktrees
- `crates/ralphy-daemon/src/vault/cloud.rs` - a changed or gone vault is not sent until the pick
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` - the exhaustive match on `BodyError`
- `crates/ralphy-daemon/src/vault/cloud/install.rs` - its `write_first` / `write_whole` calls pass the store
- `crates/ralphy-daemon/src/wording.rs` - `DaemonFailure::VaultChanged`
- `assets/wording/daemon.json` - its text: `The vault file changed outside Ralphy. Pick the one to keep.`
- `crates/ralphy-daemon/src/vault/tests.rs` - `mod changed; mod out_of_git;`
- `crates/ralphy-daemon/src/vault/tests/changed.rs` - new: C2.4–C2.11
- `crates/ralphy-daemon/src/vault/tests/out_of_git.rs` - new: C2.1, C2.2, C2.12
- `crates/ralphy-daemon/src/vault/tests/locate.rs` - the worktree test becomes C2.3
- `crates/ralphy-daemon/src/vault/tests/conflict.rs` - the D16 tests keep passing with the kept copy (C2.13)
- `crates/ralphy-daemon/src/vault/tests/keystore.rs` - the kept copy is removed with the other files
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state.json` - regenerated with `tracked`
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state--none.json` - regenerated with `tracked`
- `crates/ralphy-daemon/ui-tests/fixtures/vault.sides--changed.json` - new golden fixture for Stage 5
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state--changed.json` - new golden fixture for Stage 5
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state--gone.json` - new golden fixture for Stage 5
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the `VaultState` hash and one comment line
- `docs/vault.md` - the vault stays out of git, one vault per repo, the kept copy and the pick, Remove from git and
  what old commits keep (with the advice to change the password); hotspot accepted: one doc per feature would split
  the one user doc of the vault / a closing docs-only stage leaves each earlier stage undocumented
- `docs/adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md` - D2d's text matches the approved mock: the
  button "Remove from git", the sentence about old commits in `docs/vault.md`
- `changelog.d/1406.md` - new, `kind: internal`
- `changelog.d/1407.md` - new, `kind: internal`

<!-- STAGE 2: order -->
**Order of operations:**
1. Write C2.4–C2.11 in `tests/changed.rs` and C2.1, C2.2, C2.12 in `tests/out_of_git.rs` (scratch repos from
   `tempfile`; the agent worktree as `tests/locate.rs` makes it); change the worktree test of `tests/locate.rs` to
   C2.3. See each fail.
2. `keystore.rs`: `last_path`, the owner-only write, removal with the other files.
3. `vault_file.rs`: after each write, write the kept copy under the same lock; a failed kept-copy write fails the
   verb with context. `load` compares bytes: equal → as today; differ → `Changed`; root gone and kept present →
   `Gone`; no kept copy → write it and go on. Log one `info` line per detection, with the vault id, never bytes.
4. `changed.rs` and the routing in `verbs/conflict.rs`: `vault.sides` answers `[{side:"disk",…},{side:"saved",…}]`
   with `modified` times and, when the file opens, `entries` and `secrets` counts; `vault.pick` `disk` keeps the
   root file and refreshes the kept copy, `saved` writes the kept copy to the root. D16 keeps `ours`/`theirs`.
5. `exclude.rs` and `open.rs`: on create and open, `ralphy_git_read::is_ignored` false → append the line to
   `info/exclude` of the common git dir (`ralphy_git_read::{git_dir, common_dir}`), once. `tracked` from
   `ralphy_git_read::is_tracked`; a failed git read leaves `tracked` out and logs.
6. `locate.rs`: D2a. Run the whole vault suite: every verb now reaches the registered checkout from a worktree.
7. The capture, cloud and `for_main` arms; the failure and its text; the fixtures with `UPDATE_GOLDEN=1`; the
   peer pin; `docs/vault.md`; the ADR line; the fragments.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(creating_a_vault_adds_the_exclude_line_once)'`
  Claim: create adds `/.ralphy.vault` to `info/exclude` of the common git dir; a second open adds nothing; a repo
    whose `.gitignore` ignores the file gets no line; no tracked file of the repo changes
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_verb_from_an_agent_worktree_uses_the_vault_of_its_registered_checkout)'`
  Claim: `vault.add` and `vault.list` from an agent worktree write and read the registered checkout's vault; no
    `.ralphy.vault` appears in the worktree
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_folder_inside_an_agent_worktree_belongs_to_its_registered_checkout)'`
  Claim: `checkout_holding` of a folder in an agent worktree is the canonical registered checkout
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(each_write_keeps_a_copy_of_the_vault_in_the_store)'`
  Claim: after create, add and a secret save, `<id>.last.ralphy.vault` holds the root file's bytes
- C2.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_replaced_from_outside_is_not_written_until_the_operator_picks)'`
  Claim: after an outside replace, `vault.state` says `changed`, `vault.add` fails with `vault-changed`, and the
    root file's bytes are the outside bytes
- C2.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(picking_the_file_on_disk_keeps_it_and_refreshes_the_kept_copy)'`
  Claim: `vault.pick` `disk` leaves the root bytes, the kept copy equals them, and the state is no longer `changed`
- C2.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(picking_the_saved_copy_puts_it_back_at_the_root)'`
  Claim: `vault.pick` `saved` writes the kept bytes to the root; a side `other` is refused
- C2.8 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_deleted_vault_is_restored_from_the_kept_copy)'`
  Claim: with the root file deleted, `vault.state` says `gone` (not `none`), and `vault.pick` `saved` puts it back
- C2.9 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_capture_after_an_outside_change_does_not_overwrite_the_file)'`
  Claim: a changed vault entry file captured after the outside change leaves the root vault bytes unchanged
- C2.10 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_sides_of_a_changed_vault_show_counts_only_when_the_file_opens)'`
  Claim: both sides carry `modified`; the disk side carries counts when it opens with the identity and none when
    it does not
- C2.11 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_from_before_the_kept_copy_is_adopted_without_a_question)'`
  Claim: a vault with no kept copy opens as `open`, and the kept copy then exists
- C2.12 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_state_of_a_vault_says_whether_git_tracks_it)'`
  Claim: `tracked` is true in a repo that tracks `.ralphy.vault` and false after `git rm --cached`
- C2.13 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(picking_a_side_writes_it_and_recaptures_changed_files)'`
  Claim: the D16 pick still writes the picked side and recaptures, with the kept copy in place
Verify script: `docs/plans/vault-1405-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** in a scratch repo with a vault on a branch that tracks an older vault: `git
  switch` to that branch makes `vault.state` `changed`; the switch back makes it `gone` (the measured case of D2c).
  Use a temp `RALPHY_DAEMON_DIR`, never `~/.ralphy`.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The vault that is only on this computer raises an attention request
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** A new attention kind on the existing cloud problems, after the pattern of `cloud-no-sender`;
  no new component.
<!-- STAGE 3: size -->
**Size:** ~25k tokens (`vault/cloud.rs` problems part, `vault/cloud/pending.rs`, `vault/cloud/pending/tests.rs`,
  `attention/cloud.rs`, `attention.rs`, `attention/telegram.rs`, `attention/dismissals.rs`, `wb-attention-kinds.ts`,
  `ui-tests/wb-attention-cloud.test.mjs`)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1409
<!-- STAGE 3: scope -->
**Scope:** A vault with no cloud copy (space off, vault excluded, or no successful send) raises the attention
  request `vault-only-here:<vault_id>`, ended by a successful send or the operator's dismissal; the ADE shows one
  line with the project and a link to the vault modal.
**Commit subject:** `feat(attention): a vault that is only on this computer raises a request`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/cloud.rs` - `Problem::OnlyHere`
- `crates/ralphy-daemon/src/vault/cloud/pending.rs` - the vaults with no cloud copy, beside `not_sent`
- `crates/ralphy-daemon/src/vault/cloud/pending/only_here_tests.rs` - new: C3.1–C3.5 and the golden fixture
- `crates/ralphy-daemon/src/attention/cloud.rs` - the kind and id `vault-only-here:<vault_id>`
- `crates/ralphy-daemon/src/attention.rs` - `Kind::VaultOnlyHere`
- `crates/ralphy-daemon/src/attention/telegram.rs` - the new kind sends no message (C3.6)
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - the kind in the union and each switch: `This vault is
  only on this computer.`, the project name, a link that opens the vault modal
- `crates/ralphy-daemon/ui-tests/fixtures/api-attention--vault-only-here.json` - new golden fixture
- `crates/ralphy-daemon/ui-tests/wb-attention-cloud.test.mjs` - C3.7
- `changelog.d/1409.md` - new, `kind: internal`

<!-- STAGE 3: order -->
**Order of operations:**
1. Read how `cloud-no-sender` goes from `pending.rs` to `attention/cloud.rs` and the page; follow it.
2. Write C3.1–C3.6 with the existing test ports (no outside host); see them fail.
3. The problem, the kind, the Telegram arm, the fixture with `UPDATE_GOLDEN=1`.
4. The ADE kind and C3.7.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_with_the_cloud_space_off_raises_the_only_here_request)'`
  Claim: with the cloud space off, the attention list holds `vault-only-here:<vault_id>` for the vault
- C3.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_excluded_from_the_cloud_space_raises_the_only_here_request)'`
  Claim: a vault excluded from the cloud space raises the request
- C3.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_successful_send_ends_the_only_here_request)'`
  Claim: after a send succeeds the request is gone
- C3.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_dismissed_only_here_request_stays_dismissed_after_a_restart)'`
  Claim: a dismissal ends it, and a new attention state read from the same store still has it dismissed
- C3.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_vault_with_a_cloud_copy_raises_no_only_here_request)'`
  Claim: a vault whose last send succeeded raises nothing
- C3.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_only_here_request_sends_no_telegram_message)'`
  Claim: the Telegram text of the kind is none
- C3.7 · Proof: `node --test --test-name-pattern="^the only-here request names the project" crates/ralphy-daemon/ui-tests`
  Claim: the fixture's request shows `This vault is only on this computer.` with the project name, and its link
    opens the vault modal (test `the only-here request names the project and opens the vault modal`)
Verify script: `docs/plans/vault-1405-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - Vault profiles, run with no --secret, --dry-run and --in
<!-- STAGE 4: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** A persisted body field, a public CLI contract (`--profile`, `--dry-run`, `--in`, `--secret`
  made optional) and a new access rule; a mistake gives a command the wrong secrets.
<!-- STAGE 4: size -->
**Size:** ~45k tokens (`vault/body.rs`, `vault/verbs/cli.rs`, `vault/secrets.rs`, `vault/verbs/secrets.rs`,
  `vault/uses.rs`, `vault/locate.rs`, `vault/verbs.rs` `cli_reply`, `vault/tests/cli.rs`, `ralphy-cli/src/vault.rs`,
  `vault/run.rs`, `vault/client.rs`, `ralphy-cli/tests/verbs/vault_cli.rs`, `docs/vault.md`)
**Depends on:** Stage 2
<!-- STAGE 4: items -->
**Items:** #1410 (daemon, CLI), #1411 (`--dry-run`), #1413
<!-- STAGE 4: scope -->
**Scope:** A secret carries its profiles; the operator saves them; `vault run` with no flag gets `dev`, with
  `--profile` that profile, with `--secret` the named ones, with both the union; `--dry-run` prints names and
  sources and records nothing; `--in <folder>` reaches another registered repo's vault and is refused from an agent
  worktree.
**Commit subject:** `feat(vault): vault profiles, run with no --secret, --dry-run and --in`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/tests/cli.rs` - split first (448 lines): the `env` tests move to `cli_env.rs`
- `crates/ralphy-daemon/src/vault/tests/cli_env.rs` - new, from the split
- `crates/ralphy-cli/tests/verbs/vault_cli.rs` - split first (449 lines): the `run` tests move to `vault_cli_run.rs`
- `crates/ralphy-cli/tests/verbs/vault_cli_run.rs` - new, from the split; then C4.13–C4.15
- `crates/ralphy-cli/tests/verbs/main.rs` - the new modules
- `crates/ralphy-daemon/src/vault/body.rs` - `Secret.profiles` (one-way door)
- `crates/ralphy-daemon/src/vault/secrets.rs` - `new_secret` and the profile rules (name, `dev`)
- `crates/ralphy-daemon/src/vault/verbs/secrets.rs` - `vault.secret.save` takes `profiles`; `vault.secrets` replies
  them
- `crates/ralphy-daemon/src/vault/verbs/cli.rs` - `env`: `profile`, optional `secrets`, the union, `dry_run`
- `crates/ralphy-daemon/src/vault/uses.rs` - `Use.profile`, `Use.in` (one-way door)
- `crates/ralphy-daemon/src/vault/verbs.rs` - `cli_reply` resolves `in`; the refusal from an agent worktree
- `crates/ralphy-daemon/src/vault/locate.rs` - whether a folder is in an agent worktree
- `crates/ralphy-daemon/src/wording.rs` - `DaemonFailure::VaultBadProfile`, `DaemonFailure::VaultInFromWorktree`
- `assets/wording/daemon.json` - their texts
- `crates/ralphy-daemon/src/vault/tests.rs` - `mod cli_env; mod cli_profiles;`
- `crates/ralphy-daemon/src/vault/tests/cli_profiles.rs` - new: C4.1, C4.3–C4.12
- `crates/ralphy-daemon/src/vault/tests/conflict.rs` - the `Secret` literal gets `profiles`
- `crates/ralphy-daemon/src/vault/tests/password.rs` - the `Secret` literal gets `profiles`
- `crates/ralphy-daemon/src/tests/vault_profiles_access.rs` - new: C4.2
- `crates/ralphy-daemon/src/tests.rs` - `mod vault_profiles_access;`
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secrets.json` - regenerated with `profiles`
- `crates/ralphy-cli/src/vault.rs` - `--in` on `run`, `show`, `set`, `add`, `list`
- `crates/ralphy-cli/src/vault/run.rs` - `--profile`, optional `--secret`, `--dry-run`
- `crates/ralphy-cli/src/vault/client.rs` - `in` in the payload
- `docs/vault.md` - profiles, the new `run` forms, `--dry-run`, `--in`; hotspot accepted: one doc per feature would
  split the one user doc of the vault / a closing docs-only stage leaves each earlier stage undocumented
- `changelog.d/1410.md` - new, `kind: internal`
- `changelog.d/1413.md` - new, `kind: internal`

<!-- STAGE 4: order -->
**Order of operations:**
1. The two splits, each in its own commit that changes no behavior; run the crate suites.
2. Write C4.1–C4.12 (daemon) and C4.13–C4.15 (CLI, with the helper child of D11 the existing `run` tests use); see
   them fail. Remove or change `run_with_no_secret_is_refused`: D11 drops that rule.
3. `body.rs`, `secrets.rs`, `verbs/secrets.rs`: the field, the name rule `^[a-z0-9][a-z0-9_-]{0,31}$`, `dev` always
   accepted. Only the operator saves (the bearer reach of `vault.secret.save` is already false: C4.2 pins it).
4. `verbs/cli.rs`: the chosen set (no flag → `dev`; `profile`; `secrets`; both → union, each secret once); the
   collision check before any record; `dry_run` → names, secret, `replaces` per variable, no value, no record.
5. `locate.rs` and `cli_reply`: `in` resolves as `cwd` does; a `cwd` in an agent worktree with `in` → refused.
   The record of use carries the profile and both folders.
6. The CLI flags; `--dry-run` prints `NAME  from <secret>  (replaces the environment)` per line, never a value.
7. Fixtures, docs, fragments.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_body_with_profiles_reads_back_and_one_without_reads_as_empty)'`
  Claim: a body with `profiles` round-trips; a version-1 body without the key reads every secret with no profile,
    and a secret with no profile serializes no `profiles` key
- C4.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_bearer_cannot_change_the_profiles_of_a_secret)'`
  Claim: `vault.secret.save` with `profiles` from a bearer is refused and the body is unchanged
- C4.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_operator_saves_the_profiles_of_a_secret)'`
  Claim: the operator's save stores `["dev","prod"]` and `vault.secrets` replies them
- C4.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_profile_name_outside_the_rule_is_refused)'`
  Claim: `Prod`, `a b` and a 33-character name fail with `vault-bad-profile`
- C4.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(env_with_no_flag_gives_the_dev_secrets_only)'`
  Claim: with secrets in `dev`, in `prod` and in no profile, `vault.env` with no `profile` and no `secrets` gives
    only the `dev` variables
- C4.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(env_with_a_profile_and_a_secret_gives_the_union)'`
  Claim: `profile: "prod"` plus a named secret with no profile gives both, each once
- C4.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_collision_in_a_profile_fails_before_any_record)'`
  Claim: two secrets of `dev` with one variable name fail with `vault-same-variable`, and the record of use has no
    new line
- C4.8 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_dry_run_gives_names_and_sources_and_records_no_use)'`
  Claim: `dry_run` replies each variable with its secret and no value key, and the record of use has no new line
- C4.9 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_record_of_use_carries_the_profile_and_both_folders)'`
  Claim: a `run` with `profile: "prod"` and `in` records `profile` `prod`, the `cwd` and the `in` folder
- C4.10 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(in_from_a_registered_folder_reaches_the_other_vault)'`
  Claim: `vault.list` with `cwd` in repo A and `in` in repo B lists B's vault
- C4.11 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(in_from_an_agent_worktree_is_refused)'`
  Claim: `cwd` in an agent worktree plus `in` fails with `vault-in-from-worktree`
- C4.12 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(in_outside_every_registered_project_fails_as_the_current_directory_does)'`
  Claim: `in` outside every registered project gives the failure a `cwd` outside them gives
- C4.13 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(run_with_no_flag_gives_the_child_the_dev_secrets_only)'`
  Claim: the helper child sees the `dev` variable and not the `prod` one
- C4.14 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(run_with_a_collision_fails_before_the_child_starts)'`
  Claim: the command exits non-zero and the child's marker file does not exist
- C4.15 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(dry_run_prints_names_and_sources_and_no_value)'`
  Claim: stdout holds the variable name and its secret, and no byte of either value
Verify script: `docs/plans/vault-1405-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none (the live check of #1410 runs after Stage 7, in the End-to-end summary)
<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - The ADE picks a side in two boxes, restores a deleted vault, and removes the vault from git
<!-- STAGE 5: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 5: tier-rationale -->
**Tier rationale:** One card for three cases (merge conflict, changed, gone) replaces the D16 card, and the
  `.gitattributes` verb leaves the dispatch registry; the registry pins must move together.
<!-- STAGE 5: size -->
**Size:** ~45k tokens (`wb-vault-conflict.ts`, `wb-vault-dialog.ts`, `wb-vault-store.ts`, `wb-vault-dialog.part.html`,
  `ui-tests/wb-vault-conflict.test.mjs`, `wb-vault-dialog.test.mjs`, `vault-page.mjs`, `wb-vault-replies.test.mjs`,
  the registry grep sites of `VaultAttributes`, DESIGN-SYSTEM vault section)
**Depends on:** Stage 1, Stage 2, Stage 4
<!-- STAGE 5: items -->
**Items:** #1406 (ADE), #1407 (ADE: no `.gitattributes`), #1408 (ADE)
<!-- STAGE 5: scope -->
**Scope:** The vault modal shows any side pick as two boxes side by side with `Keep this`, offers `Restore` for a
  deleted vault, shows `Remove from git` for a tracked vault, and the `.gitattributes` offer, its warning and the
  `vault.attributes` verb are gone.
**Commit subject:** `feat(ade): pick a vault side in two boxes, restore it, and remove it from git`

<!-- STAGE 5: files -->
**Files:**
- `docs/DESIGN-SYSTEM.md` - first: the side choice (`.vault-choice`: two boxes, title, time, counts, `Keep this`)
  and the one-line notice with a button (`.vault-notice`)
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` - `.vault-choice`, `.vault-notice`
- `crates/ralphy-daemon/assets/ui/wb-vault-conflict.ts` - the sides of `vault.sides` for `ours`/`theirs` and
  `disk`/`saved`; `Keep this` sends `vault.pick` with the side; `Restore` sends `saved`
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts` - `changed`, `gone` and `tracked` from `vault.state`;
  `vault.attributes` and `gitattributes` removed; `Remove from git` sends `changes.untrack` for `.ralphy.vault`
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts` - `attributesMissing` removed; the notices of the new states
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - the two-box card, the deleted notice, the git notice,
  the `.gitattributes` warning removed; hotspot accepted: one markup part per tab would split the one modal the
  DESIGN-SYSTEM entry describes / a closing markup-only stage cannot be tested apart from the code it binds
- `crates/ralphy-daemon/ui-tests/wb-vault-conflict.test.mjs` - C5.1–C5.3
- `crates/ralphy-daemon/ui-tests/wb-vault-dialog.test.mjs` - C5.4, C5.5; the `.gitattributes` tests removed
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` - the `vault.attributes` reply test removed
- `crates/ralphy-daemon/ui-tests/vault-page.mjs` - the replies of the new fixtures
- `crates/ralphy-daemon/ui-tests/fixtures/vault.attributes.json` - deleted
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state.json` - regenerated without `gitattributes`
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state--none.json` - regenerated without `gitattributes`
- `crates/ralphy-daemon/src/vault/verbs/open.rs` - `attributes` and the `gitattributes` field removed
- `crates/ralphy-daemon/src/vault/verbs.rs` - `VaultVerb::Attributes` removed
- `crates/ralphy-daemon/src/vault/access.rs` - its arms removed
- `crates/ralphy-daemon/src/dispatch/verb.rs` - `Verb::VaultAttributes` removed
- `crates/ralphy-daemon/src/dispatch/verb/all.rs` - removed from the list
- `crates/ralphy-daemon/src/dispatch/verb/class.rs` - removed
- `crates/ralphy-daemon/src/dispatch/argv.rs` - removed
- `crates/ralphy-daemon/src/dispatch/tests.rs` - the verb count and pins
- `crates/ralphy-daemon/src/tests/vault_access.rs` - removed from the access table
- `crates/ralphy-daemon/src/vault/tests/keystore.rs` - its `vault.attributes` test removed
- `crates/xtask/tests/ui_contract/reply_fields.rs` - the `vault.attributes` row removed
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the `VaultState` hash and one comment line
- `changelog.d/1408.md` - new, `kind: internal`

<!-- STAGE 5: order -->
**Order of operations:**
1. The DESIGN-SYSTEM entries, from the approved mock `.ralphy/mocks/vault-v4.html` (state 3 and 4; read it, do not
   commit it).
2. Write C5.1–C5.5; see them fail.
3. One card for the three cases; the notices; the store fields. UI text, exactly: `⚠ The vault file changed. Which
   one do you keep?`, boxes `File on disk` and `Last saved by Ralphy`, counts `2 files · 3 secrets`, button
   `Keep this`; `⚠ The vault file was deleted.` and `Restore`; `⚠ This vault is saved in git.` and `Remove from
   git`, then `✓ Removed from git. Commit to finish.` A merge conflict titles its boxes `This branch` and `Merged
   branch`.
4. Remove `vault.attributes` from the registry and the UI (grep `VaultAttributes`, `vault.attributes`,
   `gitattributes`, `attributesMissing`); regenerate the fixtures; move the pins.

<!-- STAGE 5: checks -->
**Checks:**
- C5.1 · Proof: `node --test --test-name-pattern="^a changed vault shows two boxes," crates/ralphy-daemon/ui-tests`
  Claim: with `vault.state--changed` and `vault.sides--changed`, the modal shows two boxes titled `File on disk` and
    `Last saved by Ralphy`, and `Keep this` of the second sends `vault.pick` with `side: "saved"` (test `a changed
    vault shows two boxes, and Keep this sends the side`)
- C5.2 · Proof: `node --test --test-name-pattern="^a deleted vault shows Restore, which" crates/ralphy-daemon/ui-tests`
  Claim: with `vault.state--gone`, the modal shows `⚠ The vault file was deleted.`, and `Restore` sends
    `vault.pick` with `side: "saved"` (test `a deleted vault shows Restore, which sends the saved side`)
- C5.3 · Proof: `node --test --test-name-pattern="^a merge conflict shows the same" crates/ralphy-daemon/ui-tests`
  Claim: a merge conflict shows the same `.vault-choice` card with two `Keep this` buttons (test `a merge conflict
    shows the same two boxes`)
- C5.4 · Proof: `node --test --test-name-pattern="^a vault git tracks shows Remove" crates/ralphy-daemon/ui-tests`
  Claim: `tracked: true` shows `⚠ This vault is saved in git.`; `Remove from git` sends `changes.untrack` with
    `.ralphy.vault`, then the line reads `✓ Removed from git. Commit to finish.` (test `a vault git tracks shows
    Remove from git, and after it Commit to finish`)
- C5.5 · Proof: `node --test --test-name-pattern="^a vault git does not track" crates/ralphy-daemon/ui-tests`
  Claim: `tracked: false` shows no git line (test `a vault git does not track shows no git line`)
- C5.6 · Proof: `grep -nE 'VaultAttributes|vault\.attributes|attributesMissing' crates/ralphy-daemon crates/xtask/tests (absent)`
  Claim: the `.gitattributes` verb and warning are gone
- C5.7 · Proof: `grep -nE 'vault-choice' docs/DESIGN-SYSTEM.md (present)`
  Claim: the side choice has its DESIGN-SYSTEM entry
Verify script: `docs/plans/vault-1405-verify-stage-5.py`

<!-- STAGE 5: manual -->
**Manual verification (if any):** a browser check of the vault modal on a scratch store (`RALPHY_DAEMON_DIR` in a
  temp folder, per docs/TESTING.md): the two boxes, Restore and the git line; screenshots to `.ralphy/screenshots/`.
<!-- END STAGE 5 -->
---

<!-- BEGIN STAGE 6 -->
## Stage 6 - ralphy vault shell
<!-- STAGE 6: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 6: tier-rationale -->
**Tier rationale:** The one command that hands clear values to an unmasked shell; a spawn and a PTY on Windows; a
  function moves between crates.
<!-- STAGE 6: size -->
**Size:** ~25k tokens (`ralphy-cli/src/vault.rs`, `vault/run.rs`, `session/spec/console.rs`, `vault/uses.rs`,
  `vault/verbs/cli.rs`, `wb-vault-uses.ts`, `docs/vault.md`, `ralphy-proc-util/src/lib.rs` head)
**Depends on:** Stage 4
<!-- STAGE 6: items -->
**Items:** #1412 (CLI, daemon)
<!-- STAGE 6: scope -->
**Scope:** `ralphy vault shell [--profile] [--secret] [--in]` refuses a standard input that is not a terminal,
  else starts the shell the free ADE console starts, with the variables `run` would give and
  `RALPHY_VAULT=REPO/PROFILE`, after one line that names them; each start is a use with its profile.
**Commit subject:** `feat(vault): ralphy vault shell opens the operator's shell with a profile`

<!-- STAGE 6: files -->
**Files:**
- `crates/ralphy-proc-util/src/shell.rs` - new: `default_shell`, moved from the console spec
- `crates/ralphy-proc-util/src/lib.rs` - `mod shell; pub use shell::default_shell;` (490 lines, grows by two)
- `crates/ralphy-daemon/src/session/spec/console.rs` - uses `ralphy_proc_util::default_shell`
- `crates/ralphy-cli/Cargo.toml` - `ralphy-pty` under `[dev-dependencies]` (one-way door)
- `Cargo.lock` - the new edge
- `crates/ralphy-cli/src/vault.rs` - `VaultCommand::Shell`
- `crates/ralphy-cli/src/vault/shell.rs` - new: the terminal guard, the `vault.env` request with `shell: true`, the
  opening line, the spawn, the exit code
- `crates/ralphy-cli/src/vault/run.rs` - the shared choice flags (`--profile`, `--secret`, `--in`) as one struct
- `crates/ralphy-cli/tests/verbs/vault_cli_shell.rs` - new: C6.1–C6.3
- `crates/ralphy-cli/tests/verbs/main.rs` - `mod vault_cli_shell;`
- `crates/ralphy-daemon/src/vault/uses.rs` - `UseVerb::Shell`
- `crates/ralphy-daemon/src/vault/verbs/cli.rs` - `shell: true` records `Shell`
- `crates/ralphy-daemon/src/vault/tests/cli_profiles.rs` - C6.4
- `crates/ralphy-daemon/assets/ui/wb-vault-uses.ts` - the `shell` use in the record of uses
- `crates/ralphy-daemon/ui-tests/wb-vault-uses.test.mjs` - C6.5
- `docs/vault.md` - `vault shell`; an agent started inside it gets every variable; hotspot accepted: one doc per
  feature would split the one user doc of the vault / a closing docs-only stage leaves each earlier stage undocumented
- `changelog.d/1412.md` - new, `kind: internal`

<!-- STAGE 6: order -->
**Order of operations:**
1. Move `default_shell` to `ralphy-proc-util` with a re-export; the console spec calls it; run the daemon suite.
2. Write C6.1–C6.5; see them fail. The terminal test runs `ralphy vault shell` under `ralphy-pty` with a helper
   child as the shell: on Windows a copy of the helper named `pwsh.exe` first on `PATH`; elsewhere `SHELL`. No new
   setting names the shell.
3. `shell.rs`: `std::io::stdin().is_terminal()` false → fail with `Standard input is not a terminal. Use
   \`ralphy vault run -- COMMAND\`.`; else `vault.env` with `shell: true`, print `Vault REPO · profile NAME ·
   <NAME>, <NAME>`, spawn the shell with the variables and `RALPHY_VAULT`, return its exit code.
4. The use record and the ADE record of uses; docs; fragment.

<!-- STAGE 6: checks -->
**Checks:**
- C6.1 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(shell_with_stdin_that_is_not_a_terminal_fails_with_the_advice)'`
  Claim: with piped stdin the command exits non-zero, stderr names `ralphy vault run`, and no use is recorded
- C6.2 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(shell_on_a_terminal_starts_the_shell_with_the_variables)'`
  Claim: under a PTY the helper shell starts, sees the `dev` variable's value and `RALPHY_VAULT=REPO/dev`
- C6.3 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(the_first_line_of_shell_names_the_variables_and_no_value)'`
  Claim: the PTY output before the helper's own output holds the variable name and not its value
- C6.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(each_shell_is_recorded_as_a_use_with_its_profile)'`
  Claim: `vault.env` with `shell: true` and `profile: "prod"` records verb `shell` and profile `prod`
- C6.5 · Proof: `node --test --test-name-pattern="^a shell use shows in the" crates/ralphy-daemon/ui-tests`
  Claim: a `shell` use shows in the record of uses with its profile (test `a shell use shows in the record of uses
    with its profile`)
- C6.6 · Proof: `grep -nE 'fn default_shell' crates/ralphy-daemon/src/session/spec/console.rs (absent)`
  Claim: one shell rule serves the console and `vault shell`
Verify script: `docs/plans/vault-1405-verify-stage-6.py`

<!-- STAGE 6: manual -->
**Manual verification (if any):** human-required: run `ralphy vault shell` from the shell tool of each agent
  adapter (Claude, Codex, Cursor, Copilot, OpenCode, Gemini, Kimi, agy) and record whether its standard input is a
  terminal; the table goes in the report and the PR. An adapter that gives a terminal is named in `docs/vault.md`.
  Then, in a Windows console, `ralphy vault shell` and `echo $env:<NAME>` show the value.
<!-- END STAGE 6 -->
---

<!-- BEGIN STAGE 7 -->
## Stage 7 - The ADE shows profile chips, the collision line and the Command panel
<!-- STAGE 7: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 7: tier-rationale -->
**Tier rationale:** Three new ADE parts on approved mocks, in two new modules; the risk is the collision rule
  written a second time in TypeScript, which must stay a read of the daemon's reply where it can.
<!-- STAGE 7: size -->
**Size:** ~35k tokens (`wb-vault-secrets.ts`, `wb-vault-dialog.part.html`, `ui-tests/wb-vault-secrets.test.mjs`,
  `wb-console-spawn.ts` `open`, `main.ts` vault part, `src/tests/shell_modules.rs`, DESIGN-SYSTEM vault section, the
  mocks `vault-profiles-v2.html` state A and `vault-v3.html` state 2)
**Depends on:** Stage 5, Stage 6
<!-- STAGE 7: items -->
**Items:** #1410 (ADE), #1411 (ADE), #1412 (ADE)
<!-- STAGE 7: scope -->
**Scope:** Each secret shows its profiles as chips (or a dashed `No profile`), a click opens a checkbox menu with
  `+ New profile…`, the second secret of a collision shows one warning line, and `>_ Command` opens a panel with a
  profile selector, the command to copy, the variable names and a row that opens a console in `vault shell`.
**Commit subject:** `feat(ade): vault profile chips, the collision line and the Command panel`

<!-- STAGE 7: files -->
**Files:**
- `docs/DESIGN-SYSTEM.md` - first: the profile chip and menu (`.vault-profile-chip`), the `>_ Command` button and
  panel (`.vault-command`)
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` - their styles
- `crates/ralphy-daemon/assets/ui/wb-vault-profiles.ts` - new: chips, menu, the collision line
- `crates/ralphy-daemon/assets/ui/wb-vault-command.ts` - new: the panel, the command text, copy, the console row
- `crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts` - `profiles` read from `vault.secrets`; the save sends them
- `crates/ralphy-daemon/assets/ui/main.ts` - registers the two components
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - the source pins of the two modules
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - the chips, the menu, the line, the panel; hotspot
  accepted: one markup part per tab would split the one modal the DESIGN-SYSTEM entry describes / a closing
  markup-only stage cannot be tested apart from the code it binds
- `crates/ralphy-daemon/ui-tests/wb-vault-profiles.test.mjs` - new: C7.1–C7.4
- `crates/ralphy-daemon/ui-tests/wb-vault-command.test.mjs` - new: C7.5–C7.7
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the two tests
- `changelog.d/1411.md` - new, `kind: internal`

<!-- STAGE 7: order -->
**Order of operations:**
1. The DESIGN-SYSTEM entries from the approved mocks (`.ralphy/mocks/vault-profiles-v2.html` state A,
   `.ralphy/mocks/vault-v3.html` state 2; read them, do not commit them).
2. Write C7.1–C7.7; see them fail.
3. The chips and menu (`dev` always listed; a profile no secret uses disappears; no rename); each change saves the
   secret with its `profiles`. The collision line: `⚠ <NAME> is also in "<secret>" for PROFILE.` on the second
   secret only.
4. The panel: selector (`dev` first), `ralphy vault run -- ` for `dev`, `ralphy vault run --profile <name> -- `
   otherwise, the variable names on one line, copy, and `>_ Open a console with PROFILE`, which opens a plain
   console through `open({ repo, plain: true, command })` of `wb-console-spawn.ts` with `ralphy vault shell` (plus
   `--profile <name>` when not `dev`).

<!-- STAGE 7: checks -->
**Checks:**
- C7.1 · Proof: `node --test --test-name-pattern="^each secret shows its profiles as" crates/ralphy-daemon/ui-tests`
  Claim: a secret in `dev` and `prod` shows two chips; a secret with none shows one dashed `No profile` chip (test
    `each secret shows its profiles as chips, or a dashed No profile chip`)
- C7.2 · Proof: `node --test --test-name-pattern="^the profile menu saves a profile," crates/ralphy-daemon/ui-tests`
  Claim: checking `prod` in the menu sends `vault.secret.save` with `profiles` holding `prod`; `+ New profile…` with
    `qa` adds it (test `the profile menu saves a profile, and New profile adds one`)
- C7.3 · Proof: `node --test --test-name-pattern="^dev is always in the profile" crates/ralphy-daemon/ui-tests`
  Claim: with no secret in any profile, the menu still lists `dev` (test `dev is always in the profile menu`)
- C7.4 · Proof: `node --test --test-name-pattern="^the collision line shows on the" crates/ralphy-daemon/ui-tests`
  Claim: two `dev` secrets with one variable name show the warning line on the second only (test `the collision line
    shows on the second secret only`)
- C7.5 · Proof: `node --test --test-name-pattern="^the command panel follows the selected" crates/ralphy-daemon/ui-tests`
  Claim: the panel shows `ralphy vault run -- ` for `dev` and `ralphy vault run --profile prod -- ` for `prod`, and
    copy writes it to the clipboard (test `the command panel follows the selected profile and copy writes the
    command`)
- C7.6 · Proof: `node --test --test-name-pattern="^the command panel lists the variables" crates/ralphy-daemon/ui-tests`
  Claim: the variable line lists the names of the selected profile only (test `the command panel lists the
    variables of the selected profile`)
- C7.7 · Proof: `node --test --test-name-pattern="^the console row opens a console" crates/ralphy-daemon/ui-tests`
  Claim: the console row calls the console door with `plain: true` and `command` `ralphy vault shell --profile
    prod` (test `the console row opens a console that starts in vault shell with the profile`)
- C7.8 · Proof: `grep -nE 'vault-profile-chip|vault-command' docs/DESIGN-SYSTEM.md (present)`
  Claim: the chip and the panel have their DESIGN-SYSTEM entries
Verify script: `docs/plans/vault-1405-verify-stage-7.py`

<!-- STAGE 7: manual -->
**Manual verification (if any):** after the stage, the live check of #1410: mark a secret `dev` in the ADE of a
  scratch store; `ralphy vault run -- <command that prints the variable>` shows it masked. Browser check of the
  chips, menu and panel; screenshots to `.ralphy/screenshots/`.
<!-- END STAGE 7 -->
