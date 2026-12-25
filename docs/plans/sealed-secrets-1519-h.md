# Sealed secrets H (#1527): replace the peer key host by host - Staged Execution Plan

<!-- scaffolded 2026-12-24 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/sealed-secrets-1519-h.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/sealed-secrets-1519-h-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/sealed-secrets-1519-h.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/sealed-secrets-1519-h.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/sealed-secrets-1519-h-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/sealed-secrets-1519-h/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/sealed-secrets-1519-h.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/sealed-secrets-1519-h.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close sealed-secrets-1519-h with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # it edits the keys file of remote hosts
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
`chore(plans): land sealed-secrets-1519-h staged plan + verify scripts`: the plan, `_verify.py`,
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
A copy of the old key file still signs in to every host. The daemon replaces the key in the background: the new line
on every host, then the pointer, then the old line off every host.

Read first: ADR-0110 D6 and ADR-0067 §9.

The operator's hosts are never used by a test. A fake host on the `HostShell` seam stands for them.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: a sign-in with the new key is checked before a host counts as ready: C1.1
- failure modes: a host that fails keeps its state and is tried again: C1.3
- idempotency / retry: each step can run again; a line that is there is not added twice: C1.2
- authorization: existing: the host key must be known and strict checking stays on (ADR-0067)
- concurrency / ordering: the record is the lock; a host added during the run gets both lines: C1.4
- data lifecycle: the old key files go after the pointer moves; the old public body stays in the record: C1.5
- external-dependency failure: an offline host is tried when its tunnel comes up, not on a timer: C2.1
- state transitions: new line added, pointer moved, old line removed, per host: C1.1
- observability: doctor names the waiting and the forgotten hosts; the ADE shows nothing: C2.2

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Record `ssh/peer-key-replacement.json`.** `{"version":1,"new":"<gen>","hosts":{"<daemon
  id>":{"name":"..","new_line":true,"old_line_removed":false}},"old_bodies":[{"body":"..","hosts":[..]}]}`,
  owner-only, no secret. Rejected: the state in each peer descriptor; a host that was forgotten has no descriptor.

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
  incremental build stays warm. The parent makes the phase branch there (`git switch -c feat/1527-replace-peer-key`)
  from the closing commit of the phase before it in the program's table. Every shell runs with `CARGO_TARGET_DIR`
  unset and `CARGO_BUILD_JOBS=2` (runs were killed for memory before).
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
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is
  stopped through its handle. No proof touches `~/.ralphy`, the operator's keychain item or the operator's hosts.
- Commit style: one commit per stage, holding the code and its report
  `sealed-secrets-1519-h-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Sealed secrets H (#1527): replace the peer key host by host.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519/docs/plans/sealed-secrets-1519-h.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519
Branch: feat/1527-replace-peer-key
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/sealed-secrets-1519-h-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/sealed-secrets-1519-h-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/docs/plans/logs/sealed-secrets-1519-h-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-sealed-secrets-1519-h-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/sealed-secrets-1519-h_reviewer_<seq>.md`, `<seq>` from `001` per run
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
- The operator, on real hosts, after the merge: `ralphy doctor` shows no waiting host, and each host has one key line
  of this computer.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The new key on every host | critical | extended | opus | 19/19 | 7619e8efc | integrated | `h-stage-1` |
| 2 | The daemon runs it | critical | extended | opus | 19/19 | 51b545691 | integrated | `h-stage-2` |

Two reviews, both answered: `docs/plans/reports/sealed-secrets-1519-h_reviewer_001.md` and `_002.md`. Final gates green
at `39ccb4b42`; the Windows suite ran 5507 tests.
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The replacement record and its steps over a fake host
<!-- STAGE 1: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** It edits the keys file of remote hosts. A pointer that moves too early locks the operator out of a
host.
<!-- STAGE 1: size -->
**Size:** ~32k tokens over the listed files (large docs: only the rows named) and:
`docs/adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md`, `crates/ralphy-cli/src/host/shell.rs`,
`crates/ralphy-cli/src/host/password.rs`
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1527
<!-- STAGE 1: scope -->
**Scope:** Write the record and the resumable steps as a host flow of the CLI, over the `HostShell` seam.
**Commit subject:** `feat(host): replace the peer key on every host (#1527)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/peer/key/` - new `replacement.rs`: the record and its lock, with tests
- `crates/ralphy-daemon/src/peer/key.rs` - the exports
- `crates/ralphy-cli/src/host/pair/` - new `replace_key.rs` with its fake host tests; `connect.rs` and `remove.rs`
- `crates/ralphy-cli/src/host/pair.rs` - split first (477 lines), if no earlier phase did: `mod replace_key`; the add
  flow adds both lines
- `crates/ralphy-cli/src/host.rs` - split first (461 lines), if no earlier phase did: `host replace-key`, not listed
  in `--help`

<!-- STAGE 1: order -->
**Order of operations:**
1. One run of the flow does what it can now: it tries each host that waits, moves the pointer when every known host
   has the new line, then removes old lines. It ends with a list of what waits.
2. Use `AppendKey` and `remove_key_line` as they are; they work by the key body.
3. `host remove` takes the host out of the wait. When the host does not answer, its name goes to the old bodies.
4. `host add` during a run adds both lines, and removes an old body that the record knows for that host.
5. (Rulings, from phase G.)
   - A start of the daemon deletes each generation that the pointer does not name. The record names the new generation
     before its first file is written, and `generation::unnamed` skips it: a stop at any step keeps the new key.
   - `Ssh::run` signs in with the key in use for the path of any generation. Give the flow its own way to sign in with
     one named generation, to prove the new line on a host before the pointer moves.
   - Lock order: `KeyLock`, then the store lock. No lock is held while an `ssh` runs: a host that hangs would stop the
     start of the daemon, which waits 3 s for the key lock.
   - Every `ssh` that can ask starts with `askpass::spawn_waited`. The path of a new key passes `ensure_ssh_can_name`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — the pointer waits for the new line on every host · Proof: `nextest -p ralphy-cli the_pointer_waits_for_every_host`
- C1.2 — a stop after any step is resumed from the record · Proof: `nextest -p ralphy-cli a_stopped_replacement_is_resumed`
- C1.3 — an offline host keeps the old key in use · Proof: `nextest -p ralphy-cli an_offline_host_keeps_the_old_key`
- C1.4 — a host added during the run gets both lines · Proof: `nextest -p ralphy-cli a_host_added_meanwhile_gets_both_lines`
- C1.5 — a forgotten host keeps its old body in the record · Proof: `nextest -p ralphy-cli a_forgotten_host_stays_in_the_record`
- C1.6 — a removed host leaves the wait · Proof: `nextest -p ralphy-cli a_removed_host_leaves_the_wait`
Verify script: `docs/plans/sealed-secrets-1519-h-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The daemon runs the replacement and doctor names what is left
<!-- STAGE 2: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Wiring with one risk: a retry must follow a tunnel that comes up, not a timer that calls every
host.
<!-- STAGE 2: size -->
**Size:** ~27k tokens over the listed files (large docs: only the rows named) and:
`crates/ralphy-daemon/src/peer/tunnel.rs`, `docs/adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md`
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1527
<!-- STAGE 2: scope -->
**Scope:** Start the flow after the first sealing and when a tunnel comes up, and name in doctor what is left.
**Commit subject:** `feat(daemon): run the peer key replacement in the background (#1527)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/peer/` - new `key_replacement.rs`: when to run the flow, one at a time
- `crates/ralphy-daemon/src/peer.rs` - the module
- `crates/ralphy-daemon/src/dispatch/` - the verb, the way the other host verbs run
- `crates/ralphy-daemon/src/serve/` - starts it
- `crates/ralphy-daemon/src/peer/key/` - the record before the pointer, with its tests
- `crates/ralphy-cli/src/host/` - the safe write of the keys file, and the options of the old line, with tests
- `crates/ralphy-cli/src/host.rs` - the command, when it must change
- `docs/adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md` - D6 and Compliance
- `crates/ralphy-cli/src/doctor/sealing.rs` - the waiting and the forgotten hosts
- `crates/ralphy-cli/src/doctor/` - its tests
- `crates/ralphy-cli/src/cli/examples/machine.rs` - the doctor example
- `llms.txt` - what doctor says about the hosts
- `docs/ARCHITECTURE.md` - row 228
- `changelog.d/1527.md` - `kind: security`

<!-- STAGE 2: order -->
**Order of operations:**
1. Run the flow once after the start, when the record or the first sealing asks for it, and once each time the tunnel
   of a waiting host comes up. No timer.
2. A tunnel that is open keeps running when the pointer moves; the next `ssh` uses the new key.
3. Doctor reads the record from the store, so it works with no daemon.
4. (Rulings, from stage 1.) First, in their own commit `fix(host): a keys file is never left cut (#1527)`, because the
   daemon now edits the keys file of a host with no person present:
   - `WriteKeys` never leaves a cut file. The host writes the text to a new file beside the keys file, readable by the
     owner only, and compares its size with the size that Ralphy sent. Only then it copies it over the keys file, which
     keeps its owner, its rights, and a link that it can be. A different size changes nothing and is an error. No
     temporary file stays. The same for Windows. Prove the scripts with a real `sh` and `cmd` on a scratch file, cut
     input included; `ralphy host remove` gets this too.
   - The new line keeps the options of the old line on that host (`from=`, `restrict`, `command=`): it is the old line
     with the new type, body and comment. Quotes and spaces inside an option stay as they are. With no old line it is
     the plain line. The new key never gets more rights than the old one had.
5. (Ruling, from stage 1.) The first sealing saves the record (`KeyLock::replacement()`) before it moves the pointer, so
   a stop before the first run still starts the replacement. A failure to save leaves the old key in use, as every other
   failure of that step. The tests of phase G that count the files follow.
6. (Ruling, from stage 1.) The daemon runs `host replace-key` only when the record exists: with no record the command
   starts another replacement. The run has a limit of time and never holds the start of the daemon.
7. Correct the Compliance of ADR-0110: the replacement is checked by code now.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — a tunnel that comes up starts one run · Proof: `nextest -p ralphy-daemon a_tunnel_that_opens_retries_its_host`
- C2.2 — doctor names the waiting and forgotten hosts · Proof: `nextest -p ralphy-cli doctor_names_the_hosts_with_an_old_key`
- C2.3 — two triggers start one run · Proof: `nextest -p ralphy-daemon one_key_replacement_runs_at_a_time`
- C2.4 — a cut write leaves the keys file as it was · Proof: `nextest -p ralphy-cli a_cut_write_keeps_the_keys_file`
- C2.5 — the new line keeps the options of the old one · Proof: `nextest -p ralphy-cli the_new_line_keeps_the_options`
- C2.6 — a stop before the first run still replaces · Proof: `nextest -p ralphy-daemon the_first_sealing_asks_for_a_new_key`
Verify script: `docs/plans/sealed-secrets-1519-h-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---
