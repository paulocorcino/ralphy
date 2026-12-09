# Shared host 4/7: install gives a shared host a network bind and a required login (#1127) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/shared-host-1123-d.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/shared-host-1123-d-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/shared-host-1123-d.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/shared-host-1123-d.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/shared-host-1123-d-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/shared-host-1123-d/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/shared-host-1123-d.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/shared-host-1123-d.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close shared-host-1123-d with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # auth posture + network bind + daemon.toml contract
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
`chore(plans): land shared-host-1123-d staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase D of program `shared-host-1123` (epic #1123), issue #1127: `ralphy daemon install` sees a **shared
host** and gives the daemon the shared posture: `bind = "0.0.0.0"` next to the port, and a required login. A daemon
with `require-login` and no TOTP seed does not start. Decisions: ADR-0032 amendment of 2026-11-30, S1, S3 and S4,
and the ADR-0072 amendment of the same day (D1). Base: phase A's tip; branch `feat/1127-shared-posture`. Its pull
request is opened on A's branch and retargeted to `main` after A merges.

Facts measured by the planner on 2026-12-09:
- After phase A: `crates/ralphy-daemon/src/listen.rs` stores `port` in `daemon.toml`; `ralphy_daemon::PORT_RANGE`
  is 7257–7266; `crates/ralphy-cli/src/daemon/first_start/install_port.rs` has `settle_port`; `locate::daemon_port` is the
  one owner of this account's port; `--port` is optional and resolved flag > stored > 7257 in `daemon.rs` `run()`.
- `--bind` is `std::net::IpAddr` with the clap default `127.0.0.1` (`crates/ralphy-cli/src/daemon.rs`).
- The require-login marker: `auth::require_login_path_in`, `require_login_enabled_in`, `set_require_login_in`
  (`crates/ralphy-daemon/src/auth/policy.rs`). The seed: `totp::seed_path_in` / `totp::load_seed_from`.
- A network bind with no access token already refuses to start (`AuthPolicy::for_bind`, naming
  `ralphy daemon setup`), and `ralphy daemon setup` mints the token and arms the seed.
- Today `compute_policy_with` lets require-login with no seed fall through to the open loopback policy ("fails
  open"), and `security_totp_revoke_route` deletes the seed while the marker stays.
- No code counts the person accounts of the system today.

Decisions taken in planning (the issue does not settle them):
- **The start refusal is a boot check in the CLI** (`daemon.rs` `run()`, before `ralphy_daemon::run`): marker on and
  no seed → `bail!`. It is not in `compute_policy_with`, which also runs after a TOTP revoke on a running daemon; a
  revoke keeps today's behavior until the next start, which then refuses and names `ralphy daemon setup`.
- **`install` on a shared host with no seed** writes the settings and registers the autostart, does not start the
  daemon, and says: run `ralphy daemon setup`, then `ralphy daemon install` again. The second `install` keeps the
  port (phase A) and starts it.
- **"Another daemon answers"** means a port of `PORT_RANGE` other than this account's own (`locate::daemon_port`)
  answers `GET /api/session` with JSON that has an `authed` field (that route is public on every policy). **Inside
  WSL** (`WSL_DISTRO_NAME` set) this signal is not used: with mirrored networking WSL sees the Windows daemon of the
  same person on 127.0.0.1, which is not a neighbor; inside WSL only the person accounts decide.
- **Person accounts:** Linux, `/etc/passwd` lines with a UID of 1000 or more, not 65534, and a shell that does not
  end in `nologin` or `false`; macOS, `dscl . -list /Users UniqueID` lines with a UID of 501 or more and a name
  that does not start with `_`; Windows, the subkeys of `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList`
  that start with `S-1-5-21-`. More than one is a shared host.
- **A failed count** (no `/etc/passwd`, `dscl` missing, registry error) counts as one account and is logged; the
  daemon signal still applies.

Out of scope: a daemon that already runs without a login when a neighbor appears (phase F); IPv6.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C1.1–C1.3 (each parser skips system accounts)
- failure modes: C1.8 (start refused), C1.7 (install does not start without a seed); a failed count is one account
- idempotency / retry: C1.5 (a second shared `install` rewrites the same values; the marker write is idempotent)
- authorization: C1.5, C1.8; existing: `AuthPolicy::for_bind` refuses a network bind with no token
- concurrency / ordering: not in scope — `install` is run by one person in one terminal
- data lifecycle: the shared answer is computed at each `install` and never stored (S1); `bind` is stored (C1.9)
- external-dependency failure: C1.11 (inside WSL), and a failed count (Context)
- state transitions: C1.6 (single-user install changes nothing), C1.9 (`--bind` wins over the stored bind)
- observability: C1.10 (one line names port, address and login)

## One-way doors
- **`daemon.toml` gains `bind`** — shape: `bind = "0.0.0.0"` (string, an IP address), written only on a shared host.
  Rejected: storing a "shared" flag and deriving the bind — S1 says the shared answer is computed, not stored, and a
  person can edit `bind` by hand to their LAN address.
- **Start refusal in the CLI** — shape: `ralphy daemon` exits non-zero before binding when `daemon-require-login`
  exists and no seed does. Rejected: refusing in `compute_policy_with` — it also runs on a TOTP revoke, so the
  running daemon would stop serving its own operator in the middle of work.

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
  - Platform code: the account count has one branch per OS (`cfg(target_os = "linux")`, `"macos"`, `windows`).
    Each branch only reads raw text or names and hands them to a pure parser that is compiled and tested on every
    OS. Windows reads the registry through `windows-sys` (`Win32_System_Registry` is already a feature of
    `ralphy-cli`); no new dependency. The Linux and macOS branches are checked before the tag by a manual run of
    the release workflow (AGENTS.md).
- Invariants: English in every file and commit; plain, literal sentences. Words from `CONTEXT.md` only: a
  **neighbor** is a daemon of another account on the same host and is never called a peer; **shared host** as
  defined there. `ralphy-core` stays vendor-free; the public Rust API of each crate keeps its paths (add, never
  move). The ADR-0040 vendor inventory does not change. The decision record is the ADR-0032 amendment of
  2026-11-30 (S1–S8) in `docs/adr/0032-daemon-mode-supervised-launcher.md`.
- Commit style: one commit per stage, holding the code and its report
  `shared-host-1123-d-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says
  `split first` or `entry first` makes that commit before its stage commit, with the subject the stage names.
  Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution
  rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line per
  new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: `none` — cargo runs from the checkout. The phase tree is a worktree made from phase A's tip (`feat/1124-port-per-account`).
- Shared runtime: the tests drive the pure functions with injected facts and the binary with a temp `RALPHY_DAEMON_DIR`; the one
  binary test that starts `ralphy daemon` expects it to refuse before it binds. No fixed port, no browser check.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Shared host 4/7: install gives a shared host a network bind and a required login (#1127).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/shared-host-1123-d.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1127-shared-posture` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/shared-host-1123-d-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/shared-host-1123-d-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/shared-host-1123-d-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-shared-host-1123-d-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/shared-host-1123-d_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-cli/src/daemon/shared_host.rs`, `shared_host/tests.rs` | 1 |
| `crates/ralphy-cli/src/daemon/first_start/install_port.rs`, `first_start.rs`, `daemon.rs`, `locate.rs` | 1 |
| `crates/ralphy-daemon/src/listen.rs` | 1 |
| `crates/ralphy-cli/tests/verbs/daemon_posture.rs`, `crates/ralphy-cli/tests/verbs/main.rs` | 1 |
| `changelog.d/1127.md` | 1 |

## End-to-end verification (after final stage)
Manual, for the person: before the tag, the release workflow on the branch runs the Linux and macOS suites
(`gh workflow run release.yml --ref feat/1127-shared-posture`): the `cfg` branches of the account count are only
compiled there. On this Windows computer (one person profile, no neighbor), `ralphy daemon install` keeps loopback
and the open policy. The shared case is checked live in #1131.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Shared-host posture at install and the start gate | critical | extended | opus | 12/12 | d793ae51 (+a7808dc3 review fix, +fbc48c38 the person's decision) | green; reviewer pass-with-fixes (`reports/shared-host-1123-d_reviewer_001.md`, `_002.md`) | `shared-host-1123-d-stage-1-report.md` |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Shared-host posture at install and the start gate
<!-- STAGE 1: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Security posture: decides when a daemon binds the network and when it refuses to start; platform
code on three OSes; a wrong answer either locks a person out or opens a daemon to the network.
<!-- STAGE 1: size -->
**Size:** ~42k tokens (`first_start.rs`, `first_start/install_port.rs`, `locate.rs`, `daemon.rs`, `listen.rs`,
`auth/policy.rs`, `totp.rs`, `register.rs`, `tests/network_bind_gate.rs`, `verbs/daemon_port.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1127
<!-- STAGE 1: scope -->
**Scope:** `install` on a shared host stores `bind = "0.0.0.0"` and turns on the required login; a daemon with that
marker and no authenticator does not start; the daemon binds the stored address unless `--bind` is given.
**Commit subject:** `feat(daemon): install gives a shared host a network bind and a required login`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-cli/src/daemon/shared_host.rs` - new: `HostFacts { neighbor_answers: bool, person_accounts: usize }`,
  `is_shared(&HostFacts) -> bool`, the pure parsers `person_accounts_in_passwd(&str)`,
  `person_accounts_in_dscl(&str)`, `person_profiles(profiles: &[(String, String)], hidden: &[(String, u32)])` (a profile hidden from the
  sign-in screen is not a person; the person's decision of 2026-12-09), the per-OS readers, and
  `neighbor_answers(own_port, inside_wsl, answers_session)`
- `crates/ralphy-cli/src/daemon/shared_host/tests.rs` - new: the parser and decision tests
- `crates/ralphy-cli/src/daemon/first_start/install_port.rs` - `settle_posture(store, facts, start)` after
  `settle_port`: on a shared host stores the bind and sets the marker; returns whether to start and the one summary
  line
- `crates/ralphy-cli/src/daemon/first_start.rs` - `install()` gathers `HostFacts` and calls `settle_posture`; skips
  the start and prints the next steps when it says so
- `crates/ralphy-cli/src/daemon.rs` - `mod shared_host;`; `--bind` becomes `Option<IpAddr>`, resolved flag > stored >
  `127.0.0.1`; the boot check (marker on, no seed: refuse)
- `crates/ralphy-cli/src/daemon/locate.rs` - `daemon_bind(store)` beside `daemon_port`, if `run()` needs it
- `crates/ralphy-daemon/src/listen.rs` - `stored_bind(path) -> Result<Option<IpAddr>>` and `store_bind(path, IpAddr)`,
  same table rule as the port
- `crates/ralphy-cli/src/cli/tests/daemon_cmd.rs` - the parse tests follow `--bind` becoming optional
- `crates/ralphy-cli/tests/verbs/daemon_posture.rs` - new: the binary test of C1.8
- `crates/ralphy-cli/tests/verbs/main.rs` - `mod daemon_posture;`
- `changelog.d/1127.md` - new: `kind: security`; one line: on a computer shared by several people, install opens the
  daemon to the network and requires a sign-in

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.11 first; `settle_posture` and the install path take the facts and a start closure, so
   no test counts real accounts or starts a real daemon (the autostart platform injection in
   `ralphy_daemon::autostart` is the prior art).
2. Write `shared_host.rs` (parsers, readers, decision) and the `listen` bind functions.
3. Wire `settle_posture` into `install()`; the summary line: `port <N>, address <bind>, login required` on a shared
   host, `port <N>, address 127.0.0.1` otherwise. The next-steps line names `ralphy daemon setup`.
4. Make `--bind` optional and add the boot check in `run()`; the message: `this daemon requires a login, but no
   authenticator is set up: run \`ralphy daemon setup\``.
5. Write the changelog fragment.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(person_accounts_in_passwd_counts_login_shells_from_uid_1000)'`
  Claim: `person_accounts_in_passwd` over UIDs 1000 (bash), 1001 (zsh), 999, 65534 and 1002 (`/usr/sbin/nologin`)
  returns 2
- C1.2 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(person_accounts_in_dscl_counts_uids_from_501)'`
  Claim: `person_accounts_in_dscl` over `alice 501`, `bob 502`, `_www 70`, `nobody -2` returns 2
- C1.3 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(person_profiles_count_only_local_user_sids)'`
  Claim: `person_profiles` over `S-1-5-18`, `S-1-5-19`, `S-1-5-21-1-2-3-1001`, `S-1-5-21-1-2-3-1002` returns 2
- C1.4 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(a_host_is_shared_with_a_neighbor_or_a_second_person_account)'`
  Claim: `is_shared` is false for (no neighbor, 1 account) and true for (neighbor, 1) and (no neighbor, 2): a table of
  3 cases
- C1.5 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(a_shared_install_binds_the_network_and_requires_a_login)'`
  Claim: `settle_posture` with shared facts on a temp store writes `bind = "0.0.0.0"` and creates
  `daemon-require-login`
- C1.6 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(a_single_user_install_keeps_loopback_and_the_open_login)'`
  Claim: `settle_posture` with single-user facts writes no `bind` and no marker
- C1.7 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(a_shared_install_without_an_authenticator_does_not_start)'`
  Claim: on a shared host with no seed, the install path does not call its start closure and its output names `ralphy
  daemon setup`
- C1.8 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(require_login_without_an_authenticator_refuses_to_start)'`
  Claim: `ralphy daemon` on a store with `daemon-require-login` and no seed exits non-zero within 20 s, its stderr
  names `ralphy daemon setup`, and no `daemon.pid` is written
- C1.9 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(the_bind_flag_wins_over_the_stored_bind)'`
  Claim: the resolved bind is the `--bind` value when given, else the stored `0.0.0.0`, else `127.0.0.1`
- C1.10 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(install_reports_port_address_and_login_in_one_line)'`
  Claim: the shared summary line is `port 7258, address 0.0.0.0, login required`
- C1.11 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(inside_wsl_only_person_accounts_decide)'`
  Claim: `neighbor_answers` with `inside_wsl` true returns false even when a port answers
- C1.12 · Proof: `changelog.d/1127.md + cargo run -q -p xtask -- changelog --check`
  Claim: `changelog.d/1127.md` exists with a `kind:` and the changelog check passes
Verify script: `docs/plans/shared-host-1123-d-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** the release-workflow run for the Linux and macOS branches (End-to-end verification).
<!-- END STAGE 1 -->
---
