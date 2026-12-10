# Shared host 2/7: the cookie names carry the daemon id (#1125) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/shared-host-1123-b.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/shared-host-1123-b-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/shared-host-1123-b.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/shared-host-1123-b.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/shared-host-1123-b-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/shared-host-1123-b/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/shared-host-1123-b.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/shared-host-1123-b.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close shared-host-1123-b with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # auth change + public contract (cookie names)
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
`chore(plans): land shared-host-1123-b staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase B of program `shared-host-1123` (epic #1123), issue #1125: the session cookie becomes
`ralphy_session_<daemon id>` and the device cookie `ralphy_device_<daemon id>`, so two daemons on one host name
keep their own logins. Decision: ADR-0032 amendment of 2026-11-30, S5. Base: `main` at the landing commit; branch
`feat/1125-cookie-names`. No other phase depends on it. Phases C and E edit `routes/api_security/session.rs` and
`routes/guard.rs` on their own branches: the pull request that merges second resolves a small conflict there.

Facts measured by the planner on 2026-12-09:
- Names: `cookie::COOKIE_NAME = "ralphy_session"` (`crates/ralphy-daemon/src/cookie.rs`) and
  `device::COOKIE_NAME = "ralphy_device"` (`device.rs`). Set, read and clear sites: `cookie::set_cookie_value_with`,
  `clear_cookie_value_with`, `from_cookie_header` (via `named_value`); `auth/session.rs` (`live_claims`,
  `cookie_login`, `slide_cookie`); `routes/guard.rs` (`require_auth`, `run_with_slid_cookie`);
  `routes/api_security/session.rs` (`login_submit`, `logout_route`, `session_state_route`);
  `routes/audit_layer.rs` (`DeviceKey::id_in_cookie_header`, `device::set_cookie_value` on `GET /api/session`).
  No peer, tunnel, preview or WS code forwards a `Cookie` header.
- `named_value` strips the exact name and then `=`, so `ralphy_session_<id>=…` never matches the bare name: the
  old cookie is ignored by construction.
- The identity is `Option<Identity>` (`serve::load_identity`), carried in `RouterShared`; `AuthState` and `Audit`
  hold no id today and must get the names at boot.
- The ADE scripts read neither cookie name (`grep ralphy_session crates/ralphy-daemon/assets` finds nothing): they
  are `HttpOnly`. Two browser checks match the device cookie by its bare name:
  `tests/browser/console/wb_console_audit.py` and `tests/browser/security/wb_device_audit.py`.

Decisions taken in planning:
- **A daemon with no identity keeps the bare names.** It has no id to put in a name, a daemon that requires a
  login has an identity (`setup` baptizes first), and the router tests that build with `identity: None` keep their
  hard-coded names (about twenty sites in ten test files stay as they are).
- The names are computed once, at boot, as `cookie::CookieNames`, held by `AuthState` and given to the audit layer; a rename of
  the daemon keeps its id, so the names never change while it runs.

Out of scope: the cookie of one daemon still reaches every port of the same host name (S6 declares it); phase C
adds the warning. Changing the cookie `Path` or `Domain`.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C1.5 (a cookie under the old name is ignored)
- failure modes: C1.4 (a cookie of another daemon is refused, not an error)
- idempotency / retry: existing: the device cookie is minted only when absent (`audit_layer` `MINT_PATH`)
- authorization: C1.3, C1.4
- concurrency / ordering: not in scope — the names are fixed at boot and read-only after
- data lifecycle: C1.6 (logout clears the named cookie); every browser signs in once after the update (changelog)
- external-dependency failure: not in scope — no outside call
- state transitions: C1.7 (no identity keeps the bare names)
- observability: existing: the audit log records the device id, not the cookie name

## One-way doors
- **Cookie names** — shape: `ralphy_session_<ULID>` and `ralphy_device_<ULID>`, the daemon id as `identity::Identity::id`
  prints it (26 Crockford characters). Rejected: the port in the name (`ralphy_session_7258`) — a daemon that moves
  to another port (a new `install`) would sign its operator out, and the name would not say which daemon it was.
- **No migration of the old cookie** — shape: the old name is ignored; each browser signs in once. Rejected:
  reading the old name as a fallback — the old cookie of one daemon would authorize the wrong daemon on a shared
  host, which is the defect S5 closes.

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
  `shared-host-1123-b-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says
  `split first` or `entry first` makes that commit before its stage commit, with the subject the stage names.
  Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution
  rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line per
  new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: `none` — cargo runs from the checkout. The phase tree is a worktree of `main` at the landing commit, so the plan,
  `_verify.py` and the verify scripts are already in it.
- Shared runtime: the tests drive routers through `ServiceExt::oneshot` or bind `127.0.0.1:0`; no fixed port. The two browser checks
  this stage edits are not run by the verify script (they need a browser); the stage runs each once by hand, one at a time.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Shared host 2/7: the cookie names carry the daemon id (#1125).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/shared-host-1123-b.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1125-cookie-names` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/shared-host-1123-b-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/shared-host-1123-b-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/shared-host-1123-b-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-shared-host-1123-b-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/shared-host-1123-b_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/auth.rs`, `auth/boot.rs` | 1 (split first) |
| `crates/ralphy-daemon/src/cookie.rs`, `cookie/tests.rs`, `device.rs`, `auth/session.rs` | 1 |
| `crates/ralphy-daemon/src/routes/guard.rs`, `routes/api_security/session.rs`, `routes/audit_layer.rs` | 1 |
| `crates/ralphy-daemon/src/serve.rs`, `routes.rs` | 1 |
| `crates/ralphy-daemon/tests/cookie_names.rs` | 1 |
| `tests/browser/console/wb_console_audit.py`, `tests/browser/security/wb_device_audit.py` | 1 |
| `changelog.d/1125.md` | 1 |

## End-to-end verification (after final stage)
Manual, for the person: after the update, one browser signed in to two daemons of one host on two ports (for
example the Windows daemon and a second one started by hand with its own `RALPHY_DAEMON_DIR` and `--port`) stays
signed in to both. The two edited browser checks pass:
`python tests/browser/console/wb_console_audit.py` and `python tests/browser/security/wb_device_audit.py`.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Session and device cookies named per daemon | critical | extended | opus | 9/9 | 7515387c (+f3bed589 split, +6a0953c7 review fix) | green; reviewer pass-with-fixes (`reports/shared-host-1123-b_reviewer_001.md`) | `shared-host-1123-b-stage-1-report.md` |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Session and device cookies named per daemon
<!-- STAGE 1: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Authentication: the name every session and device cookie is set, read and cleared under; a wrong
name signs every operator out or lets one daemon's cookie pass another's guard.
<!-- STAGE 1: size -->
**Size:** ~58k tokens (`cookie.rs`, `device.rs`, `auth.rs`, `auth/session.rs`, `routes/guard.rs`,
`routes/api_security/session.rs`, `routes/audit_layer.rs`, `routes.rs`, `serve.rs`, `tests/auth_cookie.rs`); it cannot
split: the names must change at every site in one commit, or a login sets one name and the guard reads another
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1125
<!-- STAGE 1: scope -->
**Scope:** Each daemon with an identity sets, reads and clears `ralphy_session_<id>` and `ralphy_device_<id>`, so two
daemons on one host name keep their own logins and devices.
**Commit subject:** `feat(daemon): the session and device cookies carry the daemon id`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/auth.rs` - split first (448 lines), in its own commit `refactor(daemon): move the boot of
  the auth state into its own module`: `AuthState::boot`, `localhost`, `fixed` and `rebuild` move to `auth/boot.rs`,
  no behavior change; then `AuthState` holds `CookieNames`
- `crates/ralphy-daemon/src/auth/boot.rs` - new (the split): the boot functions; `boot` takes the daemon id
- `crates/ralphy-daemon/src/cookie.rs` - `pub struct CookieNames { session, device }` with
  `CookieNames::for_daemon(id: Option<&str>)`; `from_cookie_header`, `set_cookie_value_with` and
  `clear_cookie_value_with` take the name; `COOKIE_NAME` stays as the bare name
- `crates/ralphy-daemon/src/cookie/tests.rs` - the name helpers' tests take the name
- `crates/ralphy-daemon/src/device.rs` - `id_in_cookie_header` and `set_cookie_value` take the name
- `crates/ralphy-daemon/src/auth/session.rs` - reads the session cookie under the name it is given
- `crates/ralphy-daemon/src/routes/guard.rs` - `require_auth` and `run_with_slid_cookie` use the names of `AuthState`
- `crates/ralphy-daemon/src/routes/api_security/session.rs` - login, logout and the session reply use the names
- `crates/ralphy-daemon/src/routes/audit_layer.rs` - reads and mints the device cookie under its name, which reaches
  the layer through its own state, built in `routes.rs`; `audit.rs` (499 lines) is not edited
- `crates/ralphy-daemon/src/routes.rs` - gives the audit layer the device cookie name from `AuthState`
- `crates/ralphy-daemon/src/serve.rs` - passes the identity's id into the existing `AuthState::boot` call (447 lines:
  no line is added)
- `crates/ralphy-daemon/tests/cookie_names.rs` - new: two routers with two identities and the checks below
- `tests/browser/console/wb_console_audit.py` - finds the device cookie by the prefix `ralphy_device`
- `tests/browser/security/wb_device_audit.py` - finds the device cookie by the prefix `ralphy_device`
- `changelog.d/1125.md` - new: `kind: feature`; one line: daemons of several accounts on one computer keep their own
  sign-in in one browser (each browser signs in once after the update)

<!-- STAGE 1: order -->
**Order of operations:**
1. Split `auth.rs` (its own commit, the subject above); run `cargo nextest run -p ralphy-daemon --locked` green.
2. Write the tests of C1.1–C1.7 first. Two routers, each with its own identity and its own login state (prior art:
   `tests/mux/auth.rs` signs in with the current TOTP code; `tests/network_bind_gate.rs` builds an `AuthState` by
   hand). A test that sets `RALPHY_DAEMON_DIR` is alone in its file.
3. Add `CookieNames`; thread it from `serve` into `AuthState::boot` and into the audit layer's state; change every
   site in `Files:`.
4. Fix the router tests that break only because they built an `AuthState` or `Audit` with a new parameter; a test file
   outside `Files:` changed that way is a consequence, listed in the report.
5. Edit the two browser checks; write the changelog fragment.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_login_sets_the_session_cookie_named_for_the_daemon)'`
  Claim: a login on daemon A sets a cookie named `ralphy_session_<A's id>`
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_device_cookie_is_named_for_the_daemon)'`
  Claim: the first `GET /api/session` on daemon A sets a cookie named `ralphy_device_<A's id>`
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(two_daemons_keep_their_own_logins)'`
  Claim: with both daemons' session cookies in one `Cookie` header, a guarded route answers 200 on A and 200 on B
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_cookie_of_one_daemon_does_not_authorize_the_other)'`
  Claim: A's session cookie (under A's name) sent alone to B gets 401 on a guarded route
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_old_session_cookie_name_is_ignored)'`
  Claim: a valid session value sent as `ralphy_session=<value>` to a daemon with an identity gets 401
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(logout_clears_the_cookie_named_for_the_daemon)'`
  Claim: logout on A answers a `Set-Cookie` for `ralphy_session_<A's id>` with `Max-Age=0`
- C1.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_daemon_without_identity_keeps_the_bare_names)'`
  Claim: `CookieNames::for_daemon(None)` gives `ralphy_session` and `ralphy_device`
- C1.8 · Proof: `grep -rn 'ralphy_session|ralphy_device' crates/ralphy-daemon/assets/ui (none)`
  Claim: no ADE script names a cookie
- C1.9 · Proof: `changelog.d/1125.md + cargo run -q -p xtask -- changelog --check`
  Claim: `changelog.d/1125.md` exists with a `kind:` and the changelog check passes
Verify script: `docs/plans/shared-host-1123-b-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** run the two edited browser checks once, one at a time (End-to-end verification).
<!-- END STAGE 1 -->
---
