# Shared host 3/7: a login over plain http on the network declares the risk (#1126) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/shared-host-1123-c.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/shared-host-1123-c-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/shared-host-1123-c.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/shared-host-1123-c.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/shared-host-1123-c-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/shared-host-1123-c/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/shared-host-1123-c.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/shared-host-1123-c.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close shared-host-1123-c with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # auth: the session kind a login gets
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
`chore(plans): land shared-host-1123-c staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase C of program `shared-host-1123` (epic #1123), issue #1126: a login over plain http on the network is a
declared risk. The login page shows one fixed line, and "keep me signed in" is refused there. Decisions: ADR-0032
amendment of 2026-11-30, S6, and the ADR-0072 amendment of the same day (D2). Base: `main` at the landing commit;
branch `feat/1126-plain-http-warning`. No other phase depends on it. Phases B and E edit
`routes/api_security/session.rs`, and phase E edits `wb-login.part.html` and `wb-api.ts`, on their own branches:
the pull request that merges second resolves a small conflict there.

Facts measured by the planner on 2026-12-09:
- `routes/guard.rs` already has `request_may_carry_a_secret(headers)`: https by `X-Forwarded-Proto`, or no
  `Forwarded`/`X-Forwarded-For`/`X-Forwarded-Host`/`X-Real-IP` header and a `Host` that is `localhost` or a loopback
  IP. Its negation is "neither loopback nor https": the one rule this phase uses, not a second copy.
- `routes/api_security/session.rs`: the reply `SessionState { authed, password, policy, avatar }` of
  `GET /api/session`, and `login_submit`, where `kind = if form.remember { Remembered } else { Standard }`.
- The login page is `assets/ui/wb-login.part.html` (32 lines, checkbox `x-model="login.remember"`) and
  `wb-login.ts` (201 lines, `loginBody()` sends `remember=true` only when checked). The page learns the session
  state from `wb-connection-store.ts` `probeSession()`, which dispatches `workbench:auth-read`.
- A request through `ssh -L` arrives with a loopback `Host`, and a dev tunnel with `X-Forwarded-Proto: https`:
  neither shows the line.

The texts (UI voice, ADR-0065), fixed here so the stage does not invent them:
- warning line: "This connection is not encrypted. Anyone on this network can see your password and your
  session. A dev tunnel gives an encrypted connection."
- in place of the checkbox: "Keep me signed in is not offered on a connection that is not encrypted."

Out of scope: TLS made by Ralphy (parked in the ADR's "Not decided"); a warning after login.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C1.2–C1.4 (the flag over the three kinds of request)
- failure modes: C1.5 (a remembered login on plain http gets the standard session, not an error)
- idempotency / retry: not in scope — the flag is computed per request, nothing is stored
- authorization: C1.5, C1.6
- concurrency / ordering: not in scope — no shared state
- data lifecycle: existing: the standard session is 12 hours, 30 idle minutes (`cookie::slide_exp`)
- external-dependency failure: not in scope — no outside call
- state transitions: C1.7 (the page shows the line and sends no `remember`)
- observability: not in scope — the login audit already records the request's forwarded facts (`audit/server.rs`)

## One-way doors
- **`GET /api/session` gains `plain_http: bool`** — shape: `"plain_http": true` when the request is neither loopback
  nor https, else `false`; always present. Rejected: a separate route for the flag — the login page already reads
  this reply before it renders, and a second request would show the page first without the line.

## Global conventions
- Stage gates: `cargo run -q -p xtask -- gate --fast` (every lint row, the UI suite, the daemon's source pins),
  then `cargo nextest run -p ralphy-daemon --locked` and `node --test --test-reporter=spec
  crates/ralphy-daemon/ui-tests`, which are also the proof runs of the checks.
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
  `shared-host-1123-c-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says
  `split first` or `entry first` makes that commit before its stage commit, with the subject the stage names.
  Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution
  rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line per
  new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: `none` — cargo and node run from the checkout; the UI suite needs no `npm install`. The phase tree is a worktree
  of `main` at the landing commit.
- Shared runtime: none — the tests drive the router through `ServiceExt::oneshot`; no port, no browser check.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Shared host 3/7: a login over plain http on the network declares the risk (#1126).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/shared-host-1123-c.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1126-plain-http-warning` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/shared-host-1123-c-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/shared-host-1123-c-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/shared-host-1123-c-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-shared-host-1123-c-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/shared-host-1123-c_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `docs/DESIGN-SYSTEM.md` | 1 (entry first) |
| `crates/ralphy-daemon/src/routes/api_security/session.rs` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-api.ts`, `wb-connection-store.ts`, `wb-login.ts`, `wb-login.part.html` | 1 |
| `crates/ralphy-daemon/ui-tests/wb-login.test.mjs` | 1 |
| `crates/ralphy-daemon/tests/plain_http_login.rs` | 1 |
| `changelog.d/1126.md` | 1 |

## End-to-end verification (after final stage)
Manual, for the person: the warning line and the disabled checkbox look right on a phone and a desktop when the
daemon is opened by the computer's network address (`http://<LAN IP>:<port>`), and are absent on `127.0.0.1` and
through a dev tunnel. The person approves the design-system entry in the pull request.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Plain-http warning line and no remembered session | judgment | extended | opus | 9/9 | 0a8cfc7e (+5217d982) | green; reviewer pass-with-notes (`reports/shared-host-1123-c_reviewer_001.md`) | `shared-host-1123-c-stage-1-report.md` |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Plain-http warning line and no remembered session
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Changes which session kind a login gets on one class of request (authentication), and adds UI text
that must say the risk plainly; the flag must reuse the existing loopback/https rule.
<!-- STAGE 1: size -->
**Size:** ~38k tokens (`docs/DESIGN-SYSTEM.md`, `session.rs`, `guard.rs`, `wb-login.ts`, `wb-login.part.html`,
`wb-api.ts`, `wb-connection-store.ts`, `ui-tests/wb-login.test.mjs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1126
<!-- STAGE 1: scope -->
**Scope:** On a request that is neither loopback nor https, the session reply says `plain_http`, the login page shows
the warning line, and a login that asks to be kept signed in gets the standard session.
**Commit subject:** `feat(daemon): a login over plain http on the network shows the risk`

<!-- STAGE 1: files -->
**Files:**
- `docs/DESIGN-SYSTEM.md` - entry first, in its own commit `docs(design-system): add the plain-http warning line`: a
  catalog row "Plain-http warning line" built from the existing [Status text] look (no new color or spacing token),
  with its text from Context and where it sits (under the code field, above the button)
- `crates/ralphy-daemon/src/routes/api_security/session.rs` - `SessionState` gains `plain_http`, set from
  `!guard::request_may_carry_a_secret(&headers)`; `login_submit` gives `Remembered` only when `form.remember` and not
  plain http
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - `plain_http: boolean` in the `GET /api/session` reply type
- `crates/ralphy-daemon/assets/ui/wb-connection-store.ts` - `workbench:auth-read` carries `plainHttp`
- `crates/ralphy-daemon/assets/ui/wb-login.ts` - `plainHttp` state; `loginBody()` never sends `remember` when it is
  true
- `crates/ralphy-daemon/assets/ui/wb-login.part.html` - the warning line and the text in place of the checkbox, bound
  to `plainHttp`
- `crates/ralphy-daemon/ui-tests/wb-login.test.mjs` - two tests (C1.7, C1.8)
- `crates/ralphy-daemon/tests/plain_http_login.rs` - new: the router checks C1.2–C1.6
- `changelog.d/1126.md` - new: `kind: security`; one line: the sign-in page says when the connection is not encrypted
  and does not keep you signed in there

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the design-system entry and commit it alone (the subject above).
2. Write the tests of C1.2–C1.8 first. A request's `Host` decides loopback: `10.1.1.50:7257` is the network case,
   `127.0.0.1:7257` the loopback case; add `X-Forwarded-Proto: https` for the https case. The session kind shows in
   the `Set-Cookie`: a remembered cookie has a `Max-Age` of 30 days, a standard one has none (read `cookie.rs` to
   confirm before asserting).
3. Add the flag and the downgrade in `session.rs`; type it; carry it to the login component; add the markup.
4. Write the changelog fragment.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `grep -n 'Plain-http warning line' docs/DESIGN-SYSTEM.md`
  Claim: `docs/DESIGN-SYSTEM.md` has a "Plain-http warning line" entry
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_session_reply_flags_plain_http_on_the_network)'`
  Claim: `GET /api/session` with `Host: 10.1.1.50:7257` and no forwarded header answers `"plain_http":true`
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_https_request_is_not_plain_http)'`
  Claim: the same request with `X-Forwarded-Proto: https` answers `"plain_http":false`
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_loopback_request_is_not_plain_http)'`
  Claim: `GET /api/session` with `Host: 127.0.0.1:7257` answers `"plain_http":false`
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_plain_http_login_gets_the_standard_session)'`
  Claim: a login with `remember=true` on `Host: 10.1.1.50:7257` gets a session cookie with no 30-day `Max-Age`
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_loopback_login_keeps_keep_me_signed_in)'`
  Claim: a login with `remember=true` on `Host: 127.0.0.1:7257` gets the 30-day `Max-Age`
- C1.7 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a plain http login sends no remember)`
  Claim: with `plainHttp` true and the box checked, `loginBody()` has no `remember` field
- C1.8 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a loopback login still sends remember)`
  Claim: with `plainHttp` false and the box checked, `loginBody()` has `remember=true`
- C1.9 · Proof: `changelog.d/1126.md + cargo run -q -p xtask -- changelog --check`
  Claim: `changelog.d/1126.md` exists with a `kind:` and the changelog check passes
Verify script: `docs/plans/shared-host-1123-c-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** the look of the line (End-to-end verification).
<!-- END STAGE 1 -->
---
