# Shared host 5/7: the login page offers one jump to a neighbor (#1128) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/shared-host-1123-e.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/shared-host-1123-e-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/shared-host-1123-e.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/shared-host-1123-e.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/shared-host-1123-e-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/shared-host-1123-e/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/shared-host-1123-e.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/shared-host-1123-e.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close shared-host-1123-e with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # new public routes on the login allowlist + trust boundary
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
`chore(plans): land shared-host-1123-e staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase E of program `shared-host-1123` (epic #1123), issue #1128: a developer who opens the port of another
account sees, on the login page, a dropdown of the other daemons of the host (name and avatar); one click opens the
login page of the chosen one, on the same host address with only the port changed. Decision: ADR-0032 amendment of
2026-11-30, S7. Base: phase A's tip (it reads `ralphy_daemon::PORT_RANGE`); branch `feat/1128-neighbor-jump`.
Phase F starts from this phase's tip. Phases B and C edit `routes/guard.rs`, `routes/api_security/session.rs`,
`wb-login.part.html` and `wb-api.ts` on their own branches: the pull request that merges second resolves a small
conflict there.

Facts measured by the planner on 2026-12-09:
- `routes/guard.rs`: `LOGIN_ALLOWLIST = &["/api/login", "/api/session"]`, read by `ungated_without_session`.
- `routes.rs` builds `RouterShared` (with `bound_port: auth.bound_port()` and the identity) inside
  `router_tracking`; tests build routers through the public `router(...)` and `router_with_attention_every(...)`
  (the prior art for a seam that a test sets and the daemon defaults).
- The daemon already has an HTTP client: `hyper-util` with `client-legacy` (`crates/ralphy-daemon/Cargo.toml`).
- Markers follow one pattern: `<name>_path_in(dir)`, `<name>_enabled_in(dir)`, `set_<name>_in(dir, bool)`
  (`auth/policy.rs`); the CLI verb `ralphy daemon require-token on|off` is the prior art for a verb over one.
- `docs/ARCHITECTURE.md` §7 (line ~240) and §9 (line ~317) carry the neighbor rows as "planned"; the ratchet
  `every_cited_route_is_served` (`crates/xtask/tests/ui_contract/cited_routes.rs`) fails on a cited `/api/…` path
  that no `.route("…")` serves, so a row cites a route only once it is served.
- The login page: `assets/ui/wb-login.part.html`, `wb-login.ts`; components are registered in `main.ts`
  (`Alpine.data("wbLogin", wbLogin)`); the catalog has a "[Dropdown menu]" `.dropdown`.

Decisions taken in planning:
- **Two routes.** `GET /api/neighbor` is this daemon's own card (S7). The login page reads the list from
  `GET /api/neighbors`, so the page renders first and the list arrives after: a port that does not answer never
  holds the login page. Both are public (on `LOGIN_ALLOWLIST`). The ADR's S7 gets one sentence naming the second.
- **The marker is its own module's.** `daemon-hide-from-neighbors` and its three functions live in
  `crates/ralphy-daemon/src/neighbors.rs`, not in `auth/policy.rs`: it is no auth setting, and `auth.rs` is at 448
  lines. The marker is read per request, so the verb needs no restart.
- **The verb** `ralphy daemon hide-from-neighbors on|off` (decided by the person on 2026-12-09), built like
  `require-token`.
- **The search** asks each port of `PORT_RANGE` except its own bound port, in parallel, with a 300 ms timeout per
  port, and keeps the answer 30 s. A reply that is not exactly `{name, avatar, port}` is skipped.
- **A forwarded request gets an empty list**: any of `Forwarded`, `X-Forwarded-For`, `X-Forwarded-Host`,
  `X-Forwarded-Proto`, `X-Real-IP`.
- A link is `<protocol>//<hostname>:<port>/` from the page's own `location`; an IPv6 host is out of scope.
- The design-system entry is approved by the person in the pull request review (decided 2026-12-09).

Out of scope: data about a neighbor besides name, avatar and port; a list after login; IPv6.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`.
- validation: C1.1 (exactly three fields), C1.3 (a malformed reply is skipped)
- failure modes: C1.6 (a silent port does not slow the list)
- idempotency / retry: C1.7 (the answer is kept 30 s)
- authorization: C1.1 (public, no login), C1.5 (no list through a tunnel or proxy), C1.2/C1.4 (hidden)
- concurrency / ordering: existing: the cache sits behind one async mutex; two pages at once share one search
- data lifecycle: not in scope — nothing is stored; the marker is the person's own file
- external-dependency failure: C1.6
- state transitions: C2.5 (no list after login), C1.8 (the verb turns the marker on and off)
- observability: not in scope — a neighbor that does not answer is not an event; the list is its own evidence

## One-way doors
- **`GET /api/neighbor`** — shape: public, `{"name":"…","avatar":"…","port":7258}`, 404 with the marker or with no
  identity. A contract other daemons read. Rejected: reusing `/api/peer/hello` — it carries the daemon id, the
  environment and the protocol, and S7 allows only the three fields.
- **`GET /api/neighbors`** — shape: public, `{"neighbors":[{"name","avatar","port"}…]}`, empty for a forwarded
  request. Rejected: a `neighbors` field on `GET /api/session` — the login page waits for that reply before it
  renders, so a slow port would hold the page.
- **The marker `daemon-hide-from-neighbors`** in the store, set by `ralphy daemon hide-from-neighbors on|off`.
  Rejected: a key in `daemon.toml` — every other on/off setting of the store is a marker file.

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
  `shared-host-1123-e-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says
  `split first` or `entry first` makes that commit before its stage commit, with the subject the stage names.
  Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own attribution
  rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line per
  new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: `none` — cargo and node run from the checkout. The phase tree is a worktree made from phase A's tip (`feat/1124-port-per-account`).
  In a worktree, unset `CARGO_TARGET_DIR` before the browser check.
- Shared runtime: Stage 1's tests bind `127.0.0.1:0` and pass their own ports to the search: no test binds the real range. Stage 2's
  browser check starts two scratch daemons (`RALPHY_DAEMON_DIR` temp dirs) on two ports of 7258–7266 that do not answer
  when it starts, stops them through their handles, and is the only browser check the parent runs at that time. The
  person's daemon on 7257 may appear in the list; the check asserts only on its own daemons.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Shared host 5/7: the login page offers one jump to a neighbor (#1128).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/shared-host-1123-e.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1128-neighbor-jump` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/shared-host-1123-e-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/shared-host-1123-e-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/shared-host-1123-e-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-shared-host-1123-e-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/shared-host-1123-e_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/neighbors.rs`, `neighbors/tests.rs`, `routes/api_neighbor.rs` | 1 |
| `crates/ralphy-daemon/src/routes.rs`, `routes/guard.rs`, `lib.rs` | 1 |
| `crates/ralphy-daemon/tests/neighbors.rs` | 1 |
| `crates/ralphy-cli/src/daemon.rs`, `crates/ralphy-cli/src/cli/tests/daemon_cmd.rs` | 1 |
| `docs/ARCHITECTURE.md`, `docs/adr/0032-daemon-mode-supervised-launcher.md` | 1 |
| `docs/DESIGN-SYSTEM.md` | 2 (entry first) |
| `crates/ralphy-daemon/assets/ui/wb-login-neighbors.ts`, `wb-login.part.html`, `wb-api.ts`, `main.ts` | 2 |
| `crates/ralphy-daemon/ui-tests/wb-login-neighbors.test.mjs`, `ui-tests/index.mjs` | 2 |
| `tests/browser/security/wb_login_neighbors.py` | 2 |
| `changelog.d/1128.md` | 2 |

## End-to-end verification (after final stage)
Manual, for the person: the look of the dropdown on a phone and a desktop, approved in the pull request with
its design-system entry. The live jump between two accounts by the LAN address is #1131.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The neighbor routes, the search and the hide marker | critical | extended | opus | 10/10 | a178d3a7 (+0dcd5d5d review fix) | green; one ruled relaunch (shared reply fixtures) | `shared-host-1123-e-stage-1-report.md` |
| 2 | The neighbor dropdown on the login page | standard | extended | opus | 7/7 | 811349c4 (+610c9c62 design-system entry) | green; reviewer pass-with-fixes (`reports/shared-host-1123-e_reviewer_001.md`) | `shared-host-1123-e-stage-2-report.md` |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The neighbor routes, the search and the hide marker
<!-- STAGE 1: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Two new public routes on the login allowlist (a trust boundary), and a fan-out of loopback HTTP
calls with a timeout and a cache; the reply must carry exactly three fields.
<!-- STAGE 1: size -->
**Size:** ~52k tokens (`routes.rs`, `routes/guard.rs`, `routes/api_peer.rs`, `auth/policy.rs`, `lib.rs`,
`crates/ralphy-cli/src/daemon.rs`, `docs/ARCHITECTURE.md`, `tests/network_bind_gate.rs`, `peer/client.rs` for the
hyper client)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1128
<!-- STAGE 1: scope -->
**Scope:** Each daemon answers `GET /api/neighbor` with its name, avatar and port unless hidden, and `GET
/api/neighbors` lists the other daemons of the host, empty through a tunnel or a proxy.
**Commit subject:** `feat(daemon): the neighbor routes and the neighbor search`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/neighbors.rs` - new: `Neighbor { name, avatar, port }`; `NeighborSearch::new(ports)` with
  `async fn list(&self) -> Vec<Neighbor>` (parallel, 300 ms per port, cache 30 s); the marker functions
  `hide_path_in`, `hidden_in`, `set_hidden_in`; the forwarded-header test `is_forwarded(&HeaderMap)`
- `crates/ralphy-daemon/src/neighbors/tests.rs` - new: search tests over test listeners
- `crates/ralphy-daemon/src/routes/api_neighbor.rs` - new: the two route handlers
- `crates/ralphy-daemon/src/routes.rs` - `RouterShared` holds an `Arc<NeighborSearch>` built from `PORT_RANGE` minus
  `bound_port`; the two routes are wired; a crate seam lets a test pass its own ports
- `crates/ralphy-daemon/src/routes/guard.rs` - both routes on `LOGIN_ALLOWLIST`
- `crates/ralphy-daemon/src/lib.rs` - `pub mod neighbors;` and, if the test seam is public, its builder
- `crates/ralphy-daemon/tests/neighbors.rs` - new: two routers on two test listeners, the route checks
- `crates/ralphy-cli/src/daemon.rs` - the verb `HideFromNeighbors { state: OnOff }` calling
  `neighbors::set_hidden_in`; its `///` help names no ADR
- `crates/ralphy-cli/src/cli/tests/daemon_cmd.rs` - the verb's parse test
- `docs/ARCHITECTURE.md` - §7 and §9 neighbor rows: "planned" goes; they cite `/api/neighbor` and `/api/neighbors`
- `docs/adr/0032-daemon-mode-supervised-launcher.md` - one sentence in S7: the login page reads the list from `GET
  /api/neighbors`; the marker is set by `ralphy daemon hide-from-neighbors`

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.8 first. Each test daemon is a router served on a `127.0.0.1:0` listener with an
   identity; the searching daemon gets the other test ports through the seam (prior art:
   `router_with_attention_every`). A test that sets `RALPHY_DAEMON_DIR` is alone in its file.
2. Write `neighbors.rs` and `routes/api_neighbor.rs`; wire them and the allowlist.
3. Add the verb; update the two docs rows and the ADR sentence; run `cargo nextest run -p xtask --locked -E
   'test(every_cited_route_is_served)'`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_neighbor_route_answers_name_avatar_and_port_without_a_login)'`
  Claim: on a daemon whose policy requires a login, `GET /api/neighbor` with no cookie answers 200 with exactly the
  keys `name`, `avatar`, `port`, and `port` is its bound port
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_hidden_daemon_answers_404_on_the_neighbor_route)'`
  Claim: with `daemon-hide-from-neighbors` in its store, `GET /api/neighbor` answers 404
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(two_daemons_list_each_other)'`
  Claim: with two daemons A and B, A's `GET /api/neighbors` lists B's name and port, and not A
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_hidden_neighbor_is_not_listed)'`
  Claim: with B hidden, A's list is empty
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_forwarded_request_gets_no_neighbors)'`
  Claim: A's `GET /api/neighbors` with `X-Forwarded-Host` (and, in a second request, `Forwarded`) answers an empty
  list while B answers
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_silent_port_does_not_slow_the_list)'`
  Claim: with one test port that accepts and never answers, `list()` returns in under 1 s with B listed
- C1.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_list_is_kept_for_30_seconds)'`
  Claim: after a first `list()` that saw B, B stops; a second `list()` within 30 s still lists B, and one after 30 s
  (paused tokio clock) does not
- C1.8 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(hide_from_neighbors_on_and_off_toggle_the_marker)'`
  Claim: `ralphy daemon hide-from-neighbors on` creates the marker in the store and `off` removes it
- C1.9 · Proof: `cargo nextest run -p xtask --locked -E 'test(every_cited_route_is_served)'`
  Claim: `docs/ARCHITECTURE.md` cites `/api/neighbors` and the cited-routes ratchet passes
- C1.10 · Proof: `grep -n 'Neighbor.*planned' docs/ARCHITECTURE.md (none)`
  Claim: no neighbor row of `docs/ARCHITECTURE.md` says "planned"
Verify script: `docs/plans/shared-host-1123-e-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The neighbor dropdown on the login page
<!-- STAGE 2: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A new login-page component and a browser check that runs two scratch daemons with a login armed;
the link rule (same host, other port) is the one decision, fixed in Context.
<!-- STAGE 2: size -->
**Size:** ~36k tokens (`docs/DESIGN-SYSTEM.md`, `wb-login.ts`, `wb-login.part.html`, `wb-api.ts`, `main.ts`,
`ui-tests/wb-login.test.mjs`, `ui-tests/index.mjs`, `tests/browser/security/wb_csp_connect.py`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1128
<!-- STAGE 2: scope -->
**Scope:** The login page shows the other daemons of the host as a dropdown of links to the same host on their port,
and shows nothing when there is none or after login.
**Commit subject:** `feat(ade): the login page offers a jump to a neighbor`

<!-- STAGE 2: files -->
**Files:**
- `docs/DESIGN-SYSTEM.md` - entry first, in its own commit `docs(design-system): add the neighbor list`: a row
  "Neighbor list" built from [Dropdown menu] `.dropdown`, each item the avatar and the name, its label "Another
  account on this computer", where it sits on the login page
- `crates/ralphy-daemon/assets/ui/wb-login-neighbors.ts` - new: Alpine component `wbLoginNeighbors`; reads `GET
  /api/neighbors` through `apiFetch` once when the login page shows and the session is not authed; `hrefFor(n)` builds
  the link from `location`; `hasNeighbors()`
- `crates/ralphy-daemon/assets/ui/wb-login.part.html` - the dropdown, bound to the component
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the `GET /api/neighbors` reply type
- `crates/ralphy-daemon/assets/ui/main.ts` - `Alpine.data("wbLoginNeighbors", wbLoginNeighbors)`
- `crates/ralphy-daemon/ui-tests/wb-login-neighbors.test.mjs` - new: the component tests
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new test file
- `tests/browser/security/wb_login_neighbors.py` - new: two scratch daemons; A arms TOTP and require-login through its
  API as `wb_csp_connect.py` does; A's login page lists B and the link opens B's login page; on success it prints
  `PASS neighbor listed and the jump opens its login`
- `changelog.d/1128.md` - new: `kind: feature`; one line: the sign-in page lists the other people's daemons on this
  computer, one click away

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the design-system entry and commit it alone (the subject above).
2. Write the UI tests of C2.2–C2.5 and the browser check first.
3. Write the component, the markup, the route type and the registration.
4. Run the browser check once (`python tests/browser/security/wb_login_neighbors.py`); write the changelog fragment.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `grep -n 'Neighbor list' docs/DESIGN-SYSTEM.md`
  Claim: `docs/DESIGN-SYSTEM.md` has a "Neighbor list" entry
- C2.2 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a neighbor link keeps the host and changes only the port)`
  Claim: on `http://10.1.1.50:7257/`, `hrefFor({port: 7258})` is `http://10.1.1.50:7258/`
- C2.3 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: a neighbor link through localhost keeps localhost)`
  Claim: on `http://localhost:7257/`, `hrefFor({port: 7258})` is `http://localhost:7258/`
- C2.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: no neighbor shows no list)`
  Claim: with an empty list, `hasNeighbors()` is false
- C2.5 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the list is not read after login)`
  Claim: with the session authed, the component makes no request to `/api/neighbors`
- C2.6 · Proof: `python tests/browser/security/wb_login_neighbors.py`
  Claim: in a browser, A's login page lists B's name, and a click on it opens a page on B's port that shows B's login
- C2.7 · Proof: `changelog.d/1128.md + cargo run -q -p xtask -- changelog --check`
  Claim: `changelog.d/1128.md` exists with a `kind:` and the changelog check passes
Verify script: `docs/plans/shared-host-1123-e-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** the look of the dropdown, approved in the pull request (End-to-end verification).
<!-- END STAGE 2 -->
---
