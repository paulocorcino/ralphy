# Sealed secrets B (#1521): seal the daemon's own secrets on Windows - Staged Execution Plan

<!-- scaffolded 2026-12-24 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/sealed-secrets-1519-b.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/sealed-secrets-1519-b-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/sealed-secrets-1519-b.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/sealed-secrets-1519-b.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/sealed-secrets-1519-b-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/sealed-secrets-1519-b/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/sealed-secrets-1519-b.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/sealed-secrets-1519-b.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close sealed-secrets-1519-b with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # new cryptographic file format, irreversible migration of the operator's secrets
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
`chore(plans): land sealed-secrets-1519-b staged plan + verify scripts`: the plan, `_verify.py`,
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
The tracer of ADR-0109: one path from the store key to the ADE, on Windows, for the secrets that only the daemon
reads. Every later phase adds a secret or a mechanism to what this phase builds. On Linux and macOS the store key is
owner-only until phase D.

Read first: ADR-0109 D1 to D3, D5 to D7, and `docs/research/sealed-secrets-spike-0109.md` (*Windows DPAPI*).

In scope: daemon token, TOTP seed and pending seed, device key, password hash, vault identities, received relay
grants. Out of scope: every secret read outside the daemon (phase C) and every replacement (phase F).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: magic, version, key id, kind and id are checked before the bytes are used: C1.2, C1.3
- failure modes: each failure is one `SealedError` with the secret and a reason: C1.4, C2.2
- idempotency / retry: a first sealing that stopped in the middle runs again: C3.2
- authorization: a login secret that does not open never opens the login: C2.3
- concurrency / ordering: two processes that mint end with one secret, under the store lock: C1.5
- data lifecycle: plain Telegram config deleted, `--purge` removes the key: C3.4, C4.4
- external-dependency failure: DPAPI refuses: a named error, never another mechanism: C1.4
- state transitions: each kind goes plain to sealed, never back: C3.3
- observability: attention item, doctor line and one Settings line: C4.1, C4.2, C4.3

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Sealed file, version 1.** `RALPHY-SEALED 1\n`, the key id (8 random bytes), the nonce (24 bytes), then the
  XChaCha20-Poly1305 ciphertext. Associated data: the header line, the key id, the kind, and the id of the secret,
  each with its length before it. Rejected: no key id. After a crash in the middle of a move up (D4a), nothing would
  tell which of two store keys opens a file.
- **Store key file `store-key`.** `RALPHY-STORE-KEY 1 <mechanism>\n`, the key id, then the protected bytes.
  `<mechanism>` is a closed set: `dpapi`, `keychain`, `windows-binary`, `systemd-creds`, `machine-binding`,
  `owner-only`. Rejected: a mechanism that is tried in turn when the key is opened; ADR-0109 D4 forbids it.
- **Record `sealing.json`.**
  `{"version":1,"secrets":{"<kind>":"sealed"},"done":["<step>"],"pending":["<replacement>"]}`, owner-only, not secret.
  The state is per kind. Rejected: one flag for the whole store. After this phase it would make phase C refuse the
  plain files of the secrets that phase C adds.
- **The vault identity set aside uses the same kind and id as the current one.** `set_aside` and `take_back` stay a
  rename. Rejected: a kind of its own, because the rename would need the store key and a second write.
- **New direct dependencies:** `chacha20poly1305` and `zeroize`. Both are in `Cargo.lock` already, through `age`.
  Rejected: `age` itself for each secret; it has no associated data, so a file moved to another secret would open.
- **After the first sealing an older Ralphy cannot read the store.** ADR-0109 D6 forces this; the changelog says it.

## Alternatives considered
- One stage for the module and the first secret together: rejected, because the format needs its own deep review and
  the reading passes 80k tokens.
- The first sealing before the callers use the pair: rejected, because the daemon could not read what it sealed.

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
- Invariants: no secret in an argument, an environment variable, a temporary file, a log line or an error text; an
  error names the secret and the reason, never its bytes. A failure to open is never read as an absent file, nothing
  is minted in its place, and no failure makes the daemon accept a login or a bind it refused before. No code outside
  `sealed` reads or writes a file of the list. English only, with the words of CONTEXT.md (**store key**, **sealed
  secret**, **protection level**, **first sealing**, **peer key**). Where code and ADR differ, the ADR wins, unless
  the program's `## Context` (`docs/plans/sealed-secrets-1519.md`) records a decision.
- Worktree setup: one tree for the whole program, `C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519`, so the
  incremental build stays warm. The parent makes the phase branch there (`git switch -c feat/1521-seal-windows`) from
  the closing commit of the phase before it in the program's table. Every shell runs with `CARGO_TARGET_DIR` unset and
  `CARGO_BUILD_JOBS=4` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is
  stopped through its handle. No proof touches `~/.ralphy`, the operator's keychain item or the operator's hosts.
- Commit style: one commit per stage, holding the code and its report
  `sealed-secrets-1519-b-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Sealed secrets B (#1521): seal the daemon's own secrets on Windows.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519/docs/plans/sealed-secrets-1519-b.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/sealed-secrets-1519
Branch: feat/1521-seal-windows
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/sealed-secrets-1519-b-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/sealed-secrets-1519-b-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\sealed-secrets-1519/docs/plans/logs/sealed-secrets-1519-b-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-sealed-secrets-1519-b-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/sealed-secrets-1519-b_reviewer_<seq>.md`, `<seq>` from `001` per run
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
- `crates/ralphy-daemon/src/sealed.rs`: stages 1, 2, 3, 4
- `crates/ralphy-daemon/src/sealed/`: stages 1, 2, 3, 4

## End-to-end verification (after final stage)
- On Windows, start the built daemon on a copy of a plain test store (`RALPHY_DAEMON_DIR`, port 0), sign in with the
  old session cookie, stop it, start it again. Expected: still signed in, every file of the list starts with
  `RALPHY-SEALED 1`.
- Look at the Settings line and at the attention item in a browser with a scratch store, at 390 and 1280 pixels, in
  the light and the dark theme (docs/TESTING.md). Screenshots go to `.ralphy/screenshots`.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The sealing module: store key, sealed file, open or mint | critical | extended | opus | 7/7 | 32897ef83 | integrated | `sealed-secrets-1519-b-stage-1-report.md` |
| 2 | The daemon's own secrets go through the sealing pair | critical | extended | opus | 5/5 | 6a8ee74ec | integrated | `sealed-secrets-1519-b-stage-2-report.md` |
| 3 | The first sealing at daemon start | critical | extended | opus | 6/6 | d6bcf7d83 | integrated | `sealed-secrets-1519-b-stage-3-report.md` |
| 4 | The protection level and a secret that does not open are shown | standard | standard | sonnet | 4/4 | 40eadde64 | integrated | `sealed-secrets-1519-b-stage-4-report.md` |

Reviews: 001 pass-with-fixes, 002 fail, 003 and 004 pass-with-fixes (`docs/plans/reports/`). The operator approved the
second fix round and asked for the older gap of the required login to be closed. Fix commits: `988e91a03`, `6c4cfdf24`,
`8e79aa5c2`, `7853d2698`, `976afb3fe`, `db2ab6f31` and the catalog text after it. End to end: a real daemon on scratch
stores at 1280 and 390 px; the ADE has one theme only, dark. The old cookie is proved by `tests/first_sealing.rs`.
Left for a person: a failed `update-ralphy.ps1` puts the older binary back, and it cannot read a sealed store.
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The sealing module: store key, sealed file, open or mint
<!-- STAGE 1: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A new cryptographic format that every store will hold, and native calls. The module is `pub` and
has no caller yet, so a mistake here reaches no operator.
<!-- STAGE 1: size -->
**Size:** ~37k tokens over the listed files (large docs: only the rows named) and:
`docs/adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md`,
`crates/ralphy-daemon/src/owner_only.rs`, `crates/ralphy-daemon/src/auth/token.rs`,
`docs/research/sealed-secrets-spike-0109.md`
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1521
<!-- STAGE 1: scope -->
**Scope:** Add the module `sealed`: the closed enum of secrets, the store key with DPAPI or owner-only, seal and open,
one open-or-mint, the store lock and the named error.
**Commit subject:** `feat(daemon): the sealing module and its store key (#1521)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/sealed.rs` - new: the public pair, `open_or_mint`, `ProtectionLevel`
- `crates/ralphy-daemon/src/sealed/` - new: `secret`, `blob`, `store_key`, `mechanism/`, `lock`, `error`, and their
  tests
- `crates/ralphy-daemon/src/lib.rs` - `pub mod sealed`
- `crates/ralphy-daemon/Cargo.toml` - the two crates; the `Win32_Security_Cryptography` feature
- `Cargo.toml` - workspace entries for the two crates, if the crate style asks for them
- `Cargo.lock` - written by cargo

<!-- STAGE 1: order -->
**Order of operations:**
1. Write `Secret` as an enum. Each variant gives its kind (a fixed word), its id if it has one, and its path in a
   store. Start with the secrets of this phase only.
2. Write the blob format of the door with pure functions over bytes, and its refusal tests first.
3. Write the store key: `make` (exclusive create, first mechanism that works, then open it again to check it) and
   `open` (only the mechanism that the header names). Keep the opened key in memory, one per store path.
4. DPAPI: CurrentUser, `CRYPTPROTECT_UI_FORBIDDEN`, a fixed entropy. Free the buffer that the system returns and
   overwrite it first. Map the error code to a reason in words.
5. `seal`, `open` and `open_or_mint` follow program decisions 1 and 2: no store key means a plain owner-only write; a
   kind recorded as sealed refuses a plain file. All writes go through `write_owner_only` under a lock file
   (`std::fs::File::lock`).

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — a sealed secret opens with its own store key · Proof: `nextest -p ralphy-daemon a_sealed_secret_opens_again`
- C1.2 — a file moved to another secret does not open · Proof: `nextest -p ralphy-daemon a_file_of_another_secret_does_not_open`
- C1.3 — a changed byte anywhere does not open · Proof: `nextest -p ralphy-daemon a_changed_byte_does_not_open`
- C1.4 — another store key gives a named error · Proof: `nextest -p ralphy-daemon another_store_key_is_a_named_error`
- C1.5 — two processes that mint get one secret · Proof: `nextest -p ralphy-daemon two_mints_end_with_one_secret`
- C1.6 — real DPAPI round trip (Windows) · Proof: `nextest -p ralphy-daemon dpapi_protects_and_opens_the_store_key`
- C1.7 — no OS mechanism gives an owner-only key · Proof: `nextest -p ralphy-daemon no_mechanism_keeps_the_key_owner_only`
Verify script: `docs/plans/sealed-secrets-1519-b-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The daemon's own secrets go through the sealing pair
<!-- STAGE 2: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** It changes how every login secret is read. A failure read as an absent file would open the login
on loopback, as `compute_policy_with` does today when there is no seed. It stays one stage: a store with half of these
readers changed is a state that no test should have to hold.
<!-- STAGE 2: size -->
**Size:** ~62k tokens over the listed files (large docs: only the rows named) and:
`crates/ralphy-daemon/src/auth/policy.rs`, `crates/ralphy-daemon/src/routes/api_security/step_up.rs`,
`crates/ralphy-daemon/src/vault/conflict.rs`
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1521
<!-- STAGE 2: scope -->
**Scope:** Read and write the daemon's own secrets only through `sealed`, with the public function signatures as they
are.
**Commit subject:** `feat(daemon): the daemon's secrets go through the sealing pair (#1521)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/auth/token.rs` - load, save and ensure call the pair; `ensure_token_at` is `open_or_mint`
- `crates/ralphy-daemon/src/auth/boot.rs` - a secret that does not open is an error, never `None`
- `crates/ralphy-daemon/src/auth/tests.rs` - split first (468 lines), or a new sibling: the boot cases of C2.3
- `crates/ralphy-daemon/src/totp.rs` - seed and pending seed
- `crates/ralphy-daemon/src/password.rs` - the hash
- `crates/ralphy-daemon/src/device.rs` - the key; `load_or_create` is `open_or_mint`
- `crates/ralphy-daemon/src/audit.rs` - the caller of the device key
- `crates/ralphy-daemon/src/vault/keystore.rs` - `keep` and `read_identity`
- `crates/ralphy-daemon/src/vault/kept.rs` - the received grants
- `crates/ralphy-daemon/src/vault/tests/keystore.rs` - the rename case of C2.4
- `crates/ralphy-daemon/src/routes/api_security/store.rs` - errors that `.ok()` drops today reach the reply
- `crates/ralphy-daemon/src/sealed.rs` - what the callers need
- `crates/ralphy-daemon/src/sealed/` - the same

<!-- STAGE 2: order -->
**Order of operations:**
1. Keep each `*_from(path)` and `*_to(path)` function: about 40 test files and `ralphy-cli` call them. Each one names
   its `Secret` and passes the path on.
2. Remove the two other mint functions; both call `open_or_mint`. An empty file is not absent any more.
3. In `boot.rs`, a seed, a token or a password hash that does not open stops the daemon start when the policy needs it
   (a network bind, require-login, require-token), with the named error. In any other case the daemon starts and logs
   it.
4. Search for `.ok()`, `unwrap_or_default` and `NotFound` at each reader, and make only a missing file count as
   absent.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — the three mints are one function · Proof: `nextest -p ralphy-daemon token_seed_and_device_key_are_minted_by_one_function`
- C2.2 — an empty token file is an error and is kept · Proof: `nextest -p ralphy-daemon an_empty_token_file_is_refused_and_kept`
- C2.3 — a seed that does not open keeps the login shut · Proof: `nextest -p ralphy-daemon a_seed_that_does_not_open_keeps_the_login`
- C2.4 — an identity set aside opens after the rename · Proof: `nextest -p ralphy-daemon an_identity_set_aside_still_opens`
- C2.5 — an identity that does not open reads as closed · Proof: `nextest -p ralphy-daemon a_vault_whose_identity_fails_is_closed`
Verify script: `docs/plans/sealed-secrets-1519-b-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The first sealing at daemon start
<!-- STAGE 3: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** An irreversible change of the operator's files at a daemon start. It must survive a stop at any
point.
<!-- STAGE 3: size -->
**Size:** ~36k tokens over the listed files (large docs: only the rows named) and:
`crates/ralphy-daemon/src/auth/boot.rs`, `crates/ralphy-daemon/src/vault/keystore.rs`,
`crates/ralphy-daemon/src/owner_only.rs`
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1521
<!-- STAGE 3: scope -->
**Scope:** At start, make the store key, seal each secret of the list with its value, run the one-time steps and
record each result.
**Commit subject:** `feat(daemon): the first sealing at the first start (#1521)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/sealed/` - new `first.rs` and `record.rs`, with tests
- `crates/ralphy-daemon/src/sealed.rs` - the entry point `first_sealing(store)`
- `crates/ralphy-daemon/src/serve.rs` - split first (458 lines): call it before the token is read
- `crates/ralphy-daemon/src/serve/` - the part that the split moves out
- `crates/ralphy-daemon/src/telegram_state/legacy.rs` - delete the old config after the copy
- `crates/ralphy-daemon/src/vault/relay.rs` - end the grants of every checkout, once
- `crates/ralphy-daemon/tests/first_sealing.rs` - new: a daemon start on a plain store, over HTTP

<!-- STAGE 3: order -->
**Order of operations:**
1. Order: open or make the store key, then for each secret of the enum: open it plain, seal it, open it again, record
   the kind. Then the one-time steps: delete the old Telegram config, end the issued grants.
2. Test the resume by running the steps with a stop after each one, not with a timer.
3. If the store key cannot be opened, change nothing, keep the daemon running where the policy allows it, and keep the
   error for stage 4.
4. Two daemons on one store: the store lock makes the second one wait, then find the work done.
5. (Ruling of the parent, from stage 1.) `store_key::make` writes `store-key` before it proves that the key opens again.
   Prove it in memory first: a mechanism that protects but does not open is one that does not work, so the next one
   is tried, and no invalid key file is left. Add a test.
6. (Ruling.) Seal the files of a kind before the record names it. `StoreLock` is not reentrant. A file that starts like a
   sealed file but is damaged must stop the sealing of that kind, and is never sealed again as if it were plain.
7. (Ruling.) The old Telegram config is outside the store. Delete it only when the store is the operator's own, as
   `remove_legacy` decides: a daemon on a scratch store, and every test, must leave the operator's real file alone.
8. (Ruling.) `first_sealing` runs before `token_at_boot` in `serve.rs`.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — after the start every secret keeps its value, sealed · Proof: `nextest -p ralphy-daemon every_secret_is_sealed_with_its_value`
- C3.2 — a stop after any step loses nothing · Proof: `nextest -p ralphy-daemon a_stop_after_any_step_is_resumed`
- C3.3 — a plain file is refused after its kind is sealed · Proof: `nextest -p ralphy-daemon a_plain_file_is_refused_after_sealing`
- C3.4 — the old Telegram config is deleted · Proof: `nextest -p ralphy-daemon the_old_telegram_config_is_deleted`
- C3.5 — the issued relay grants end once · Proof: `nextest -p ralphy-daemon the_issued_grants_end_once`
- C3.6 — the old session cookie still signs in · Proof: `nextest -p ralphy-daemon the_session_survives_the_first_sealing`
Verify script: `docs/plans/sealed-secrets-1519-b-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The protection level and a secret that does not open are shown
<!-- STAGE 4: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** Known patterns: one doctor file, one attention kind, one Settings line. The words are fixed by
ADR-0109 D7. It stays one stage: one reply field feeds all three places.
<!-- STAGE 4: size -->
**Size:** ~72k tokens over the listed files (large docs: only the rows named) and:
`crates/ralphy-daemon/assets/ui/wb-attention.ts`
**Depends on:** Stage 3
<!-- STAGE 4: items -->
**Items:** #1521
<!-- STAGE 4: scope -->
**Scope:** Show the protection level in doctor, show it in Settings only when it is Owner-only, and name each secret
that does not open.
**Commit subject:** `feat(daemon): show the protection level and a secret that does not open (#1521)`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/src/sealed/` - the level and the failures that the daemon keeps
- `crates/ralphy-daemon/src/sealed.rs` - the same
- `crates/ralphy-daemon/src/attention.rs` - the kind `secret-closed`; it is not dismissable while the failure lasts
- `crates/ralphy-daemon/src/attention/` - new `sealed.rs`; the arms of `telegram.rs`; tests
- `crates/ralphy-daemon/src/routes/api_daemon.rs` - the level and the failures in the reply
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - text, icon and action `none`
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - split first (454 lines): the two reply fields
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.ts` - one member that the line reads
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html` - one line in the Daemon section
- `crates/ralphy-daemon/ui-tests/wb-attention-machine.test.mjs` - the new kind; `wb-attention.test.mjs` is near the
  size limit
- `crates/ralphy-daemon/ui-tests/wb-settings-dialog.test.mjs` - C4.3
- `crates/ralphy-cli/src/doctor.rs` - split first (468 lines): call the new file
- `crates/ralphy-cli/src/doctor/` - new `sealing.rs` with its tests; the split
- `crates/ralphy-cli/src/uninstall/tests.rs` - C4.4; `uninstall.rs` itself needs no change on Windows
- `crates/ralphy-cli/src/cli/examples/machine.rs` - the doctor example
- `llms.txt` - what doctor says about the protection level
- `docs/DESIGN-SYSTEM.md` - the attention kind and the Settings line, before the code
- `docs/ARCHITECTURE.md` - rows 159, 201 and 227: remove `(planned)` for what is built
- `changelog.d/1521.md` - `kind: security`

<!-- STAGE 4: order -->
**Order of operations:**
1. The daemon keeps the level that it read at start. Doctor reads it from the header of the store key, so it also
   works when no daemon runs. Neither one tries a mechanism to learn the level.
2. Words: "Protected by the system", "Tied to this computer", "Not protected: a copy opens anywhere". Each failure
   says the secret, the reason and the one action that replaces it.
3. The attention kind moves the exhaustive matches and the reply ratchets; follow the compiler and the ratchet texts.
   `PEER_PROTOCOL_VERSION` stays 7: an older peer must read the list with an unknown kind left out.
4. (Ruling of the parent, from stage 3.) `first_sealing` returns `FirstSealing { level, closed, undone }` and `seal_store`
   only logs it: keep it in memory. `closed` covers only the kinds that this run tried, so the daemon also opens each
   sealed file of a recorded kind once at start, and a later failure or repair changes the list.
5. (Ruling.) `GET /api/security/state` has the field `unusable` since stage 2. Feed it from the same fact, not from a
   second computation.
6. (Ruling.) Never print the environment (`env`, `set`, `Get-ChildItem Env:`): it holds secrets of the operator.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 — a secret that does not open is one request · Proof: `nextest -p ralphy-daemon a_secret_that_does_not_open_asks_once`
- C4.2 — doctor names the level and each failure · Proof: `nextest -p ralphy-cli doctor_names_the_level_and_the_closed_secret`
- C4.3 — Settings shows a line only for Owner-only · Proof: `node --test ui-tests: the protection line shows only when nothing protects`
- C4.4 — `--purge` leaves no store key and no sealed file · Proof: `nextest -p ralphy-cli purge_removes_the_key_and_the_sealed_files`
Verify script: `docs/plans/sealed-secrets-1519-b-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none
<!-- END STAGE 4 -->
---
