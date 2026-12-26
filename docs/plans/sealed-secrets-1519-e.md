# Sealed secrets E (#1524): seal a WSL daemon with the Windows account - Staged Execution Plan

<!-- scaffolded 2026-12-24 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/sealed-secrets-1519-e.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/sealed-secrets-1519-e-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/sealed-secrets-1519-e.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/sealed-secrets-1519-e.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/sealed-secrets-1519-e-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/sealed-secrets-1519-e/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/sealed-secrets-1519-e.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/sealed-secrets-1519-e.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close sealed-secrets-1519-e with end-to-end summary`, so the tree ends clean.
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
- Concurrency: 1 — one stage at a time, in place.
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
- Reviewer: light  # a versioned contract between two binaries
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
`chore(plans): land sealed-secrets-1519-e staged plan + verify scripts`: the plan, `_verify.py`,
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
On WSL a copy of the virtual disk holds everything that the machine binding uses. The Windows account protects the
store key instead, through the Ralphy binary for Windows.

Read first: ADR-0109 D4 item 3 and D4a, ADR-0052 §1 and §3, and `docs/research/sealed-secrets-spike-0109.md` (*Windows
DPAPI*, rows 9 and 10).

Never restart or test against the operator's WSL peer daemon. The check by hand uses a scratch daemon with its own
store and port 0.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: both sides check the version, the length and the kind of each message: C1.1
- failure modes: a missing or an old binary after the choice is the named error: C1.3
- idempotency / retry: existing: phase D resumes a stopped move up (its C1.4)
- authorization: the path comes only from the owner-only file of the Windows store: C1.2
- concurrency / ordering: existing: the store key is opened once and kept in memory
- data lifecycle: the Windows binary keeps nothing: it reads stdin, writes stdout and ends: C1.1
- external-dependency failure: time limit and output cap on the binary: C1.5
- state transitions: machine binding to Windows account when the path file appears: C1.4
- observability: existing: the level and the named error of phase B

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Protocol 1 between the two binaries.** `ralphy seal-bytes`, a command that `--help` does not list. Standard input:
  `RALPHY-SEAL 1 protect|open\n`, then the bytes. Standard output: `RALPHY-SEAL 1 ok\n` and the bytes, or `RALPHY-SEAL
  1 refused <reason word>\n`. The binary answers its own version and the one before. Rejected: the daemon over HTTP;
  it would seal bytes for any local program that reaches its port.
- **Path file `windows-binary` in the peer store folder** of the Windows daemon: one line, the absolute path,
  owner-only, written at each start. Rejected: a search on `PATH`, which ADR-0109 D4 forbids.

## Global conventions
- Stage gates: the verify script runs them once, after the commit (about 3 to 4 minutes on a warm tree, an estimate
  from the logs of the last program): format, clippy of the changed crates, `oversized`, `complexity`, `lint-added`,
  the xtask ratchets, `typos`, then the whole suite of each changed crate. A stage that changes the ADE adds the UI
  tests, `tsc`, `oxlint` and `oxfmt`; a stage that changes Linux or macOS code adds clippy for that target. While
  working, run only the named tests (`cargo nextest run -p <crate> --locked <test>`) and `cargo check`. Do NOT run
  `gate --fast`, `cargo doc` or the workspace suite in a stage: the phase end runs them once. In a check, `nextest -p
  <crate> <test>` is short for that first command, and `node --test ui-tests: <name>` for a named test of
  `crates/ralphy-daemon/ui-tests`; the verify script holds the real commands.
- Final gates, once per phase: `cargo run -q -p xtask -- gate --fast`, then the Windows suite `cargo nextest run
  --workspace --locked --retries 2`, then `cargo test --doc --workspace --locked`. The local run is the only Windows
  test before a merge (AGENTS.md).
- Known traps:
  - Size: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines, and a `.rs` or `.ts` line at most 100
    characters. A file marked `split first` is split along a responsibility it has, in its own commit that changes no
    behavior (`refactor(<crate>): split <file> by <responsibility>`, ADR-0022), before the stage commit.
    `owner_only.rs`, `uninstall.rs` and `routes.rs` are at the limit: do not grow them.
  - Complexity: a production function scores at most 10, and every `#[cfg]` branch counts. Give each platform its own
    function in its own file. No new exception line.
  - Rust baseline: no `unwrap` or `expect` on a recoverable path, no ignored `Result`, lowercase errors with
    `.context()`, a closed set is an `enum` matched exhaustively. `unsafe_code` is denied: a native call carries
    `#[expect(unsafe_code, reason = "...")]` and a `// SAFETY:` line.
  - Every new test is seen red alone: one mutation of the production code fails only that test; revert it; write `red:
    <file> <mutation> fails <test>` in the commit body.
  - Platform code: a parser of system text and a key derivation are pure functions compiled on every platform, so the
    Windows suite runs them. Only the native call or the child process is behind `#[cfg(...)]`. A child process in a
    test is a Rust helper in `src/bin/<name>_test_child.rs`, never a shell script.
  - Many tests write these files in plain text. They stay valid: a store with no record of the first sealing accepts a
    plain file (program Context, decision 2). Do not rewrite them.
  - Load-flaky tests pass alone and fail under load, on `main` too: `console_usage`, `repo_facts_reads`, the mux flood
    test and two UI timing tests. `--retries 2` covers the Rust ones; name in the report one that passed only on a
    retry.
  - Text a user reads never cites an ADR or an issue. A command change updates its `--help`, its example and
    `llms.txt` in the same commit. The phase adds one `changelog.d/<issue>.md` (one sentence, at most 140 characters).
  - Write files with the editor tool and LF line endings; a Bash heredoc breaks backslashes. Judge a command by its
    exit code, never through `| tail`. In Bash, `unset GH_TOKEN` before `gh`.
  - Never stop a process by its name: the operator's own daemon runs on this machine. Stop only a process you started,
    by its id. Never run `scripts/update-ralphy.ps1` and never restart the WSL peer daemon.
- Never print the environment (`env`, `set`, `Get-ChildItem Env:`): it holds real secrets. Never run `cargo clean`:
  `CARGO_TARGET_DIR` can point at a folder that other sessions use. Never stop a process by its name.
- Invariants: no secret in an argument, an environment variable, a temporary file, a log line or an error text; an
  error names the secret and the reason, never its bytes. A failure to open is never read as an absent file, nothing
  is minted in its place, and no failure makes the daemon accept a login or a bind it refused before. No code outside
  `sealed` reads or writes a file of the list. English only, with the words of CONTEXT.md (**store key**, **sealed
  secret**, **protection level**, **first sealing**, **peer key**). Where code and ADR differ, the ADR wins, unless
  the program's `## Context` (`docs/plans/sealed-secrets-1519.md`) records a decision.
- Worktree setup: one tree for the whole program, `C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519`, so the
  incremental build stays warm. The parent makes the phase branch there (`git switch -c feat/1524-seal-wsl`) from the
  closing commit of the phase before it in the program's table. Every shell runs with `CARGO_TARGET_DIR` unset and
  `CARGO_BUILD_JOBS=2` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is
  stopped through its handle. No proof touches `~/.ralphy`, the operator's keychain item or the operator's hosts.
- Commit style: one commit per stage, holding the code and its report
  `sealed-secrets-1519-e-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Sealed secrets E (#1524): seal a WSL daemon with the Windows account.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519/docs/plans/sealed-secrets-1519-e.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519
Branch: feat/1524-seal-wsl
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/sealed-secrets-1519-e-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/sealed-secrets-1519-e-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/docs/plans/logs/sealed-secrets-1519-e-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-sealed-secrets-1519-e-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/sealed-secrets-1519-e_reviewer_<seq>.md`, `<seq>` from `001` per run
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
No file is in two stages; each stage's `Files:` list is the index.

## End-to-end verification (after final stage)
- In WSL, with a scratch daemon (`RALPHY_DAEMON_DIR` in `/tmp`, port 0, `--peer-store` on a scratch Windows folder):
  check that the header says `windows-binary`, that a second start opens the store, and that a removed path file does
  not change the level. Run it inside the namespaces of a user service, as `wsl-daemon-ns.sh` shows.
- A final manual run of `release.yml` on the tip of the program, before the tag (it needs a push and the operator).

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Seal through the Ralphy binary for Windows | critical | extended | opus | 19/19 | 8310fad74 | integrated | `e-stage-1` |

One review, answered: `docs/plans/reports/sealed-secrets-1519-e_reviewer_001.md`. Final gates green at `4822c1e16`: the
Windows suite ran 5625 tests. In WSL 110 of 111 sealing tests are green; the last one needs the repository beside it.
A real round trip from WSL through the built binary works, and a cut or newer request is refused.
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The WSL daemon seals through the Ralphy binary for Windows
<!-- STAGE 1: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A versioned contract between two binaries that are updated at different times.
<!-- STAGE 1: size -->
**Size:** ~49k tokens over the listed files (large docs: only the rows named) and:
`docs/adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md`,
`crates/ralphy-daemon/src/peer/environment.rs`, `crates/ralphy-daemon/src/peer/join.rs`,
`docs/research/sealed-secrets-spike-0109.md`
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1524
<!-- STAGE 1: scope -->
**Scope:** Seal the store key of a WSL daemon through the Ralphy binary for Windows, and move an existing WSL store up
to it.
**Commit subject:** `feat(daemon): seal a WSL store with the Windows account (#1524)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/sealed/` - new `mechanism/windows_binary.rs` and `protocol.rs`, with tests
- `crates/ralphy-daemon/src/sealed.rs` - the entry point of the command, and the level
- `crates/ralphy-daemon/src/serve/peers.rs` - writes the path file at start (Windows)
- `crates/ralphy-daemon/src/serve.rs` - split first (458 lines), if phase B did not: passes the first `--peer-store`
  to the mechanism choice
- `crates/ralphy-cli/src/main.rs` - dispatches `seal-bytes` before the normal parse, as askpass does
- `crates/ralphy-daemon/src/bin/seal_test_child.rs` - new: the fake Windows binary
- `crates/ralphy-daemon/tests/windows_binary.rs` - new: C1.1 to C1.5 against the fake
- `docs/ARCHITECTURE.md` - §9 row for this boundary, and row 201
- `docs/BUILDING.md` - the check by hand in WSL
- `changelog.d/1524.md` - `kind: security`

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the protocol as pure functions over bytes and test both sides on every platform.
2. The binary writes nothing but the reply to stdout, and no log line that holds bytes. It is a console binary:
   `ralphyw` is not the path that goes into the file.
3. Convert the Windows path to its `/mnt` path with the code that `peer/environment.rs` or `join.rs` already has.
4. This phase adds one mechanism before `systemd-creds` in the order; the move up of phase D does the rest.

5. (Rulings, 2026-12-25, from phase D.) Read `sealed/mechanism.rs` and its folder first: phase D changed their shape.
   - The CLI in WSL opens the store too (`doctor`, `vault run`, `daemon describe --with-token` over ssh), with no
     `--peer-store`. Each process finds the binary by itself: before the key is made, the daemon keeps in its own store,
     owner-only, the folder where the path file is. It is no secret. The path file is read again at each open, so a new
     place of the Windows binary is found. When the folder of the daemon changes, the daemon writes the new one. A test
     opens the store in a new process shape with no `--peer-store`.
   - Order on Linux: the Windows account, then `systemd-creds`, then the machine. The new one is only asked in WSL, with a
     path file. A store that has `systemd-creds` with no TPM or the machine binding moves up to it, if ADR-0109 D4a says so
     for it: follow the ADR, and report a doubt; do not widen D4a. The rule of temporary folders holds here too.
   - The header word is new and never changes. The level is System. The entropy of DPAPI names this use, so it is not the
     one of a Windows store.
   - The child: `mechanism/child.rs` runs it, with its time limit, its cap and its input thread. The working folder is one
     that Windows can use, or cmd-like warnings go to stderr. The limit to open is longer than the one to make, because the
     first start of a Windows program from WSL can be slow (a virus scan). Measure both in WSL with a binary that this tree
     built, never the installed one.
   - The binary answers before it reads settings, writes a log, looks for an update or touches a store. Its input has a
     cap. It exits with a code that is not 0 when it refuses. A binary with no `seal-bytes` gives the named error.
   - A failed open says what to do: start the Windows daemon once, or update Ralphy on Windows. No advice deletes a key.
   - Never use the operator's stores: scratch folders on both sides, and `RALPHY_DAEMON_DIR` for each daemon. A test never
     finds a real path file. The real round trip through interop is measured once by hand, with a scratch peer folder, and
     written in the report with the versions.
   - `llms.txt` is at its limit of size, and this command is hidden: it needs no line there.
   - Text for the person says "Windows account", never the name of the mechanism.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — version 1 and the version before are answered · Proof: `nextest -p ralphy-daemon the_binary_answers_two_versions`
- C1.2 — no path file keeps the machine binding · Proof: `nextest -p ralphy-daemon no_path_file_keeps_the_machine_binding`
- C1.3 — a missing binary after the choice is a named error · Proof: `nextest -p ralphy-daemon a_missing_windows_binary_is_named`
- C1.4 — a path file that appears moves the store up · Proof: `nextest -p ralphy-daemon a_wsl_store_moves_up_to_the_windows_account`
- C1.5 — a binary that hangs is stopped at the limit · Proof: `nextest -p ralphy-daemon a_windows_binary_that_hangs_is_stopped`
Verify script: `docs/plans/sealed-secrets-1519-e-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---
