# Sealed secrets G (#1526): encrypt the peer key with a sealed passphrase - Staged Execution Plan

<!-- scaffolded 2026-12-24 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/sealed-secrets-1519-g.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/sealed-secrets-1519-g-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/sealed-secrets-1519-g.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/sealed-secrets-1519-g.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/sealed-secrets-1519-g-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/sealed-secrets-1519-g/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/sealed-secrets-1519-g.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/sealed-secrets-1519-g.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close sealed-secrets-1519-g with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # one key opens every peer on another machine; a mistake locks all of them out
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
`chore(plans): land sealed-secrets-1519-g staged plan + verify scripts`: the plan, `_verify.py`,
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
A copy of the store reaches every peer today, because the peer key has no passphrase. This phase encrypts it and gives
`ssh` the passphrase through the askpass module of phase A.

Read first: ADR-0110 D1 to D5 and D7, and all of `docs/research/peer-key-spike-2026-12-24.md`.

The public half does not change here, so no host needs a new key line. Phase H replaces the key itself.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: the prompt must name the exact path of this generation: C2.2
- failure modes: a refused passphrase is a named end reason of the tunnel: C2.4
- idempotency / retry: a stop during the first encryption leaves the old key in use: C3.2
- authorization: one nonce, one answer, 60 s: C2.2; phase A holds the registry
- concurrency / ordering: the nonce is registered before `ssh` starts, outside the tunnel lock: C2.3
- data lifecycle: the plain key file is deleted after the pointer names the encrypted one: C3.3
- external-dependency failure: `ssh-keygen` that is missing or fails keeps the old key and says so: C3.2
- state transitions: generation written, checked, then named by the pointer: C1.2
- observability: tunnel end reason and the named error of phase B: C2.4

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Names.** `ssh/peer_ed25519.<gen>`, `.pub`, `.passphrase` (sealed), and the pointer `ssh/peer-key.json`
  `{"version":1,"current":"<gen>"}`; `<gen>` is 8 random bytes in hex. Rejected: a number that counts up; two
  processes could choose the same one.
- **Descriptor field `uses_peer_key = true`** in the tunnel table, in place of the path. An old descriptor whose path
  is the old peer key file reads as marked. Rejected: a rewrite of the path at each change; a failed write would leave
  a peer with a deleted key.
- **`ssh` options with the peer key:** `BatchMode=no`, `PreferredAuthentications=publickey`,
  `NumberOfPasswordPrompts=1`, `IdentitiesOnly=yes`, `StrictHostKeyChecking=yes`, stdin closed. ADR-0110 D5 fixes
  them.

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
  feat/1526-peer-key-passphrase`) from the closing commit of the phase before it in the program's table. Every shell
  runs with `CARGO_TARGET_DIR` unset and `CARGO_BUILD_JOBS=2` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is
  stopped through its handle. No proof touches `~/.ralphy`, the operator's keychain item or the operator's hosts.
- Commit style: one commit per stage, holding the code and its report
  `sealed-secrets-1519-g-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Sealed secrets G (#1526): encrypt the peer key with a sealed passphrase.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519/docs/plans/sealed-secrets-1519-g.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519
Branch: feat/1526-peer-key-passphrase
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/sealed-secrets-1519-g-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/sealed-secrets-1519-g-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/docs/plans/logs/sealed-secrets-1519-g-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-sealed-secrets-1519-g-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/sealed-secrets-1519-g_reviewer_<seq>.md`, `<seq>` from `001` per run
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
- `crates/ralphy-daemon/src/peer/key.rs`: stages 1, 3
- `crates/ralphy-daemon/src/peer/key/`: stages 1, 3
- `crates/ralphy-daemon/src/peer/askpass/`: stages 1, 2
- `crates/ralphy-daemon/src/sealed/`: stages 1, 3

## End-to-end verification (after final stage)
- The operator, before the first release with this change: one tunnel to a real host from Windows, and one from an
  OpenSSH older than 8.4 (ADR-0110 D7).
- On a scratch store with a plain peer key and a local test `sshd` where there is one: the tunnel opens after the
  first sealing with no change on the host.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The peer key in generations | critical | extended | opus | 5/5 | a14304d4a | integrated | `g-stage-1` |
| 2 | ssh gets the passphrase | critical | extended | opus | 5/5 | 62e664f0b | integrated | `g-stage-2` |
| 3 | The first sealing encrypts the key | critical | extended | opus | 4/4 | 474009bdb | integrated | `g-stage-3` |

Two reviews, both pass-with-fixes: `docs/plans/reports/sealed-secrets-1519-g_reviewer_001.md` and `_002.md`. Final gates
green at `43971a3ca`; the Windows suite ran 5456 tests.
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The peer key in generations, with a sealed passphrase
<!-- STAGE 1: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** One key opens every peer. The layout on disk and the order of the writes are hard to change later.
<!-- STAGE 1: size -->
**Size:** ~35k tokens over the listed files (large docs: only the rows named) and:
`docs/adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md`,
`docs/research/peer-key-spike-2026-12-24.md`, `crates/ralphy-daemon/src/peer/askpass.rs`
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1526
<!-- STAGE 1: scope -->
**Scope:** Keep the peer key in generations, each with a sealed passphrase, and mark a descriptor that uses it.
**Commit subject:** `feat(peer): the peer key has generations and a sealed passphrase (#1526)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/peer/key.rs` - generations, the pointer, generate with a passphrase
- `crates/ralphy-daemon/src/peer/key/` - new: `generation.rs`, the `ssh-keygen` run, tests
- `crates/ralphy-daemon/src/peer/askpass/` - the two `ssh-keygen` kinds
- `crates/ralphy-daemon/src/sealed/` - the variant `PeerKeyPassphrase(gen)`
- `crates/ralphy-daemon/src/peer.rs` - the mark in `TunnelSpec`
- `crates/ralphy-daemon/src/peer/tests/` - the old descriptor of C1.5
- `crates/ralphy-cli/src/host/pair.rs` - split first (477 lines): writes the mark
- `crates/ralphy-cli/src/host/pair/connect.rs` - takes the path from `peer::key`
- `crates/ralphy-daemon/src/bin/ssh_test_child.rs` - new: fake `ssh` and `ssh-keygen`
- `crates/ralphy-daemon/tests/peer_key.rs` - new: C1.1 to C1.4

<!-- STAGE 1: order -->
**Order of operations:**
1. A new key: mint the passphrase (32 random bytes, base64url) with `open_or_mint`, run `ssh-keygen` with no `-N`,
   answer its two prompts, check the key, write the pointer last.
2. Tell whether a key has a passphrase from the key file header, in a pure function.
3. A key with no generation keeps working in this stage: stage 3 converts it.
4. (Ruling, from phases B and C.) The new kind has its words in `sealed/secret.rs` and `sealed/advice.rs` (`again()`), and
   its files in the sweep of `sealed/leftover.rs`; the pin `only_sealed_names_the_sealed_files` covers them. The advice
   for a passphrase that does not open works with the key as it is: until phase H, the operator adds each host again.
5. (Ruling, from phase A.) `askpass::Rule::Listed` is the exact list with a count, and `Listener` is the long-lived
   server: use them. A failure to read the pointer is an error, never "there is no key"; nothing is generated then.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — no argument of `ssh-keygen` holds a passphrase · Proof: `nextest -p ralphy-daemon ssh_keygen_gets_no_passphrase_argument`
- C1.2 — the pointer changes only after the key is checked · Proof: `nextest -p ralphy-daemon a_failed_keygen_leaves_the_pointer`
- C1.3 — an existing passphrase is never replaced · Proof: `nextest -p ralphy-daemon a_passphrase_is_never_replaced`
- C1.4 — a real key refuses an empty passphrase · Proof: `nextest -p ralphy-daemon a_generated_key_needs_its_passphrase`
- C1.5 — an old descriptor with the key path is marked · Proof: `nextest -p ralphy-daemon an_old_descriptor_uses_the_peer_key`
Verify script: `docs/plans/sealed-secrets-1519-g-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - ssh gets the passphrase through askpass
<!-- STAGE 2: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** It removes `BatchMode=yes` from an `ssh` that runs with nobody present; a wrong rule could answer
a prompt of a hostile host.
<!-- STAGE 2: size -->
**Size:** ~29k tokens over the listed files (large docs: only the rows named) and:
`docs/adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md`,
`docs/research/peer-key-spike-2026-12-24.md`
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1526
<!-- STAGE 2: scope -->
**Scope:** Start each `ssh` that uses the peer key with the options of ADR-0110 D5 and one answer from the askpass
module.
**Commit subject:** `feat(peer): ssh gets the passphrase of the peer key from Ralphy (#1526)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/peer/askpass.rs` - one function adds the options and the environment
- `crates/ralphy-daemon/src/peer/askpass/` - the `ssh` kind and its rule
- `crates/ralphy-daemon/src/peer/tunnel.rs` - split first (426 lines): asks for the options; registers the nonce
  before the start
- `crates/ralphy-daemon/src/peer/tunnel/` - the split, the end reason in `said.rs`, tests
- `crates/ralphy-daemon/src/serve/` - starts the listener and opens the passphrase at start
- `crates/ralphy-cli/src/host/ssh.rs` - `ssh_argv` asks for the same options
- `crates/ralphy-cli/src/host/ssh/tests.rs` - both argv forms
- `crates/ralphy-daemon/tests/peer_tunnel/main.rs` - the argv, and C2.3
- `crates/ralphy-daemon/tests/peer_tunnel/by_name.rs` - the argv

<!-- STAGE 2: order -->
**Order of operations:**
1. The options live in one function; the tunnel and the host flows both call it. An `ssh` with the operator's own key
   keeps its argv byte for byte.
2. The daemon keeps the opened passphrase in memory. A reconnect registers a new nonce and reads no file.
3. If the passphrase does not open at start, each tunnel with the peer key stays down with that reason, and the other
   tunnels start.
4. `SSH_ASKPASS` is `running_exe()`; `SSH_ASKPASS_REQUIRE=force`; `DISPLAY` as the password path sets it. On Linux and
   Windows an update replaces the binary while the daemon runs: the path must still start a Ralphy binary then.
5. (Ruling, from stage 1.) `TunnelSpec::with_key_path` reads the pointer at each start of `ssh`: C2.3 needs the path in
   memory too. After `ralphy host add` made a new generation, the running daemon must use it with no restart: read the
   store again when it can be read and the pointer changed, and keep what is in memory when it cannot be read.
6. (Ruling, from stage 1.) Before the rule is fixed, measure the prompt of `ssh` for an encrypted key with both programs
   of this computer (`C:/Windows/System32/OpenSSH/ssh.exe` 9.5 and `/usr/bin/ssh` 10.0), also with a path of more than
   100 characters: an older `ssh` can cut the path. A local `sshd` on a free port with scratch keys is enough, or a fake
   server; never a host of the operator. Accept only exact texts that contain the path that Ralphy built. A path that
   the program cuts gets a named error, not an answer to a shorter text, unless the cut text still names one file only.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — an operator's own key keeps `BatchMode=yes` · Proof: `nextest -p ralphy-cli the_operators_key_keeps_batch_mode`
- C2.2 — another key path in the prompt gets no answer · Proof: `nextest -p ralphy-daemon a_prompt_for_another_key_gets_no_answer`
- C2.3 — a reconnect works with the store gone · Proof: `nextest -p ralphy-daemon a_reconnect_reads_no_store_file`
- C2.4 — a refused passphrase is a named end reason · Proof: `nextest -p ralphy-daemon a_refused_passphrase_is_named`
- C2.5 — the tunnel and the host flow use the same options · Proof: `nextest -p ralphy-cli tunnel_and_host_flow_share_the_options`
Verify script: `docs/plans/sealed-secrets-1519-g-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The first sealing encrypts the existing peer key
<!-- STAGE 3: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** It changes the operator's only key file. The old key must work until the new file is proven.
<!-- STAGE 3: size -->
**Size:** ~26k tokens over the listed files (large docs: only the rows named) and:
`docs/adr/0110-the-peer-key-has-a-passphrase-that-only-the-store-opens.md`, `crates/ralphy-daemon/src/peer/askpass.rs`
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1526
<!-- STAGE 3: scope -->
**Scope:** At the first sealing, encrypt the existing peer key from a copy and delete the plain file.
**Commit subject:** `feat(peer): the first sealing encrypts the peer key (#1526)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/sealed/` - the step in `first.rs`
- `crates/ralphy-daemon/src/peer/key.rs` - `encrypt_existing`
- `crates/ralphy-daemon/src/peer/key/` - the same, with tests
- `crates/ralphy-cli/src/host/pair/` - text that says that the key has no passphrase
- `crates/ralphy-cli/src/host/report.rs` - the same, if it is there
- `crates/ralphy-cli/src/cli/examples/machine.rs` - the same, if it is there
- `llms.txt` - the same, if it is there
- `docs/ARCHITECTURE.md` - row 197
- `changelog.d/1526.md` - `kind: security`

<!-- STAGE 3: order -->
**Order of operations:**
1. Copy the key to an owner-only file of the new generation, run `ssh-keygen -p` on the copy, check that its public
   half is the same and that the empty passphrase fails, write the pointer, then delete the old file.
2. `Enter old passphrase` means that the key has one: stop, change nothing, and name it.
3. Search the repository for "passphrase" and correct each sentence that is no longer true.
4. (Ruling, from phase B.) `first_sealing` holds the store lock, and the lock is not reentrant: the step gets its write
   from the run. A failure goes to `undone`, is shown, and never stops the daemon; the next start tries again. No plain
   copy of the key stays after a failure or a stop: the sweep deletes the files of a generation that no pointer names,
   but never the key that is in use. The sweep holds `ssh/peer-key.lock` while it runs: `ralphy host add` can be making
   a generation at that moment. Take the two locks in one order everywhere, and write that order in a comment.
5. (Ruling, from stage 2.) No tunnel that works before this phase stops because of it:
   - `ssh` cuts a path after 100 bytes and then gets no answer. When the path of the new file is longer, do not encrypt:
     keep the plain key in use, and show why with the action (a shorter path for the store). `ralphy host add` refuses
     to make a new key there with the same words.
   - An old key whose `.pub` file is missing still signs in: a tunnel needs no public half. The encryption takes the
     public half from the header of the key file and writes the new `.pub` from it.
   - When `ssh-keygen` is not on the computer, the old key stays in use too.
6. `Ssh::run` of the CLI opens only the key that the pointer names. Phase H needs a sign-in with a generation that the
   pointer does not name yet; do not build it here.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — the public half stays the same · Proof: `nextest -p ralphy-daemon encrypting_keeps_the_public_half`
- C3.2 — a stop or a failure keeps the old key in use · Proof: `nextest -p ralphy-daemon a_failed_encryption_keeps_the_old_key`
- C3.3 — the plain key is deleted after the pointer · Proof: `nextest -p ralphy-daemon the_plain_key_goes_after_the_pointer`
- C3.4 — a key that has a passphrase is not touched · Proof: `nextest -p ralphy-daemon a_key_with_a_passphrase_is_left_alone`
Verify script: `docs/plans/sealed-secrets-1519-g-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---
