# Sealed secrets F (#1525): replace the daemon token and the vault identity - Staged Execution Plan

<!-- scaffolded 2026-12-24 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/sealed-secrets-1519-f.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/sealed-secrets-1519-f-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/sealed-secrets-1519-f.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/sealed-secrets-1519-f.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/sealed-secrets-1519-f-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/sealed-secrets-1519-f/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/sealed-secrets-1519-f.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/sealed-secrets-1519-f.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close sealed-secrets-1519-f with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # authentication path and a new vault header version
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
`chore(plans): land sealed-secrets-1519-f staged plan + verify scripts`: the plan, `_verify.py`,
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
A backup made before the first sealing holds the old values in clear. This phase replaces the two values that Ralphy
makes itself, with no question to the operator.

Read first: ADR-0109 D6 (the table) and D8, and ADR-0067 §4.

**Decision: 60 seconds for the old cookie of the same login.** The page sends several requests at once. The first one
replaces the token, and the others still carry the old cookie: they would end at the login screen. For 60 s, in memory
only, the daemon accepts an old cookie of the login that made the replacement, and answers it with the new cookie.
Every other login signs in again, as the ADR says. Stage 1 amends ADR-0109 D6.

**Limit:** a daemon where nobody signs in with a browser (token only) keeps its old token until the operator changes
it. A token from `RALPHY_DAEMON_TOKEN` is the operator's and is never replaced.

**Decision of the operator (2026-12-24):** the vault header becomes version 3. A Ralphy older than this phase does not
open such a vault until it is updated.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: a version 3 header is parsed like version 2; other versions are refused: C3.4
- failure modes: a new token that cannot be saved changes nothing in memory: C1.4
- idempotency / retry: the record drops the pending mark after the save; a second request does nothing: C1.2
- authorization: only a valid session triggers it; the old cookie works 60 s for that login only: C1.3
- concurrency / ordering: parallel first requests make one replacement: C1.2
- data lifecycle: the old token is kept 60 s in memory and never on disk: C1.3
- external-dependency failure: `ssh` that fails keeps the peer unauthorized and is tried with a backoff: C2.3
- state transitions: pending to replaced, once per store and once per vault: C1.2, C3.2
- observability: one log line per replacement, with no value: existing pattern of the security dialog

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Vault header version 3:** `RALPHY-VAULT 3 <vault id>\n`, then the same layout as version 2. The version itself
  says that the identity was replaced. The operator chose it. Rejected: a field in the encrypted body; an older Ralphy
  would drop it when it writes the vault, and the identity would be replaced again.
- **Pending mark** `daemon-token` in `sealing.json`. Phase B wrote no mark; a store with sealed secrets and no entry
  for the token counts as pending.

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
  incremental build stays warm. The parent makes the phase branch there (`git switch -c
  feat/1525-replace-token-identity`) from the closing commit of the phase before it in the program's table. Every
  shell runs with `CARGO_TARGET_DIR` unset and `CARGO_BUILD_JOBS=2` (runs were killed for memory before).
- One build at a time (ruling, 2026-12-25): phases H and F run side by side, each in its own tree, and memory is short.
  Start every `cargo` command and every verify script through the queue, from the root of your tree:
  `python C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519/.ralphy/slot.py cargo nextest run -p <crate> --locked <test>`. It waits for
  its turn, removes `CARGO_TARGET_DIR` and sets the number of jobs. The wait can pass 10 minutes: run it in the
  background and wait for its end. Never run `cargo` in another way.
- Before the stage commit, run the quick checks once, so the verify script passes the first time (ruling): `cargo fmt
  --all`, clippy of the changed crates with `--all-targets -- -D warnings`, `xtask -- oversized --check`, `xtask --
  complexity --check --base main`, `python docs/lint/gate.py added --base main`, `typos`, the xtask tests, `ast-grep
  scan` and, for a copied block, `jscpd` (the commands are the first lines of `target/gate/*.log` or in
  `crates/xtask/src/gate/steps.rs`).
- This phase runs in the tree `C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519/.claude/worktrees/phase-f`
  (ruling, 2026-12-25). Phase H runs at the same time in the tree of the program: do not read or write there, except
  the queue. The order of the stages is 1, 3, 2, because stage 2 shares files with phase H.
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is
  stopped through its handle. No proof touches `~/.ralphy`, the operator's keychain item or the operator's hosts.
- Commit style: one commit per stage, holding the code and its report
  `sealed-secrets-1519-f-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Sealed secrets F (#1525): replace the daemon token and the vault identity.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519/docs/plans/sealed-secrets-1519-f.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519
Branch: feat/1525-replace-token-identity
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/sealed-secrets-1519-f-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/sealed-secrets-1519-f-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/docs/plans/logs/sealed-secrets-1519-f-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-sealed-secrets-1519-f-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/sealed-secrets-1519-f_reviewer_<seq>.md`, `<seq>` from `001` per run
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
- With a scratch store that was plain, sign in with two browser profiles, start the new build, and reload both.
  Expected: the first keeps its session with all its sockets, the second signs in once.
- On two real hosts (the operator): the main daemon connects again after the peer replaced its token.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The daemon token is replaced | critical | extended | opus | 17/17 | b3e0d8ee5 | integrated | `f-stage-1` |
| 2 | The new token of a peer over ssh | judgment | extended | opus | 16/16 | 15dd5fde7 | integrated | `f-stage-2` |
| 3 | The vault identity is replaced | critical | extended | opus | 17/17 | cab01b38c | integrated | `f-stage-3` |

Two reviews, both answered: `docs/plans/reports/sealed-secrets-1519-f_reviewer_001.md` and `_002.md`. The phase ran in its
own tree beside phase H and stands on it now, so the commits have other ids than the run log says. Final gates green at
`cec3f9a4a`; the Windows suite ran 5571 tests.
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The daemon token is replaced on the first signed-in request
<!-- STAGE 1: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** The authentication path. An error locks a remote operator out, or keeps an old credential alive.
<!-- STAGE 1: size -->
**Size:** ~53k tokens over the listed files (large docs: only the rows named) and:
`crates/ralphy-daemon/src/cookie.rs`, `crates/ralphy-daemon/src/routes/api_security/session.rs`,
`crates/ralphy-daemon/src/auth/revoked.rs`
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1525
<!-- STAGE 1: scope -->
**Scope:** Replace the daemon token on the first request of a signed-in browser, and keep that login signed in.
**Commit subject:** `feat(daemon): replace the daemon token after the first sealing (#1525)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/routes/guard.rs` - calls the replacement when a session cookie passed
- `crates/ralphy-daemon/src/routes/guard/` - new `replace_token.rs`, with tests
- `crates/ralphy-daemon/src/auth/session.rs` - accepts the old cookie of one login for 60 s
- `crates/ralphy-daemon/src/auth/boot.rs` - `rebuild` with the previous token
- `crates/ralphy-daemon/src/auth.rs` - the shared state of the grace time
- `crates/ralphy-daemon/src/routes/api_security/store.rs` - one function replaces the token here and in the dialog
- `crates/ralphy-daemon/src/sealed/` - the pending mark
- `crates/ralphy-daemon/src/serve/peers.rs` - announces the token of now, not the one of the start
- `crates/ralphy-daemon/tests/token_replacement.rs` - new: C1.1 to C1.4 over HTTP
- `docs/adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md` - amendment of D6: the 60 s

<!-- STAGE 1: order -->
**Order of operations:**
1. The replacement runs only for a plain HTTP request with a valid session cookie. A socket upgrade never starts it. A
   bearer token never starts it.
2. Order: mint, save sealed, swap the policy in memory, drop the pending mark, answer with the new cookie. The new
   cookie keeps the issue time and the kind of the old one, so the absolute limit holds.
3. A socket that is open stays open: it was allowed when it started.
4. The reannounce task reads the token when it runs, and a replacement wakes it.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — the first signed-in request gets a working new cookie · Proof: `nextest -p ralphy-daemon the_first_request_keeps_its_session`
- C1.2 — parallel first requests replace the token once · Proof: `nextest -p ralphy-daemon parallel_requests_replace_the_token_once`
- C1.3 — another login must sign in again · Proof: `nextest -p ralphy-daemon another_login_signs_in_again`
- C1.4 — a failed save keeps the old token working · Proof: `nextest -p ralphy-daemon a_failed_save_keeps_the_old_token`
- C1.5 — a WSL daemon announces its new token at once · Proof: `nextest -p ralphy-daemon the_new_token_is_announced_at_once`
Verify script: `docs/plans/sealed-secrets-1519-f-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - A main daemon reads the new token of a peer over ssh
<!-- STAGE 2: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** An `ssh` command that starts with no operator, and must not run in a loop against a host that
refuses.
<!-- STAGE 2: size -->
**Size:** ~33k tokens over the listed files (large docs: only the rows named) and:
`crates/ralphy-daemon/src/peer/client.rs`, `crates/ralphy-daemon/src/peer/client/handshake.rs`,
`crates/ralphy-cli/src/host/pair/remove.rs`
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1525
<!-- STAGE 2: scope -->
**Scope:** When a peer with a tunnel refuses its token, read the new one with the describe step and connect again.
**Commit subject:** `feat(peer): read the new token of a peer over ssh (#1525)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/peer/` - new `renew.rs` with tests: when to ask, one at a time, with a backoff
- `crates/ralphy-daemon/src/peer.rs` - `mod renew`
- `crates/ralphy-daemon/src/dispatch/` - a verb for the CLI flow, the way the other host verbs run
- `crates/ralphy-cli/src/host.rs` - split first (461 lines), if no earlier phase did: `host refresh-token <host>`, not
  listed in `--help`
- `crates/ralphy-cli/src/daemon/describe.rs` - `rotate-token` records the replacement
- `crates/ralphy-daemon/tests/` - a proof with a real daemon, when it needs one
- `crates/ralphy-cli/src/host/pair/` - new `refresh.rs` with a fake host test
- `crates/ralphy-cli/src/host/pair.rs` - split first (477 lines): `mod refresh`

<!-- STAGE 2: order -->
**Order of operations:**
1. The flow signs in with the peer key or the operator's key that the descriptor names, runs `describe` with the
   token, checks that the daemon id is the known one, and saves the token sealed.
2. At most one attempt at a time per peer; after a failure wait with the backoff of the tunnel. A new token that is
   refused too stops the attempts until the daemon starts again.
3. The token goes from the child to the store in the child itself; it is never printed to stdout or a log.
4. (Ruling, from the reviews of phase B.) A Windows peer that is signed in with a key may not open DPAPI in its ssh session
   (ADR-0109 D5 names this case). `describe` then fails with the reason: the flow shows it, keeps the old token, and stops
   the attempts. It is measured by hand on a real host before the release.
5. (Ruling, from stage 1.) `ralphy daemon rotate-token` (`crates/ralphy-cli/src/daemon/describe.rs`) records the
   replacement as the security dialog does (`replace_token_at`), so the daemon does not replace that token once more.
6. (Rulings, 2026-12-25.) This branch now stands on phase H at `51b545691`. Phase H has what this stage needs: `on_host`
   in `crates/ralphy-cli/src/host/pair/replace_key.rs` signs in to a known host, and
   `crates/ralphy-daemon/src/peer/key_replacement.rs` runs a `ralphy host` flow that is no `Verb`, one at a time, with a
   limit of time. Use the same shape. Phase H is being corrected in the same files at this moment: put your code in new
   files, and change its files only by the few lines that you must.
   - Only a refusal of the token (401 through the tunnel) asks for the new one; no other failure does.
   - The answer of the host is not trusted more than before: the daemon id must match, and only the token changes in the
     descriptor. A page cannot start the flow.
   - The flow of a host that is removed, or whose descriptor changed while it ran, saves nothing.
   - The daemon dials again with the new token without a restart.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — a refused token is read again and saved · Proof: `nextest -p ralphy-cli a_refused_token_is_read_again_over_ssh`
- C2.2 — a host with another daemon id is refused · Proof: `nextest -p ralphy-cli another_daemon_id_gives_no_token`
- C2.3 — a host that keeps refusing is not asked in a loop · Proof: `nextest -p ralphy-daemon a_refusing_peer_is_asked_with_a_backoff`
Verify script: `docs/plans/sealed-secrets-1519-f-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The vault identity is replaced once per vault
<!-- STAGE 3: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** It rewrites the vault with a new identity and a new header version; every host of the vault must
follow.
<!-- STAGE 3: size -->
**Size:** ~41k tokens over the listed files (large docs: only the rows named) and:
`crates/ralphy-daemon/src/vault/conflict.rs`, `crates/ralphy-daemon/src/vault/password.rs`,
`crates/ralphy-daemon/src/vault/cloud/opened.rs`
**Depends on:** Stage 1
<!-- STAGE 3: items -->
**Items:** #1525
<!-- STAGE 3: scope -->
**Scope:** Replace the identity of a vault when its password is typed for another reason, once per vault.
**Commit subject:** `feat(vault): replace the vault identity once, with the typed password (#1525)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/format.rs` - header version 3; a function that writes a new identity and the body
- `crates/ralphy-daemon/src/vault/verbs/password.rs` - the change of the password replaces the identity too
- `crates/ralphy-daemon/src/vault/verbs/open.rs` - opening with a password replaces it when the header says version 2
  or 1
- `crates/ralphy-daemon/src/vault/keystore.rs` - keeps the new identity after the vault file is written
- `crates/ralphy-daemon/src/vault/tests/` - header, keystore and replacement tests
- `crates/ralphy-daemon/src/vault/tests.rs` - lists them; the pin on the header text
- `docs/adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md` - amendment: header version 3
- `changelog.d/1525.md` - `kind: security`: update Ralphy on every host that opens the vault

<!-- STAGE 3: order -->
**Order of operations:**
1. Order: write the new identity to the store as the current one and the old one as set aside, write the vault file,
   open it again, then forget the old one. A stop leaves a vault that one of the two opens.
2. A vault in conflict, or one that cannot be written, keeps its identity; the next typed password tries again.
3. A second host that opens version 3 with the password takes the identity and replaces nothing.
4. The identity replaces the ended relay grants of the vault too: call `relay::end_checkout`.
5. (Ruling, from stage 1.) The changelog text covers both replacements of this phase in one sentence of at most 140
   characters: after the update, each other browser signs in one time more, and an older Ralphy does not open the vault.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — a typed password gives the vault a new identity · Proof: `nextest -p ralphy-daemon a_typed_password_replaces_the_identity`
- C3.2 — a version 3 vault keeps its identity · Proof: `nextest -p ralphy-daemon a_replaced_identity_is_not_replaced_again`
- C3.3 — a stop at any step leaves a vault that opens · Proof: `nextest -p ralphy-daemon a_stopped_replacement_still_opens`
- C3.4 — version 1 and version 2 still open · Proof: `nextest -p ralphy-daemon every_header_version_opens`
- C3.5 — a second host takes the new identity · Proof: `nextest -p ralphy-daemon a_second_host_takes_the_new_identity`
Verify script: `docs/plans/sealed-secrets-1519-f-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---
