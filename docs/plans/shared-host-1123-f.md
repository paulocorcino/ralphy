# Shared host 6/7: an open daemon warns when a neighbor appears (#1130) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/shared-host-1123-f.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/shared-host-1123-f-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/shared-host-1123-f.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/shared-host-1123-f.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/shared-host-1123-f-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/shared-host-1123-f/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/shared-host-1123-f.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/shared-host-1123-f.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close shared-host-1123-f with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # security state reply gains a field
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
`chore(plans): land shared-host-1123-f staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase F of program `shared-host-1123` (epic #1123), issue #1130: a daemon that runs on the open loopback
policy (no login) learns when a **neighbor** appears. It does not lock itself; it writes one warning to its log, and
the ADE shows a bar with a button to the login setup. Decision: ADR-0032 amendment of 2026-11-30, S4 second half.
Base: phase E's tip; branch `feat/1130-neighbor-bar`. Its pull request is opened on E's branch and retargeted to
`main` after E merges.

Facts measured by the planner on 2026-12-09:
- After phase E: `crates/ralphy-daemon/src/neighbors.rs` has `NeighborSearch` (cache 30 s) in `RouterShared`, with a
  seam a test uses to pass its own ports.
- `GET /api/security/state` (`routes/api_security.rs` `security_state_route`, 435 lines; reply built by
  `routes/api_security/store.rs` `security_state_at`) answers `{token_set, password_set, totp_enrolled,
  require_login, remote_images, web_content}`; it is guarded (not on the login allowlist) and takes no state today.
- The open loopback policy is `auth::AuthPolicy::Localhost` (`auth/policy.rs`), the current policy of `AuthState`.
- The login setup is the Security dialog (`wb-security-dialog.ts`, 499 lines: not edited), opened by the event
  `workbench:security-open`. The ADE has two notices built on the uncataloged `.build-notice` class (the update
  notice in `index.html`, `wb-login-notice.part.html` + `wb-login-notice.ts`); the catalog has no bar.
- Warn-once prior art: `shell_env/cache.rs` keeps a `warned` set and logs on the first insert.

Decisions taken in planning:
- **No timer.** The flag is computed when `GET /api/security/state` is read (the ADE reads it at load), from the
  one search of phase E, so a daemon nobody looks at makes no calls. The log warning is written on the first read
  that sees the list go from empty to not empty; a daemon restart may write it once more.
- **The flag** is `neighbor_warning: bool` on `GET /api/security/state`: true only on the open loopback policy with
  a non-empty neighbor list.
- **The bar** is a new catalog component, "Notice bar", which also names the `.build-notice` look the two existing
  notices use, so the bar adds no color or spacing token. The person approves the entry in the pull request review
  (decided 2026-12-09).
- Texts (UI voice): bar "Another account on this computer also uses Ralphy. Turn on the login so that it cannot open
  your consoles."; button "Turn on the login". Log line: "another account of this computer runs a Ralphy daemon;
  this daemon has no login: turn it on in Security".

Out of scope: locking the daemon (S4 rejects it); a list of the neighbors in the ADE.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: not in scope — the flag reads the existing search; no new input
- failure modes: existing: a neighbor that does not answer is not listed (phase E's timeout)
- idempotency / retry: C1.4 (one warning, not one per read)
- authorization: C1.2 (a daemon with a login shows nothing); existing: `/api/security/state` is guarded
- concurrency / ordering: C1.4 (the empty-to-not-empty change is detected once with an atomic swap)
- data lifecycle: not in scope — nothing is stored
- external-dependency failure: existing: phase E's 300 ms timeout per port
- state transitions: C2.3 (the bar goes once the login is on), C1.3 (no neighbor, no flag)
- observability: C1.4 (the log line)

## One-way doors
- **`GET /api/security/state` gains `neighbor_warning: bool`** — shape: always present, `true` only on the open
  loopback policy with a neighbor. Rejected: a new route for the bar — the ADE already types and reads this reply,
  and the flag is part of the security state it describes.

## Global conventions
- Stage gates: `cargo run -q -p xtask -- gate --fast` (every lint row, the UI suite, the daemon's source pins),
  then the whole test suite of each crate the stage changes (`cargo nextest run -p <crate> --locked`) and, for a
  UI change, `node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`; these are also the proof runs.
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
  - ADE markup is bindings only: no HTML comment, and each Alpine attribute is one member read or one call
    (ADR-0073). New code is `.ts`; a type is imported with `import type`. No `any`, no cast escape, no
    `@ts-ignore`. A JSON reply of the daemon is typed through `apiFetch` (`wb-api.ts`).
  - A new `*.test.mjs` runs only when `crates/ralphy-daemon/ui-tests/index.mjs` imports it.
  - UI text follows ADR-0065: common words, no tool jargon, no ADR. A new component gets its entry in
    `docs/DESIGN-SYSTEM.md` before its code, in its own commit (`entry first`); the person approves it in the
    pull request review (decided 2026-12-09), so the run does not pause for it.
- Invariants: English in every file and commit; plain, literal sentences. Words from `CONTEXT.md` only: a
  **neighbor** is a daemon of another account on the same host and is never called a peer; **shared host** as
  defined there. `ralphy-core` stays vendor-free; the public Rust API of each crate keeps its paths (add, never
  move). The ADR-0040 vendor inventory does not change. The decision record is the ADR-0032 amendment of
  2026-11-30 (S1–S8) in `docs/adr/0032-daemon-mode-supervised-launcher.md`.
- Commit style: one commit per stage, holding the code and its report
  `shared-host-1123-f-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says
  `split first` or `entry first` makes that commit before its stage commit, with the subject the stage names.
  Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution
  rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line per
  new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: `none` — cargo and node run from the checkout. The phase tree is a worktree made from phase E's tip (`feat/1128-neighbor-jump`).
- Shared runtime: Stage 1's tests bind `127.0.0.1:0` and pass their own ports to the neighbor search through phase E's seam; no test
  binds the real range. No browser check.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Shared host 6/7: an open daemon warns when a neighbor appears (#1130).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/shared-host-1123-f.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1130-neighbor-bar` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/shared-host-1123-f-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/shared-host-1123-f-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/shared-host-1123-f-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-shared-host-1123-f-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/shared-host-1123-f_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/routes/api_security.rs`, `routes/api_security/store.rs`, `routes.rs` | 1 |
| `crates/ralphy-daemon/src/neighbors.rs` | 1 |
| `crates/ralphy-daemon/tests/neighbor_warning.rs` | 1 |
| `docs/DESIGN-SYSTEM.md` | 2 (entry first) |
| `crates/ralphy-daemon/assets/ui/wb-neighbor-bar.ts`, `wb-neighbor-bar.part.html`, `index.html`, `main.ts`, `wb-api.ts` | 2 |
| `crates/ralphy-daemon/ui-tests/wb-neighbor-bar.test.mjs`, `ui-tests/index.mjs` | 2 |
| `changelog.d/1130.md` | 2 |

## End-to-end verification (after final stage)
Manual, for the person: the look of the bar, approved in the pull request with its design-system entry. The
live case (a daemon left on the open policy shows the bar) is #1131.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The neighbor flag and the one log warning | standard | standard | sonnet | 5/5 | 638b8f18 | green | `shared-host-1123-f-stage-1-report.md` |
| 2 | The neighbor bar in the ADE | standard | standard | sonnet | 5/5 | 242657f5 (+3f68d4ff design-system entry, +f9d532be and 8cb17121 review fixes) | green; reviewer pass-with-fixes (`reports/shared-host-1123-f_reviewer_001.md`) | `shared-host-1123-f-stage-2-report.md` |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The neighbor flag and the one log warning
<!-- STAGE 1: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** One reply field over an existing search and a warn-once transition; the decisions (no timer, the
field name) are fixed in Context.
<!-- STAGE 1: size -->
**Size:** ~20k tokens (`routes/api_security.rs`, `routes/api_security/store.rs`, `routes.rs`, `neighbors.rs`,
`auth/policy.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1130
<!-- STAGE 1: scope -->
**Scope:** `GET /api/security/state` says `neighbor_warning` on an open daemon with a neighbor, and the daemon logs
one warning when its neighbor list first becomes non-empty.
**Commit subject:** `feat(daemon): an open daemon reports a neighbor and logs it once`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/routes/api_security.rs` - `security_state_route` takes the search and the auth state and
  sets the flag (435 lines; the route grows by at most 10 lines: no split)
- `crates/ralphy-daemon/src/routes/api_security/store.rs` - the reply struct gains `neighbor_warning`
- `crates/ralphy-daemon/src/routes.rs` - the route gets its state
- `crates/ralphy-daemon/src/neighbors.rs` - `NeighborWatch` (an `AtomicBool`): `fn noticed(&self, non_empty: bool) ->
  bool` is true only on the first non-empty, and the caller logs then
- `crates/ralphy-daemon/tests/neighbor_warning.rs` - new: the route checks over two test daemons

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.4 first.
2. Add `NeighborWatch`, the field and the route state.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_open_daemon_with_a_neighbor_reports_the_warning)'`
  Claim: on an open loopback daemon A with a neighbor B, `GET /api/security/state` answers `"neighbor_warning":true`
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_daemon_with_a_login_reports_no_neighbor_warning)'`
  Claim: on a daemon whose policy requires a login, with a neighbor, it answers `"neighbor_warning":false`
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_open_daemon_alone_reports_no_neighbor_warning)'`
  Claim: on an open daemon with no neighbor it answers `"neighbor_warning":false`
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_neighbor_warning_is_logged_once)'`
  Claim: `NeighborWatch::noticed` over the reads empty, non-empty, non-empty, empty, non-empty is true once (the
  second read)
- C1.5 · Proof: `grep -n 'hyper|/api/neighbor' crates/ralphy-daemon/src/routes/api_security.rs (none)`
  Claim: `routes/api_security.rs` makes no HTTP call of its own (the one search is phase E's)
Verify script: `docs/plans/shared-host-1123-f-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The neighbor bar in the ADE
<!-- STAGE 2: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A new ADE component from a catalog entry and two existing hooks (the security state, the
`workbench:security-open` event); no daemon change.
<!-- STAGE 2: size -->
**Size:** ~42k tokens (`docs/DESIGN-SYSTEM.md`, `wb-login-notice.ts`, `wb-login-notice.part.html`, `index.html`,
`wb-api.ts`, `main.ts`, `ui-tests/wb-login-notice.test.mjs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1130
<!-- STAGE 2: scope -->
**Scope:** The ADE shows a bar with a button to the login setup while the daemon reports `neighbor_warning`, and hides
it once the login is on.
**Commit subject:** `feat(ade): a bar says when another account uses Ralphy and the login is off`

<!-- STAGE 2: files -->
**Files:**
- `docs/DESIGN-SYSTEM.md` - entry first, in its own commit `docs(design-system): add the notice bar`: a row "Notice
  bar" for the `.build-notice` look (the update notice and the login notice use it) with one `.btn`, and the neighbor
  bar as its third use
- `crates/ralphy-daemon/assets/ui/wb-neighbor-bar.ts` - new: Alpine component `wbNeighborBar`; reads `GET
  /api/security/state` through `apiFetch` at load; `shown()` is `neighbor_warning && !require_login`; `openSetup()`
  dispatches `workbench:security-open`; re-reads on that dialog's close event if one exists
- `crates/ralphy-daemon/assets/ui/wb-neighbor-bar.part.html` - new: the bar markup, bindings only
- `crates/ralphy-daemon/assets/ui/index.html` - includes the part beside `wb-login-notice.part.html`
- `crates/ralphy-daemon/assets/ui/main.ts` - `Alpine.data("wbNeighborBar", wbNeighborBar)`
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - `neighbor_warning: boolean` on the security state reply
- `crates/ralphy-daemon/ui-tests/wb-neighbor-bar.test.mjs` - new: the component tests
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new test file
- `changelog.d/1130.md` - new: `kind: security`; one line: the workbench says when another account on this computer
  uses Ralphy while your login is off

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the design-system entry and commit it alone (the subject above).
2. Write the UI tests of C2.2–C2.4 first (prior art: `ui-tests/wb-login-notice.test.mjs`).
3. Write the component, the part, the include and the registration; write the changelog fragment.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `grep -n 'Notice bar' docs/DESIGN-SYSTEM.md`
  Claim: `docs/DESIGN-SYSTEM.md` has a "Notice bar" entry
- C2.2 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the neighbor bar shows for an open daemon with a neighbor)`
  Claim: with `neighbor_warning: true` and `require_login: false`, `shown()` is true
- C2.3 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the neighbor bar hides once the login is on)`
  Claim: with `neighbor_warning: true` and `require_login: true`, `shown()` is false
- C2.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the neighbor bar button opens the login setup)`
  Claim: `openSetup()` dispatches one `workbench:security-open` event
- C2.5 · Proof: `changelog.d/1130.md + cargo run -q -p xtask -- changelog --check`
  Claim: `changelog.d/1130.md` exists with a `kind:` and the changelog check passes
Verify script: `docs/plans/shared-host-1123-f-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** the look of the bar, approved in the pull request (End-to-end verification).
<!-- END STAGE 2 -->
---
