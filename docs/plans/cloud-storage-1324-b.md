# Cloud storage 2/6: connect Google Drive with the device flow (#1327) - Staged Execution Plan

<!-- scaffolded 2026-12-13 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/cloud-storage-1324-b.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/cloud-storage-1324-b-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/cloud-storage-1324-b.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/cloud-storage-1324-b.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/cloud-storage-1324-b-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/cloud-storage-1324-b/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/cloud-storage-1324-b.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/cloud-storage-1324-b.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close cloud-storage-1324-b with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # auth (OAuth tokens, a D7 secret) + a new outside product + a release workflow
  change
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
`chore(plans): land cloud-storage-1324-b staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase B of program `cloud-storage-1324`, issue #1327 (epic #1324). Decision: ADR-0103 D1, D2, D6, D7, D8 and the
ADR-0072 amendment of 2026-12-12 (D7: the refresh token is a secret Ralphy owns; D9: the provider is a configured
service). Base: the tip of phase A; branch `feat/1327-gdrive-connect`. Phases C and E start from this phase's tip.

Facts read by the planner on 2026-12-13:
- The spike #1325 (closed) proved D14 and taught two things this phase builds in: a device-flow poll that fails on the
  network (one poll died on a TCP timeout) must keep waiting, not fail the connection; on `expired_token` the page must
  offer a new code. With only `drive.file` the consent screen of the unverified app shows no "unverified app" page,
  only missing privacy and terms links (brand verification is #1332, a manual task outside this program).
- The precedents: `ralphy-telegram` (a leaf `ureq` client of an outside product), `crates/ralphy-release/src/fetch/
  tests.rs` (a fake HTTP server on `127.0.0.1:0`), `ralphy_daemon::owner_only::write_owner_only` and `is_owner_only`
  (already called by `ralphy-cli`, `events/config.rs`), `routes/api_quota/peer.rs` and `tests/quota_peer.rs` (a route
  relayed to the peer that holds the request), `routes/api_telegram.rs` (a daemon-wide state joined with each peer's).
- `crates/ralphy-cli/src/daemon.rs` has 448 lines: the builder goes into a new `daemon/cloud.rs`, and `daemon.rs` gains
  at most three lines.

Decisions taken in planning (the issue does not settle them):
- **The client id and secret are embedded at build time** with `option_env!("RALPHY_GDRIVE_CLIENT_ID")` and
  `option_env!("RALPHY_GDRIVE_CLIENT_SECRET")`; the release workflow sets them from repository secrets of the same
  names. ADR-0103 D7 says they are embedded and are not secrets; keeping them out of the source keeps gitleaks green and
  keeps the spike's real `client.json` out of the repo. A build without them (a local `cargo build`, the test suite)
  has no Google Drive: `ralphy-cli` passes `None`, and Settings says the build cannot connect. Rejected: a literal in
  the source — gitleaks flags a Google client secret, and an allow-list entry would be a linter change outside this
  task. The operator adds the two repository secrets before the release (listed for a human).
- **The token file is written through a function the composition root passes**: `GoogleDrive::new(endpoints, client,
  token_path, write_secret: fn(&Path, &[u8]) -> anyhow::Result<()>)`, and `ralphy-cli` passes
  `ralphy_daemon::owner_only::write_owner_only`. Rejected: moving the 445-line owner-only module (Windows ACL FFI) to a
  leaf crate — a large move of `unsafe` code for one caller; a second owner-only writer in the adapter — one rule in
  two places.
- **The token file** is `<store>/cloud-storage/google-drive.json`: `{"version": 1, "refresh_token": "…", "account":
  "<email>", "refreshed_at": "<RFC 3339>"}`. The adapter refreshes when `refreshed_at` is older than 25 days, on the
  daemon's daily call of `status` (ADR-0103 D7: at least once a month).
- **Endpoints are a struct** the adapter takes (`Endpoints::google()` in production); tests pass the fake's
  `http://127.0.0.1:<port>`. Only a loopback base may be `http`; any other must be `https`.
- **Routes:** `GET /api/cloud-storage` (this daemon's state and each peer's, joined as `/api/telegram` does; `?local=1`
  is this daemon only), `POST /api/cloud-storage/connect {"daemon_id"?}` and `POST /api/cloud-storage/disconnect
  {"daemon_id"?}`; a `daemon_id` of a peer relays the request to that peer, so the peer's own daemon runs the flow
  and keeps its own token (D6). The page polls `GET` every 5 s while a code waits.
- **Limits:** every call has a 30 s timeout; a response body is capped at 64 MiB (a vault file may pass 20 MB); every
  JSON answer is read into a typed struct, and a missing field is `BadAnswer`.

Out of scope: the send after each change (C), versions (D), restore (E, F), brand verification (#1332).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.6 (a non-loopback `http` endpoint is refused); C2.6 (a JSON answer without its fields is `BadAnswer`)
- failure modes: C1.2 (a poll that fails on the network keeps waiting); C1.3 (`expired_token` gives `CodeExpired`);
  C2.3 (403 `storageQuotaExceeded` is `QuotaFull`)
- idempotency / retry: C1.3 (a new connect after an expired code gives a new code); C2.4 (a second create reuses the
  folders)
- authorization: C3.4 (the routes need the operator session or the bearer, as `/api/quota` does); the peer relay uses
  the peer token the daemon already holds
- concurrency / ordering: C2.4 (two folders of the same name, made by two daemons, are both read)
- data lifecycle: C1.5 (disconnect revokes and deletes the token file, and deletes nothing in Drive)
- external-dependency failure: C2.5 (a server that does not answer is `Unreachable` after the timeout); C2.7 (a body
  over the cap is `BadAnswer`)
- state transitions: C1.1–C1.4 and C4.1–C4.4 (disconnected → waiting with a code → connected, or code expired)
- observability: C4.3 (the connected account is shown); C1.7 (the token is in no `Debug`, error or reply)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The token file `<store>/cloud-storage/google-drive.json`** — shape in `## Context`; owner-only; read fail-closed
  (an unreadable file is `Disconnected`). Rejected: the OS keychain — not in the security model, and the WSL peer has
  none.
- **The routes `/api/cloud-storage`** — shape: `GET` → `{"local": {"provider": "google-drive"|null, "connection":
  {"state": "disconnected"|"waiting"|"code-expired"|"connected", "user_code"?, "verify_url"?, "expires_at"?,
  "account"?}}, "peers": [{"daemon_id", "name", "connection"|null}]}`; `POST …/connect` and `POST …/disconnect` with
  `{"daemon_id"?}` → the `connection` object. Rejected: a vault verb — the connection is daemon-wide, not a checkout's.
- **The build-time variables `RALPHY_GDRIVE_CLIENT_ID` / `RALPHY_GDRIVE_CLIENT_SECRET`** — read with `option_env!` in
  `ralphy-storage-gdrive`; set in `.github/workflows/release.yml` from repository secrets.
- **The crate `ralphy-storage-gdrive`** — depends on `ralphy-cloud-storage`, `ureq`, `serde`, `serde_json`, `jiff`,
  `anyhow`, `thiserror`; nothing else of Ralphy. No new third-party package (`cargo deny` stays as it is).

## Global conventions
- Stage gates: while working, run only the stage's named proofs (`cargo nextest run -p <crate> --locked -E
  'test(<name>)'`, `node --test crates/ralphy-daemon/ui-tests`). After the commit, the verify script runs ONE `cargo
  run -q -p xtask -- gate --fast` (8–10 min on Windows: every lint row, the UI suite, the daemon's source pins), then
  the nextest suite of each crate the stage changes, which is also the proof run. At integration the parent re-runs
  the proofs (`STAGED_PLAN_PROOFS_ONLY=1`) but not the gate when the stage's gate log at the same commit is green (the
  operator approved this on 2026-12-06); a cherry-picked stage keeps the full gate.
- Final gates: `cargo run -q -p xtask -- gate --fast`, then the Windows suite `cargo nextest run --workspace --locked`
  and `cargo test --doc --workspace --locked`, then `cargo run -q -p xtask -- changelog --check` (AGENTS.md: the local
  run is the only Windows test before a merge; a pull request runs the Linux suite).
- Known traps (each one cost a re-run before):
  - Size caps: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines; a `.rs` or `.ts` line at most 100
    characters. A file a stage grows within ~10% of the cap is split first, in its own commit that changes no behavior
    (ADR-0022; ADE modules by ADR-0073), as the stage's `Files:` line says. New behavior goes into new modules.
  - Complexity: a production function scores at most 10 (`cargo run -q -p xtask -- complexity --check --base main`;
    oxlint for TypeScript). Split with guard clauses or a table of cases; no new exception line.
  - Rust baseline (AGENTS.md): no `unwrap`/`expect` on a recoverable path, no `let _ =` on a `Result`, errors lowercase
    with `.context()`; a closed set is an `enum` matched exhaustively, a TypeScript union with a `never` default. No
    new trait, generic or crate beyond the ones this plan names.
  - Every new test is seen red alone: apply one production mutation, see only the new test fail, revert, and write `red:
    <file> <mutation> fails <test>` in the commit body. Tests live next to the code (`#[cfg(test)]`, a sibling
    `tests.rs`); integration tests in the crate's `tests/`, data in `tests/fixtures/`.
  - Changelog: one fragment per phase, `changelog.d/<issue>.md`, in the phase's last stage; check with `cargo run -q -p
    xtask -- changelog --check`. Never edit `CHANGELOG.md` or `changelog.json`.
  - Line endings: write every file with LF (Python `newline='\n'`); CRLF failed oxfmt and editorconfig before. A working
    copy with CRLF under `eol=lf`: `git rm --cached <f>` then `git checkout <f>`. Write scripts and multi-line files
    with the editor tool, never a Bash heredoc (it mangles `\`). When the `oxfmt` step fails, the first command of its
    log without `--check` writes the format.
  - Judge a command by its exit code, never through `| tail`: log to a file and print `$?`.
  - `gh` in Bash: `unset GH_TOKEN` first (a stale token is in the Bash environment).
  - Processes: never stop a process by its name (`taskkill /IM ralphy.exe` and the like): the operator's own daemon runs
    on this machine. Stop only a PID your own script started, through its handle. Never run
    `scripts/update-ralphy.ps1` and never restart the installed daemon.
  - Never reach Google (or any outside host) from a test or a proof: the Google Drive adapter is tested against a local
    fake HTTP server on `127.0.0.1:0` (precedent: `crates/ralphy-release/src/fetch/tests.rs`). The throwaway spike in
    `.ralphy/spike-1325/` holds a real `client.json`: never read its secret into a file of the repo, a log or a report.
  - Browser checks of the ADE (`tests/browser/<area>/`, rules in docs/TESTING.md → Browser checks) run against a scratch
    daemon: `RALPHY_DAEMON_DIR` set to a fresh temp dir, a port the script finds free at run time (bind
    `127.0.0.1:0`), never 7257. In a phase tree, `unset CARGO_TARGET_DIR` before the first build; then
    `RALPHY_TEST_SKIP_BUILD=1`. Screenshots go to `.ralphy/screenshots/` (gitignored).
  - The daemon does not import `ralphy-core` and runs no git of its own. A browser capability on a checkout is a verb in
    the registry (`crates/ralphy-daemon/src/dispatch/verb.rs`, classified in `vault/access.rs` for a vault verb); a
    daemon-wide capability (Settings → Cloud storage) is a route under `/api/cloud-storage`, as `docs/ARCHITECTURE.md`
    §7 names it. A new route needs a body limit (ADR-0072 D11) and the auth layer every `/api/` route has.
  - ADE code: new code is a `.ts` module, never `.js`; `import type` for a type; the markup holds bindings only (no HTML
    comment; an Alpine attribute is one member read or one call); a daemon reply is typed through `apiFetch` /
    `socketFrame` (`wb-api.ts`), no `any`, no cast; a new `*.test.mjs` runs only when
    `crates/ralphy-daemon/ui-tests/index.mjs` imports it; a new component, color, spacing or icon gets its entry in
    `docs/DESIGN-SYSTEM.md` first and a new icon is Lucide; UI text follows the written voice (ADR-0065 §10). jscpd
    fails a pull request on a new duplicated block.
  - Text a user reads (UI, log lines, `--help`, errors, attention requests, changelog) never cites an ADR or an issue
    number and uses plain, literal English with no tool jargon; cite the ADR in a `//` comment next to the code.
  - Cross-platform: build paths with `std::path`, temp dirs with `tempfile`, spawn programs directly with their
    arguments. Windows is proven here; `cfg(unix)` code is proven by the release workflow before the tag.
  - Subagents read the AGENTS.md of the session start: this list carries the rules that matter here.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Cloud storage**, **Storage provider**,
  **Cloud space**, **Cloud copy**, **Vault**, **Vault id**, **Checkout**, **peer**, **store**; never "backup", "sync" or
  "cloud store"). `ralphy-cloud-storage` is a leaf crate; `ralphy-daemon` and `ralphy-core` depend on no
  `ralphy-storage-*` crate; only `ralphy-cli` (the composition root) links an adapter; no crate but
  `ralphy-storage-gdrive` names a Google URL, scope or OAuth field. The port has no overwrite and no conditional write.
  Only the encrypted `.ralphy.vault` bytes and the label of `meta.json` leave the host. Ralphy never deletes a cloud
  copy on its own except the rotation of 5 and a resolved conflict. The public Rust API of each crate keeps its paths
  (add or re-export, never move). Where the code and ADR-0103 differ, the ADR wins unless this plan records a decision.
- Commit style: one commit per stage, holding the code and its report
  `cloud-storage-1324-b-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says `split
  first` makes that split commit before its stage commit, with the subject `refactor(<crate>): split <file> by
  <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own
  attribution rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line
  per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is made by the parent before Stage 1:
  `git worktree add C:/Dev/ralphy/.claude/worktrees/cloud-storage-1324-b -b feat/1327-gdrive-connect feat/1326-cloud-storage-tracer`;
  the plan and the verify scripts are tracked, so the tree has them.
  Every shell in the tree runs with `CARGO_TARGET_DIR` unset (cargo then builds in
  `<tree>/target`; the verify scripts set it so), so two phases never share a target dir.
  A stage isolated inside the phase gets its own worktree from the phase branch,
  with the same rule.
- Shared runtime: no test binds a fixed port: a fake server or a daemon a test starts binds `127.0.0.1:0`, with its own
  temp `RALPHY_DAEMON_DIR`, and is stopped through its handle. No proof touches `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Cloud storage 2/6: connect Google Drive with the device flow (#1327).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/cloud-storage-1324-b.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1327-gdrive-connect` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/cloud-storage-1324-b-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/cloud-storage-1324-b-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/cloud-storage-1324-b-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-cloud-storage-1324-b-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/cloud-storage-1324-b_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `Cargo.toml` | 1 |
| `Cargo.lock` | 1, 3 |
| `crates/ralphy-storage-gdrive/Cargo.toml` | 1 |
| `crates/ralphy-storage-gdrive/src/lib.rs` | 1, 2 |
| `crates/ralphy-storage-gdrive/src/tests/fake.rs` | 1, 2 |
| `crates/ralphy-storage-gdrive/src/drive.rs` | 2 |
| `crates/ralphy-cli/Cargo.toml` | 3 |
| `crates/ralphy-cli/src/daemon.rs` | 3 |
| `crates/ralphy-cli/src/daemon/cloud.rs` | 3 |
| `crates/ralphy-daemon/src/routes.rs` | 3 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` | 3 |
| `.github/workflows/release.yml` | 3 |
| `docs/BUILDING.md` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` | 4 |
| `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html` | 4 |
| `docs/DESIGN-SYSTEM.md` | 4 |
| `crates/ralphy-daemon/ui-tests/index.mjs` | 4 |
| `changelog.d/1327.md` | 4 |

## End-to-end verification (after final stage)
Manual, for the operator after the merge (not run by the parent): add the two repository secrets; on a build that has
them, Settings → Cloud storage → Connect shows a code and a QR code, the phone authorizes, the account shows; the WSL
peer's card connects the peer with the same account; Disconnect returns to the Connect button and the files stay in
Drive.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The Google Drive adapter: device flow and token file | critical | extended | opus | 8/8 | d2d8d4632 | green | `cloud-storage-1324-b-stage-1-report.md` |
| 2 | The Google Drive adapter: Drive API v3 file verbs | judgment | extended | opus | 7/7 | 0d8ebe276 | green | `cloud-storage-1324-b-stage-2-report.md` |
| 3 | The composition root, the cloud storage routes and the peer relay | critical | extended | opus | 7/7 | be38675d1 | green | `cloud-storage-1324-b-stage-3-report.md` |
| 4 | Settings: Cloud storage, connect with a code and a QR code | standard | extended | opus | 8/8 | 0b34b56f9 | green | `cloud-storage-1324-b-stage-4-report.md` |

Stage 3's agent stalled with a reply-contract fix uncommitted; the parent finished it (golden fixtures of the three
routes and their UI test) inside the stage commit. Final gates at 0b34b56f9: Windows nextest 4671/4673 (two load
flakes outside this phase pass alone), `gate --fast` green but `source-pins` (a load flake in `console_usage`, the
step re-run 269/269), doctests, `changelog --check`, `verify-all` green. Reviewer: pass-with-fixes, must-fix commit
4dc605ef1 (`docs/plans/reports/cloud-storage-1324-b_reviewer_001.md`). Externally blocked: the repository secrets
`RALPHY_GDRIVE_CLIENT_ID` / `RALPHY_GDRIVE_CLIENT_SECRET` (operator) and the manual checks above.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The Google Drive adapter: device flow and token file
<!-- STAGE 1: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** OAuth tokens: a secret Ralphy owns, written owner-only and never shown; the device flow is the
outside contract of the provider.
<!-- STAGE 1: size -->
**Size:** ~25k tokens (`ralphy-telegram/src/client.rs`, `ralphy-release/src/fetch.rs` and its fake server tests, the
port crate, `owner_only.rs` signatures)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1327
<!-- STAGE 1: scope -->
**Scope:** The Google Drive adapter connects with the OAuth device flow, keeps the refresh token owner-only through
the writer it is given, refreshes it, and disconnects.
**Commit subject:** `feat(storage-gdrive): connect Google Drive with the device flow`

<!-- STAGE 1: files -->
**Files:**
- `Cargo.toml` - add `crates/ralphy-storage-gdrive` to `members`
- `Cargo.lock` - the new package
- `crates/ralphy-storage-gdrive/Cargo.toml` - new, by the crate door
- `crates/ralphy-storage-gdrive/src/lib.rs` - new: `GoogleDrive`, `Endpoints`, `Client` (`Client::embedded()` from
  `option_env!`), the `CloudStorage` impl of `connect`, `status`, `disconnect` (the file verbs return `Refused("not
  built yet")` until Stage 2)
- `crates/ralphy-storage-gdrive/src/device.rs` - new: the device code request and one poll (`authorization_pending`,
  `slow_down`, `expired_token`, `access_denied`)
- `crates/ralphy-storage-gdrive/src/token.rs` - new: the token file, the refresh, the revoke
- `crates/ralphy-storage-gdrive/src/http.rs` - new: one `ureq` agent with the timeout, the cap and the https rule
- `crates/ralphy-storage-gdrive/src/tests.rs` - new
- `crates/ralphy-storage-gdrive/src/tests/fake.rs` - new: a fake of the OAuth endpoints and `about` on `127.0.0.1:0`

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.8 first against the fake.
2. `http.rs`, then `device.rs`: `connect` asks for a code and keeps it in memory with its interval; `status` makes one
   poll when the interval has passed; a network error on a poll keeps `Waiting`.
3. `token.rs`: on success read the account from `GET drive/v3/about?fields=user(emailAddress)`, write the file through
   `write_secret`; `status` when connected refreshes when `refreshed_at` is older than 25 days; `disconnect` revokes,
   then deletes the file.
4. `Debug` of every type that holds a token prints no token; every error message is built from the status and the
   `error` field only, never from a body that may echo a token.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(connect_returns_the_code_and_the_page)'`
  Claim: `connect` returns `Waiting` with the fake's user code and verification URL
- C1.2 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(a_poll_that_fails_on_the_network_keeps_waiting)'`
  Claim: a poll that fails on the network keeps `Waiting`; the next poll connects
- C1.3 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(an_expired_code_asks_for_a_new_one)'`
  Claim: `expired_token` gives `CodeExpired`, and a new `connect` gives a new code
- C1.4 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(a_granted_code_connects_and_writes_the_token)'`
  Claim: a granted poll gives `Connected` with the fake account `op@example.com`, and the writer got the token path
- C1.5 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(disconnect_revokes_and_forgets_the_token)'`
  Claim: `disconnect` calls the revoke endpoint, removes the token file, and makes no Drive call
- C1.6 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(only_a_loopback_endpoint_may_be_plain_http)'`
  Claim: `Endpoints` with `http://example.com` is refused; `http://127.0.0.1:<port>` is accepted
- C1.7 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(the_refresh_token_is_never_shown)'`
  Claim: the refresh token of the fake appears in no `Debug` output and no error text of a failed refresh
- C1.8 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(the_token_is_refreshed_once_a_month)'`
  Claim: `status` refreshes a token whose `refreshed_at` is 26 days old, and not one 1 day old
Verify script: `docs/plans/cloud-storage-1324-b-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The Google Drive adapter: Drive API v3 file verbs
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Maps the create-only port onto Drive v3 folders, uploads and errors; the quota and size rules
decide what the operator is told.
<!-- STAGE 2: size -->
**Size:** ~20k tokens (Stage 1's crate, the port crate and its contract module)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1327
<!-- STAGE 2: scope -->
**Scope:** The Google Drive adapter implements `create`, `list`, `get`, `stat` and `delete` on Drive v3 under
`Ralphy/`, and passes the port's contract tests against the fake.
**Commit subject:** `feat(storage-gdrive): the file verbs on Drive API v3`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-storage-gdrive/src/lib.rs` - the file verbs call `drive.rs`
- `crates/ralphy-storage-gdrive/src/drive.rs` - new: find or create the folders of a key, multipart upload up to 5 MB
  and a resumable upload above, `appProperties` for `Meta`, list by prefix, get with `alt=media`, delete; 403
  `storageQuotaExceeded` → `QuotaFull`; `layout.json` before the first create
- `crates/ralphy-storage-gdrive/src/drive/query.rs` - new: the `q` strings, with names quoted
- `crates/ralphy-storage-gdrive/src/tests.rs` - the file verb tests and the contract run
- `crates/ralphy-storage-gdrive/src/tests/fake.rs` - the fake gains the Drive file endpoints (in memory)

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the tests of C2.1–C2.7 first; extend the fake only as far as they need.
2. `drive.rs` and `query.rs`; a folder name that two daemons created twice is read from both folders.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(the_contract_holds_for_google_drive)'`
  Claim: `ralphy_cloud_storage::contract::run_all` passes against the fake Drive
- C2.2 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(a_large_file_uses_the_resumable_upload)'`
  Claim: a create of 6 MB uses the resumable upload and the bytes read back equal
- C2.3 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(a_full_drive_is_quota_full)'`
  Claim: a 403 with reason `storageQuotaExceeded` gives `QuotaFull`
- C2.4 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(folders_are_made_once)'`
  Claim: two creates under one copy make the folders `Ralphy`, `vaults`, `<copy>`, `versions` once each
- C2.5 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(a_silent_server_is_unreachable)'`
  Claim: a fake that accepts and never answers gives `Unreachable` within the test timeout of 1 s
- C2.6 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(an_answer_of_the_wrong_shape_is_refused)'`
  Claim: a `files.list` answer without `files` gives `BadAnswer`
- C2.7 · Proof: `cargo nextest run -p ralphy-storage-gdrive --locked -E 'test(a_body_over_the_cap_is_refused)'`
  Claim: a `get` whose body passes the cap gives `BadAnswer` and reads no more than the cap
Verify script: `docs/plans/cloud-storage-1324-b-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The composition root, the cloud storage routes and the peer relay
<!-- STAGE 3: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Wires an outside product into the daemon through the composition root, adds routes that start an
OAuth flow, relays them to a peer, and changes the release workflow.
<!-- STAGE 3: size -->
**Size:** ~35k tokens (`api_telegram.rs`, `api_quota.rs`, `api_quota/peer.rs`, `tests/quota_peer.rs`, `routes.rs`,
`ralphy-cli/src/daemon.rs`, `release.yml` build job, `docs/BUILDING.md` section)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1327
<!-- STAGE 3: scope -->
**Scope:** `ralphy-cli` gives the daemon the Google Drive adapter when the build has a client, and the daemon serves
connect, state and disconnect for itself and for a peer.
**Commit subject:** `feat(daemon): connect cloud storage from the daemon and its peers`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-cli/Cargo.toml` - `ralphy-storage-gdrive`, `ralphy-cloud-storage`
- `Cargo.lock` - the edges
- `crates/ralphy-cli/src/daemon/cloud.rs` - new: `storage(store) -> Option<Arc<dyn CloudStorage>>` (`None` when the
  build has no client)
- `crates/ralphy-cli/src/daemon.rs` - one `mod cloud;` and the field `cloud_storage: cloud::storage(&store)`
- `crates/ralphy-daemon/src/routes.rs` - `mod api_cloud_storage;` and its `.merge`
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` - new: the three routes of the door, run in `spawn_blocking`,
  body limit 256 bytes, and the daily `status` call (the monthly refresh)
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer.rs` - new: the relay to a peer by `daemon_id`
- `crates/ralphy-daemon/src/routes/api_cloud_storage/tests.rs` - new
- `crates/ralphy-daemon/tests/cloud_storage_peer.rs` - new: a peer relay test, after `tests/quota_peer.rs`
- `.github/workflows/release.yml` - the build step's `env` gets the two variables from `secrets`
- `docs/BUILDING.md` - one paragraph: the two variables, and that a build without them has no Google Drive

<!-- STAGE 3: order -->
**Order of operations:**
1. Write the tests of C3.1–C3.6 first; the daemon tests inject a small test port (a struct in the test module that
   returns a fixed `Waiting` then `Connected`) or `InMemory`.
2. The routes and the relay; the daily `status` call is a task started with the router, with its period a parameter so
   a test runs it at 50 ms.
3. The composition root, the workflow and the docs paragraph.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(without_a_provider_cloud_storage_says_so)'`
  Claim: `GET /api/cloud-storage?local=1` with no port gives `provider` null
- C3.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(connect_then_state_gives_the_account)'`
  Claim: `POST /api/cloud-storage/connect` gives the `waiting` connection with its code, then `GET` gives `connected`
  with the account
- C3.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_peer_connect_runs_on_the_peer)'`
  Claim: a connect with the `daemon_id` of a peer reaches the peer's daemon and not the local port
- C3.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(cloud_storage_routes_need_a_login)'`
  Claim: the routes refuse a request with no session and no bearer (401)
- C3.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_daily_task_keeps_the_token_fresh)'`
  Claim: the daily task calls `status` on the port
- C3.6 · Proof: `grep -nE 'RALPHY_GDRIVE_CLIENT_SECRET: \$\{\{ secrets\.RALPHY_GDRIVE_CLIENT_SECRET' .github/workflows/release.yml (present)`
  Claim: `release.yml` passes `RALPHY_GDRIVE_CLIENT_ID` and `RALPHY_GDRIVE_CLIENT_SECRET` from `secrets`
- C3.7 · Proof: `cargo nextest run -p xtask --locked -E 'test(core_and_adapters_keep_their_dependency_edges)'`
  Claim: the crate rules hold: the CLI links the adapter, the daemon does not
Verify script: `docs/plans/cloud-storage-1324-b-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - Settings: Cloud storage, connect with a code and a QR code
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** A new Settings section with a code, a QR code and a peer card; UI states must match the routes
exactly.
<!-- STAGE 4: size -->
**Size:** ~22k tokens (`wb-settings-dialog.ts`, `wb-settings-dialog.part.html`, `wb-telegram-setup.ts` as the
precedent, `wb-qr.ts`, `ui-tests/index.mjs`, docs/DESIGN-SYSTEM.md index)
**Depends on:** Stage 3
<!-- STAGE 4: items -->
**Items:** #1327
<!-- STAGE 4: scope -->
**Scope:** Settings → Cloud storage connects Google Drive with a short code, a copy-and-open button and a QR code,
shows the account, disconnects, and connects a peer with the same account.
**Commit subject:** `feat(ade): Settings, Cloud storage, connect Google Drive`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` - new Alpine component over `/api/cloud-storage`
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.part.html` - new section (bindings only), if the settings dialog
  includes parts; else the section goes into `wb-settings-dialog.part.html`
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html` - the Cloud storage entry
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.ts` - the section key, only if sections are listed there
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the reply types of the three routes
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs` - new
- `crates/ralphy-daemon/ui-tests/index.mjs` - import it
- `tests/browser/cloud/wb_cloud_storage_1327.py` - new: a scratch daemon; the cloud routes are answered by Playwright
  `page.route` stubs, since a test build has no Google client
- `docs/DESIGN-SYSTEM.md` - the code block and the peer card, if no listed component fits
- `changelog.d/1327.md` - `kind: feature`: connect Google Drive in Settings → Cloud storage

<!-- STAGE 4: order -->
**Order of operations:**
1. Write the UI tests of C4.1–C4.6 first.
2. The component: Connect → the code in large type, "Copy code and open Google" (copies, then opens `verify_url` in a
   new tab), the QR code of `verify_url` with `wb-qr.ts`; poll `GET` every 5 s while `waiting`; `code-expired` shows
   "Get a new code"; `connected` shows the account and Disconnect (with a confirmation that says the files stay in
   Google Drive); a peer row with no connection offers "Connect with the same account".
3. The browser check, the changelog fragment.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: cloud storage shows the code and a qr code while it waits)`
  Claim: a `waiting` state shows the user code and a QR code of the verification URL
- C4.2 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the copy button copies the code and opens the google page)`
  Claim: the copy button copies the code and opens the verification URL
- C4.3 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: cloud storage shows the connected account)`
  Claim: a `connected` state shows the account and Disconnect
- C4.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: an expired code offers a new code)`
  Claim: a `code-expired` state offers a new code that posts connect again
- C4.5 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a peer card connects that peer)`
  Claim: a peer with no connection shows Connect with the same account, which posts its `daemon_id`
- C4.6 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a build without google drive says it cannot connect)`
  Claim: `provider` null shows that this build cannot connect, with no Connect button
- C4.7 · Proof: `python tests/browser/cloud/wb_cloud_storage_1327.py`
  Claim: in a real browser the section goes from Connect to the code to the account
- C4.8 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragments pass the check
Verify script: `docs/plans/cloud-storage-1324-b-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none
<!-- END STAGE 4 -->
---
