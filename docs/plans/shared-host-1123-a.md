# Shared host 1/7: the port of each account is chosen at install and stored (#1124) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/shared-host-1123-a.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/shared-host-1123-a-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/shared-host-1123-a.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/shared-host-1123-a.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/shared-host-1123-a-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/shared-host-1123-a/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/shared-host-1123-a.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/shared-host-1123-a.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close shared-host-1123-a with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # public contract: daemon.toml keys and describe's port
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
`chore(plans): land shared-host-1123-a staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase A of program `shared-host-1123` (epic #1123), issue #1124: `ralphy daemon install` chooses a port
for the account once, stores it as `port` in the account's `daemon.toml`, and every command that finds the daemon
reads it. Decision: ADR-0032 amendment of 2026-11-30, S2. Base: `main` at the landing commit; branch
`feat/1124-port-per-account`. Phases D, E and G start from this phase's tip.

Facts measured by the planner on 2026-12-09:
- Today the port is never stored. Every command reads it back from the `--port` argument recorded in
  `daemon.pid` (`describe::port_from_args` over `pidfile::read_args_in`), and falls back to
  `ralphy_daemon::DEFAULT_PORT` (7257). Callers: `daemon/describe.rs`, `daemon/restart.rs`, `daemon/confirm.rs`,
  `doctor/probe.rs`, `host.rs`; `daemon/first_start.rs` (the `install` verb) hardcodes `DEFAULT_PORT`.
- `daemon.toml` holds only the identity (`identity::Identity { id, name, avatar }`), and `identity::save_to`
  rewrites the whole file, so today a `port` key would be lost on the next `ralphy daemon setup`.
- `ralphyw` (`crates/ralphy-cli/src/bin/ralphyw.rs`) passes only `--log <file> daemon`: once the daemon reads the
  stored port, it needs no change. The WSL update (`update/wsl.rs`) runs `ralphy update` inside WSL, which restarts
  through `restart_if_running` and so through the one owner: no change either.
- `scripts/update-ralphy.ps1` has its own `Get-PortFromArgv` with the 7257 fallback: it is PowerShell and cannot
  call the Rust function, so it repeats the rule (one rule, two languages; Stage 4).

Decisions taken in planning (the issue does not settle them):
- **The owner** is `crates/ralphy-cli/src/daemon/locate.rs`, `daemon_port(store)`: the `--port` recorded in
  `daemon.pid` (the running daemon's real port), else the stored `port`, else 7257.
- **A second `install` on an upgraded store** keeps the port of this account's running daemon when no port is
  stored, so an existing user stays on 7257 instead of moving to the first free port.
- **A stored port that is taken stops the start**, checked in the CLI before `ralphy_daemon::run` (a bind probe on
  the address the daemon will bind). The daemon crate's `serve.rs` (447 lines) does not change. The ADR-0067
  socket-only fallback (`tcp_bind_failure_is_fatal`) stays as it is for a port that was not stored.
- **The holder is named** through `GET /api/peer/hello` on the taken port (short timeout): its `name` and
  `daemon_id` when it answers, else "another program".

Gate warning carried here: `scripts/update-ralphy.ps1` has 712 lines, over 500. AGENTS.md caps Rust, TypeScript,
HTML and `.mjs` only, so a PowerShell script needs no split. Stage 4 changes one function in place.

Out of scope: the network bind and the shared-host posture (phase D), the neighbor search (phase E), the Windows
peer (phase G), IPv6, the live check (#1131, a human).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C2.1, C2.3 (a `daemon.toml` with a bad `port` value fails with the file path, as a bad identity does)
- failure modes: C2.7, C2.8, C3.4
- idempotency / retry: C3.1, C3.2 (a second `install` keeps the port)
- authorization: existing: `daemon.toml` is written owner-only (`owner_only::write_owner_only`); `/api/peer/hello`
  keeps its guard, and a guarded holder is named as "another program"
- concurrency / ordering: not in scope — two `install` runs of two accounts at the same second can choose the same
  free port; the second daemon then fails with C2.7's message and `install` again picks another (ADR S2 accepts this)
- data lifecycle: C2.1, C2.2 (`port` survives `setup`); `ralphy uninstall` already removes `daemon.toml`
- external-dependency failure: C2.8 (a holder that does not answer the hello)
- state transitions: C2.6 (`--port` wins), C3.2 (upgrade keeps the running port)
- observability: C3.6 (`describe` reports the port); `install` prints the chosen port (C3.5)

## One-way doors
- **`daemon.toml` gains a top-level `port` key** — shape: `port = 7258` (integer), next to `id`, `name`, `avatar`,
  in the same file. Rejected: a second file (`daemon-listen.toml`) — the ADR and the issue name `daemon.toml`, and
  `ralphy uninstall` and the update script already know that one file.
- **`ralphy_daemon::PORT_RANGE`** — shape: `pub const PORT_RANGE: RangeInclusive<u16> = DEFAULT_PORT..=LAST_PORT`
  with `pub const LAST_PORT: u16 = 7266` in `crates/ralphy-daemon/src/lib.rs`. Phases D and E read it. Rejected: a
  constant in `ralphy-cli` — the daemon's neighbor search (phase E) needs the same range.
- **`--port` becomes optional** — shape: `Option<u16>` with no clap default; the help text names the stored port and
  7257. Rejected: keeping the clap default 7257 — a default cannot be told apart from a typed `--port 7257`, so the
  flag could never lose to the file.

## Global conventions
- Stage gates: `cargo run -q -p xtask -- gate --fast` (every lint row, the UI suite, the daemon's source pins),
  then the whole test suite of each crate the stage changes (`cargo nextest run -p <crate> --locked`), which is
  also the proof run of its checks (the verify script greps each check's test name in that output).
- Final gates: `cargo run -q -p xtask -- gate --fast`, then the Windows suite `cargo nextest run --workspace --locked`
  and `cargo test --doc --workspace --locked`, then `cargo run -q -p xtask -- changelog --check` (AGENTS.md: the
  local run is the only Windows test before a merge; a pull request runs the Linux suite in CI).
- Known traps (each one cost a re-run before):
  - Size caps: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines; a `.rs` or `.ts` line at most
    100 characters. Near the cap today: `crates/ralphy-daemon/src/serve.rs` (447), `crates/ralphy-daemon/src/auth.rs`
    (448), `crates/ralphy-cli/src/host.rs` (461), `crates/ralphy-daemon/assets/ui/wb-security-dialog.ts` (499).
    New behavior goes into new modules; a file a stage must grow past ~450 lines is split first, in its own
    commit that changes no behavior (ADR-0022), as the stage's `Files:` line says.
  - Complexity: a production function scores at most 10 (`cargo run -q -p xtask -- complexity --check --base main`
    for Rust, oxlint for TypeScript). Split with guard clauses or a table of cases; no new exception line.
  - Rust baseline (AGENTS.md): no `unwrap`/`expect` on a recoverable path, no `let _ =` on a `Result`, errors
    lowercase with `.context()`. A test that sets an env var (`RALPHY_DAEMON_DIR`) is the only test in its file.
  - Every new test is seen red alone: apply one production mutation, see only the new test fail, revert, and
    write `red: <file> <mutation> fails <test>` in the commit body.
  - jscpd fails a pull request on a new duplicated block: one rule becomes one function; two rules that only
    look alike get `// jscpd:ignore-start` / `// jscpd:ignore-end` with the reason.
  - When the `oxfmt` gate step fails, its log's first command without `--check` writes the format. A working
    copy with CRLF under `eol=lf` trips oxfmt: `git rm --cached` + `git checkout` the file.
  - Write scripts and multi-line files with the editor tool, not a Bash heredoc (it mangles `\`).
  - Judge a command by its exit code, never by `| tail`: log to a file and print `$?`.
  - Text a user reads (UI text, log lines, `--help`, error messages, changelog) never cites an ADR or an issue
    number, and uses no tool jargon. Cite the ADR in a `//` comment next to the code.
  - Never stop a process by its name: the person's own daemon runs on this machine on port 7257, and may answer
    on the port range a test probes. A test stops only the child it spawned, through its handle. Never run
    `scripts/update-ralphy.ps1` and never restart the installed daemon.
  - `ralphy daemon install` registers a real autostart: no test and no proof runs it against the real store.
    Tests drive the pure functions and the binary with `RALPHY_DAEMON_DIR` set to a temp dir.
- Invariants: English in every file and commit; plain, literal sentences. Words from `CONTEXT.md` only: a
  **neighbor** is a daemon of another account on the same host and is never called a peer; **shared host** as
  defined there. `ralphy-core` stays vendor-free; the public Rust API of each crate keeps its paths (add, never
  move). The ADR-0040 vendor inventory does not change. The decision record is the ADR-0032 amendment of
  2026-11-30 (S1–S8) in `docs/adr/0032-daemon-mode-supervised-launcher.md`.
- Commit style: one commit per stage, holding the code and its report
  `shared-host-1123-a-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says
  `split first` or `entry first` makes that commit before its stage commit, with the subject the stage names.
  Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution
  rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line per
  new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: `none` — cargo runs from the checkout. The phase tree is a worktree of `main` at the landing commit, so the plan,
  `_verify.py` and the verify scripts are already in it.
- Shared runtime: the tests of Stages 2 and 3 bind `127.0.0.1:0` or a free port they find at run time, never a fixed port of the
  range 7257–7266 (the person's daemon may hold 7257). The `ralphy daemon` children a test spawns each get their own
  temp `RALPHY_DAEMON_DIR` and are stopped through their handle. No browser check runs in this phase.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Shared host 1/7: the port of each account is chosen at install and stored (#1124).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/shared-host-1123-a.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1124-port-per-account` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/shared-host-1123-a-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/shared-host-1123-a-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/shared-host-1123-a-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-shared-host-1123-a-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/shared-host-1123-a_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-cli/src/daemon/locate.rs` | 1, 2 |
| `crates/ralphy-cli/src/daemon/describe.rs` | 1 |
| `crates/ralphy-cli/src/daemon.rs` | 1, 2 |
| `crates/ralphy-cli/src/daemon/first_start.rs` | 1, 3 |
| `crates/ralphy-cli/src/daemon/restart.rs`, `confirm.rs`, `doctor/probe.rs`, `host.rs` | 1 |
| `crates/ralphy-daemon/src/listen.rs`, `identity.rs`, `lib.rs` | 2 |
| `crates/ralphy-cli/tests/verbs/main.rs`, `daemon_port.rs` | 2 |
| `crates/ralphy-cli/src/daemon/first_start/install_port.rs`, `crates/ralphy-cli/tests/verbs/daemon_cli.rs` | 3 |
| `changelog.d/1124.md` | 3 |
| `scripts/update-ralphy.ps1` | 4 |

## End-to-end verification (after final stage)
Manual, for the person (the agent may not touch the installed daemon): after `scripts/update-ralphy.ps1 -Yes`,
`ralphy daemon install` on this computer keeps port 7257 (the running daemon's), writes `port = 7257` into
`~/.ralphy/daemon.toml`, and `scripts/update-ralphy.ps1 -Status` still finds the daemon. Before the tag, the release
workflow on the branch runs the Linux and macOS suites (`gh workflow run release.yml --ref
feat/1124-port-per-account`).

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | One function finds the daemon of this account | standard | standard | sonnet | 4/4 | 711584b2 | green | `shared-host-1123-a-stage-1-report.md` |
| 2 | daemon.toml stores the port and the daemon listens on it | judgment | extended | opus | 9/9 | 76749b89 | green | `shared-host-1123-a-stage-2-report.md` |
| 3 | install chooses and keeps the port | standard | standard | sonnet | 7/7 | 51b69a87 (+004148ce review fix) | green | `shared-host-1123-a-stage-3-report.md` |
| 4 | The update script finds the stored port | standard | standard | sonnet | 4/4 | 01edcbb4 | green; reviewer pass-with-fixes (`reports/shared-host-1123-a_reviewer_001.md`) | `shared-host-1123-a-stage-4-report.md` |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - One function finds the daemon of this account
<!-- STAGE 1: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A refactor over seven call sites in one crate with no behavior change; the only judgment is
keeping each caller's store path.
<!-- STAGE 1: size -->
**Size:** ~33k tokens (`daemon.rs`, `describe.rs`, `restart.rs`, `confirm.rs`, `first_start.rs`, `doctor/probe.rs`,
`host.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1124 (prefactor)
<!-- STAGE 1: scope -->
**Scope:** One function, `locate::daemon_port(store)`, answers which port this account's daemon uses, and every
command that finds the daemon by its port asks it.
**Commit subject:** `refactor(cli): one function finds the port of this account's daemon`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-cli/src/daemon/locate.rs` - new: `pub(crate) fn daemon_port(store: &Path) -> u16` (the recorded
  `--port`, else `DEFAULT_PORT`) and `port_from_args`, moved from `describe.rs` with its two tests renamed as the
  checks say
- `crates/ralphy-cli/src/daemon.rs` - `mod locate;`; the re-export `pub(crate) use describe::port_from_args` becomes
  `pub(crate) use locate::daemon_port`
- `crates/ralphy-cli/src/daemon/describe.rs` - `describe()` asks `locate::daemon_port`; `port_from_args` and its tests
  leave
- `crates/ralphy-cli/src/daemon/restart.rs` - the port comes from `locate::daemon_port`
- `crates/ralphy-cli/src/daemon/confirm.rs` - `confirm_recorded_daemon` asks `locate::daemon_port`
- `crates/ralphy-cli/src/daemon/first_start.rs` - `install()` asks `locate::daemon_port(&store)` instead of
  `DEFAULT_PORT`; its comment about the default port goes
- `crates/ralphy-cli/src/doctor/probe.rs` - asks `crate::daemon::daemon_port`
- `crates/ralphy-cli/src/host.rs` - asks `crate::daemon::daemon_port` (461 lines: the edit replaces one expression and
  adds no line)

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the two `locate` tests of C1.1 and C1.2 first (moved from `describe.rs`, renamed).
2. Create `locate.rs` and move `port_from_args` into it; add `daemon_port`.
3. Point every caller in `Files:` at `daemon_port`; `grep -rn port_from_args crates/` must find only `locate.rs`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(daemon_port_reads_the_recorded_port)'`
  Claim: `daemon_port` returns the recorded `--port` of `daemon.pid`: 7300 for `--port 7300`, 7301 for `--port=7301`
- C1.2 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(daemon_port_defaults_to_7257)'`
  Claim: with no `daemon.pid` in the store, `daemon_port` returns 7257
- C1.3 · Proof: `grep -ln port_from_args <the six callers> (none)`
  Claim: `describe.rs`, `restart.rs`, `confirm.rs`, `doctor/probe.rs`, `host.rs` and `daemon.rs` no longer name
  `port_from_args`
- C1.4 · Proof: `grep -n DEFAULT_PORT crates/ralphy-cli/src/daemon/first_start.rs (none)`
  Claim: `daemon/first_start.rs` no longer names `DEFAULT_PORT`
Verify script: `docs/plans/shared-host-1123-a-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - daemon.toml stores the port and the daemon listens on it
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Changes how every daemon start picks its port and how `daemon.toml` is written; an old identity
file and a file with only a port must both still load, and a taken port must stop the start without a move.
<!-- STAGE 2: size -->
**Size:** ~36k tokens (`identity.rs`, `lib.rs`, `daemon.rs`, `locate.rs`, `owner_only.rs`, `verbs/support.rs`,
`verbs/daemon_cli.rs`, `host/probe.rs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1124
<!-- STAGE 2: scope -->
**Scope:** `daemon.toml` stores `port`, `ralphy daemon` with no `--port` listens on it, and a stored port that is
taken stops the start with a message that names its holder.
**Commit subject:** `feat(daemon): the daemon listens on the port stored in daemon.toml`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/listen.rs` - new: `pub fn stored_port(path: &Path) -> Result<Option<u16>>` and `pub fn
  store_port(path: &Path, port: u16) -> Result<()>`; they edit the `port` key of `daemon.toml` through a `toml::Table`
  and keep every other key; owner-only write. Inline `#[cfg(test)] mod tests`
- `crates/ralphy-daemon/src/lib.rs` - `pub mod listen;`, `pub const LAST_PORT: u16 = 7266;`, `pub const PORT_RANGE:
  RangeInclusive<u16> = DEFAULT_PORT..=LAST_PORT;` and its test
- `crates/ralphy-daemon/src/identity.rs` - `save_to` keeps the keys it does not own (`port`, later `bind`);
  `load_from` returns `Ok(None)` for a file with no `id` key
- `crates/ralphy-cli/src/daemon.rs` - `--port` becomes `Option<u16>`; `run()` resolves flag, then stored, then
  `DEFAULT_PORT`; a stored port is probed before `ralphy_daemon::run`; `status` and `setup` get the resolved port
- `crates/ralphy-cli/src/daemon/locate.rs` - `daemon_port`: recorded `--port`, else `listen::stored_port`, else 7257;
  `taken_port_error(port, holder)` builds the message; `holder_of(port)` reads `/api/peer/hello`
- `crates/ralphy-cli/src/cli/tests/daemon_cmd.rs` - the parse tests follow `--port` becoming optional
- `crates/ralphy-cli/tests/verbs/daemon_port.rs` - new: the two-daemon test and the taken-port tests, spawning the
  real `ralphy daemon` with temp stores
- `crates/ralphy-cli/tests/verbs/main.rs` - `mod daemon_port;`

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the tests of C2.1–C2.4 and C2.8 (unit) and of C2.5–C2.7 and C2.9 (`verbs/daemon_port.rs`) first. The verbs
   tests find a free port by binding `127.0.0.1:0`, write it into the child's `daemon.toml`, start `ralphy daemon`
   with `RALPHY_DAEMON_DIR`, poll `GET /api/session` up to 20 s, and kill the child through its handle in every path
   (a guard struct with `Drop`).
2. Add `listen.rs` and the constants; make `identity::save_to` merge into the existing table and `identity::load_from`
   read a file without `id` as no identity.
3. Make `--port` optional and resolve it in `run()`; probe a stored port with `std::net::TcpListener::bind` on the
   bind address and drop it; on `AddrInUse` return `taken_port_error`. The message, one line: `port <N> stored in
   <file> is taken by <holder>; run \`ralphy daemon install\` to choose a free port`.
4. Extend `daemon_port` with the stored port.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(store_port_keeps_the_identity_keys)'`
  Claim: `store_port(7261)` then `stored_port` reads 7261, and the `id`, `name` and `avatar` keys of the file are
  unchanged
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(baptize_keeps_the_stored_port)'`
  Claim: `identity::baptize` on a file that holds `port = 7261` keeps `port = 7261`
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_daemon_toml_with_only_a_port_has_no_identity)'`
  Claim: `identity::load_from` on a file with only `port = 7261` returns `Ok(None)`
- C2.4 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(daemon_port_reads_the_stored_port)'`
  Claim: with no `daemon.pid` and `port = 7262` stored, `daemon_port` returns 7262
- C2.5 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(two_daemons_listen_on_their_stored_ports)'`
  Claim: two `ralphy daemon` processes with two temp stores and two stored ports both answer `GET /api/session` with
  200, each on its own stored port
- C2.6 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(the_port_flag_wins_over_the_stored_port)'`
  Claim: `ralphy daemon --port <P2>` with `port = <P1>` stored answers on P2 and not on P1
- C2.7 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(a_taken_stored_port_stops_the_daemon)'`
  Claim: with the stored port held by a plain `TcpListener`, `ralphy daemon` exits non-zero within 20 s, its stderr
  names the port and `ralphy daemon install`, and the store has no `daemon.pid`
- C2.8 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_port_range_is_7257_to_7266)'`
  Claim: `PORT_RANGE` is 7257 to 7266, ten ports
- C2.9 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(a_taken_stored_port_names_the_daemon_that_holds_it)'`
  Claim: with the stored port held by another `ralphy daemon` named `holder-b`, the stderr contains `holder-b`
Verify script: `docs/plans/shared-host-1123-a-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - install chooses and keeps the port
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** One pure choice with four cases and its call in `install`; the upgrade case (keep the running
port) is the one decision, and it is fixed in Context.
<!-- STAGE 3: size -->
**Size:** ~17k tokens (`first_start.rs`, `locate.rs`, `listen.rs`, `describe.rs`, `verbs/daemon_cli.rs`,
`changelog.d/README.md`)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1124
<!-- STAGE 3: scope -->
**Scope:** `ralphy daemon install` keeps a stored port, else the running daemon's port, else takes the first port of
7257–7266 where nothing answers, stores it, and fails with a reason when the range is full.
**Commit subject:** `feat(daemon): install chooses a free port once and keeps it`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-cli/src/daemon/first_start/install_port.rs` - new (a child module of `first_start`):
  `choose_port(stored, running, answers: impl Fn(u16) -> bool) -> Result<u16>` (pure) and `settle_port(store, answers)
  -> Result<u16>` (reads, chooses, stores); unit tests inline. `answers` in production is a TCP connect to
  `127.0.0.1:<port>` with a 300 ms timeout
- `crates/ralphy-cli/src/daemon/first_start.rs` - `mod install_port;`; `install()` calls `settle_port` before the
  registration, starts and waits on that port, and prints `port: <N>`
- `crates/ralphy-cli/tests/verbs/daemon_cli.rs` - new test: `describe` reports the stored port
- `changelog.d/1124.md` - new: `kind: feature`; one line: each account on one computer gets its own daemon port,
  chosen once at install

<!-- STAGE 3: order -->
**Order of operations:**
1. Write the tests of C3.1–C3.6 first.
2. Write `first_start/install_port.rs`; the running daemon's port is `locate::daemon_port(store)` when
   `describe::answers(store, port)` is true.
3. Call `settle_port` from `install()`; keep `AfterRegistration` as it is.
4. Write the changelog fragment.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(choose_port_keeps_the_stored_port)'`
  Claim: `choose_port` with `stored = Some(7262)` returns 7262 while 7257 is free
- C3.2 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(choose_port_keeps_the_running_daemons_port)'`
  Claim: `choose_port` with no stored port and the account's daemon running on 7257 returns 7257
- C3.3 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(choose_port_takes_the_first_free_port_of_the_range)'`
  Claim: `choose_port` with no stored port, nothing running, and 7257 and 7258 answering returns 7259
- C3.4 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(choose_port_fails_when_the_range_is_full)'`
  Claim: `choose_port` with all ten ports answering fails, and the error names 7257 and 7266
- C3.5 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(settle_port_writes_the_port_into_daemon_toml)'`
  Claim: `settle_port` on an empty temp store with 7257 answering writes `port = 7258` into its `daemon.toml`
- C3.6 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(describe_reports_the_stored_port)'`
  Claim: `ralphy daemon describe` on a store with `port = 7263` and no daemon prints `"port":7263`
- C3.7 · Proof: `changelog.d/1124.md + cargo run -q -p xtask -- changelog --check`
  Claim: `changelog.d/1124.md` exists with a `kind:` and the changelog check passes
Verify script: `docs/plans/shared-host-1123-a-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The update script finds the stored port
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** One PowerShell function in a 712-line script; the risk is the script's other callers of the old
function, found by grep.
<!-- STAGE 4: size -->
**Size:** ~12k tokens (`scripts/update-ralphy.ps1`)
**Depends on:** Stage 2
<!-- STAGE 4: items -->
**Items:** #1124
<!-- STAGE 4: scope -->
**Scope:** `scripts/update-ralphy.ps1` finds the daemon on the port stored in `daemon.toml` when the recorded
arguments carry no `--port`.
**Commit subject:** `feat(scripts): the update script finds the daemon on its stored port`

<!-- STAGE 4: files -->
**Files:**
- `scripts/update-ralphy.ps1` - `Get-PortFromArgv` becomes `Get-DaemonPort -Argv <string[]> -StoreDir <string>`: the
  `--port` in the arguments, else `port = <N>` read from `<StoreDir>/daemon.toml` (regex `^\s*port\s*=\s*(\d+)`), else
  7257. It calls no other function of the script. Every caller follows

<!-- STAGE 4: order -->
**Order of operations:**
1. Run the proof helper (`python docs/plans/shared-host-1123-a-ps-port.py recorded`) and see it fail (no
   `Get-DaemonPort`).
2. Rename and extend the function; update its callers (`grep -n Get-PortFromArgv scripts/update-ralphy.ps1` finds none
   after).

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `python docs/plans/shared-host-1123-a-ps-port.py recorded`
  Claim: `Get-DaemonPort -Argv daemon,--port,7300` returns 7300
- C4.2 · Proof: `python docs/plans/shared-host-1123-a-ps-port.py stored`
  Claim: `Get-DaemonPort` with no `--port` and `port = 7261` in the store's `daemon.toml` returns 7261
- C4.3 · Proof: `python docs/plans/shared-host-1123-a-ps-port.py default`
  Claim: `Get-DaemonPort` with no `--port` and no `daemon.toml` returns 7257
- C4.4 · Proof: `grep -n Get-PortFromArgv scripts/update-ralphy.ps1 (none)`
  Claim: `scripts/update-ralphy.ps1` no longer names `Get-PortFromArgv`
Verify script: `docs/plans/shared-host-1123-a-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none
<!-- END STAGE 4 -->
---
