# Containers E: the Origin, Network and Stats tabs (#1433, #1437, #1438) - Staged Execution Plan

<!-- scaffolded 2026-12-26 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/containers-1426-e.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/containers-1426-e-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/containers-1426-e.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/containers-1426-e.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/containers-1426-e-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/containers-1426-e/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/containers-1426-e.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/containers-1426-e.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close containers-1426-e with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # engine.container.reveal shows secrets on request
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
`chore(plans): land containers-1426-e staged plan + verify scripts`: the plan, `_verify.py`,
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
Issues #1433, #1437 and #1438: the three other tabs of a container. Origin says where it comes from, Network says how to reach
it, Stats draws its load. Read first: ADR-0105 D17 to D20 (`docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`) and
ADR-0106. Builds on phases A to D: the detail pane, the load frames, the Engine family and the forward to a peer, which the new
route and verb join.

What the investigation found, and what this phase does about it:
- **uPlot is here.** `wb-chart.ts`, the vendored library and its manifest pin came with the Resources tab (#1455). Two criteria
  of #1433 are met; this phase adds a second scale on the right, because the mockup draws CPU and memory in one chart.
- **No theme switch exists in the ADE.** "A theme change redraws the charts" has nothing to test and is not built.
- **"Open" and "Copy address" exist** for the Ports tab of Resources (`portAction` in `wb-resources-ports.ts`). One rule, one
  function: this phase uses it, and moves it to a shared module when the import would be the wrong way round.
- **No code turns an absolute path into a project.** `confine.rs` takes a path relative to a known root. A compose label holds
  an absolute path of the host. A new function finds the project whose real root is a parent of the path's folder, then calls
  `confine`.
- **The criterion of #1433 asks for a sparkline in each row; the mockup shows a small bar.** The issue wins: the sparkline of
  `wb-chart.ts` takes the bar's place, for the rows on screen.

Rulings of the parent after phases C and D (2026-12-27), where they changed what this plan was written on:
- **A reveal on a peer.** The verb goes through the relay of phase D (one send, 55 s, one audit line on the peer). The rule of a
  secret holds on each hop: the daemon of the page checks `secret_ok` on the page's request before it relays, and the peer
  checks the relayed request, as the vault does (ADR-0092 D10b). A bearer gets no reveal: on the daemon of the page it is refused
  as every Engine verb is, and a relay asks for it only for a signed-in page, with `x-ralphy-relayed-device`. The values are in no
  log, audit line, stored file or error of either daemon, and no `Debug` prints them.
- **The origin route joins the forward of a detail read** of phase D (`routes/api_containers/on_peer.rs`). A project named in the
  answer of a peer is a project of that peer: the page opens the file on that daemon.
- **An error of a new read or verb** uses "More detail" as the others do (`engine_text`, `wb-more-detail.ts`).
- **"Open" and "Copy address"** are for a port of the page's own computer. For a peer, "Open" follows the rule that the Ports tab
  of Resources has for a peer today.
- **Podman and `limited`:** an engine that gives no CPU or memory shows a short reason in Stats, never a line at zero.
- **`Limits` is passed by reference**; a stream a page can hide closes after 30 s hidden (phase B), so the five minutes of Stats
  can have a gap, which the chart shows as a gap.
- **A `RUN` line can hold the values of build arguments.** The classic builder writes `|2 TOKEN=abc MODE=x /bin/sh -c ...` in the
  history, and BuildKit writes `RUN |2 TOKEN=abc MODE=x /bin/sh -c ...`. Those values are marked as the `ARG` lines are (D17),
  also when a value holds spaces; when the head of such a line cannot be read surely, the whole head is marked. The command
  itself stays. C1.8 covers both forms.
- **The stylesheet of the pane** is `styles/16-containers-detail.css` since phase D; new rules of the tabs go there or in a
  sheet of their own, and `15-containers.css` keeps the list.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.3 for a label path; the target of the verb and the route: existing: the shape checks of phase C
- failure modes: an image whose history is gone gives no rebuilt Dockerfile and says so: C1.1; a diff that times out leaves the
  rest
- idempotency / retry: not in scope — every read can be made again and changes nothing
- authorization: C1.6; `engine.container.reveal` is an Engine verb: phase C, C3.3
- concurrency / ordering: a late answer for the container before is dropped: C2.3
- data lifecycle: shown values leave the page with the selection: C2.3; five minutes of load: C3.1
- external-dependency failure: existing: the states of phase A
- state transitions: a stopped container keeps its lines and shows no new point: C3.3
- observability: C1.5

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **`GET /api/containers/origin?daemon=&engine=&id=`** — `{ "compose"?: { "project", "service", "file"?: { "repo", "path" } },
  "dockerfile"?: { "repo", "path" }, "layers": [...], "rebuilt"?: { "lines": [{ "text", "lost" }] }, "run": "...", "changes":
  [...], "truncated" }`. A file is a project and a path inside it. A path outside every project is not in the answer at all.
- **`engine.container.reveal`** — `{ "daemon"?, "engine", "id" }`, answers the marked values of one container: environment,
  arguments, health check, label values, bind sources. It asks for a connection that may carry a secret, as the vault does
  (`secret_ok`).
- **A chart with two scales** — `TimeSpec.series[].side?: "right"` and a unit per side, in `wb-chart.ts`. Rejected: two charts;
  the mockup compares the two lines at one time.

## Global conventions
- Stage gates: the verify script runs them once, after the commit: format, clippy of the changed crates, `oversized`,
  `complexity`, `lint-added`, `typos`, `jscpd`, the xtask ratchets, then the whole suite of each changed crate. A stage that
  changes the ADE adds the UI tests, `tsc`, `oxlint`, `oxfmt`, `stylelint`, `html-validate` and `ui-copy`. A stage with no Rust
  change runs only the daemon's pins on its source text (`source-pins`) and no other cargo suite. About 3 to 5 minutes on a warm
  tree (an estimate from the logs of the last programs). While working, run only the test you write and `cargo check` or `tsc`.
  Do NOT run `gate --fast`, `cargo doc`, the workspace suite or a browser check in a stage unless the stage says so. In a check,
  `nextest -p <crate> <test>` is short for `cargo nextest run -p <crate> --locked <test>`, and `ui-tests: <name>` for that named
  test of `node --test crates/ralphy-daemon/ui-tests`.
- Final gates: once per phase, by one command: `python -B docs/plans/_containers_checks.py final`. It runs `cargo run -q -p
  xtask -- gate --fast`, the Windows suite `cargo nextest run --workspace --locked --retries 2` and `cargo test --doc
  --workspace --locked`, and keeps their logs with the commit they ran on. `verify-all` then reads each check's test name from
  those logs and starts no test again. About 10 to 15 minutes.
- Stage 0 baseline: `python -B docs/plans/_containers_checks.py baseline`, and no other gate. It accepts the Final gates of the
  phase before when the code is the same.
- Known traps:
  - Size: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines, a `.rs` or `.ts` line at most 100 characters. A file
    marked `split first (N lines)` is split along a responsibility it has, as step 1, in its own commit that changes no
    behavior (`refactor(<crate>): split <file> by <responsibility>`, ADR-0022). New code goes in a new child module.
  - Complexity: a production function scores at most 10; each `#[cfg]` branch and closure counts. No exception line.
  - Rust baseline: no `unwrap` or `expect` on a recoverable path, no ignored `Result`, lowercase errors with `.context()`, a
    closed set is an `enum` matched exhaustively. The new crate needs no `unsafe`.
  - Every new test is seen red alone: one mutation of the production code fails only that test; revert it; write
    `red: <file> <mutation> fails <test>` in the commit body. A negative test has a control (docs/TESTING.md).
  - `CARGO_BIN_EXE_*` exists only in the integration tests of the crate that owns the binary. The daemon has its own small
    binary that includes the code of the fake engine (`One-way doors`).
  - A reply the page reads needs its golden in `ui-tests/fixtures/`, written by a Rust test through
    `crate::tests::golden::check` and read by a UI test through `fixture("<name>")`. `UNSHARED_BASELINE` does not grow.
  - A new `*.test.mjs` runs only when `ui-tests/index.mjs` imports it. A module that registers an Alpine component is listed in
    `src/tests/shell_modules.rs` (`SHELL_FAMILY`), in `ui-tests/harness-components.mjs` and has `ui-tests/<module>.test.mjs`.
  - ADE markup holds bindings only: one member read or one call, no ternary, no comment. A part is named once per page, and a
    part cannot name another part. Types come through `import type`; no `any`, no `as unknown as`.
  - A wide field list (a new `Verb`, a new field of `RouterDependencies`, `SessionInfo` or `mux::Ctx`) breaks literals in other
    files. Those one-line edits are consequences: make them and list them under `Deviations`.
  - Load-flaky tests pass alone and fail under load, on `main` too: the mux flood test, `fleet_console::peer_free_console`,
    `cloud_sender`, and the UI tests of `wb-console-checkout`, `wb-console-frames` and `wb-setup-bar`. Run a red one alone
    before you blame the stage, and name it in the report.
  - Text a user reads never cites an ADR or an issue, is one short line with a 1 to 3 word button, and says "container", not
    "engine container". The phase adds one `changelog.d/<issue>.md` (one sentence, at most 140 characters).
  - Write files with LF line endings and the editor tool; a Bash heredoc breaks backslashes. Judge a command by its exit code,
    never through `| tail`. In Bash, `unset GH_TOKEN` before `gh`.
- Invariants: `ralphy-containers` is the only crate that names `bollard` or builds a `docker`, `podman` or `wslc` command line,
  and it depends on no workspace crate but `ralphy-proc-util`. With no subscriber and no open view, a daemon starts no process,
  opens no engine connection and reads nothing. A failure to reach an engine is a state with a reason, never an empty list. No
  answer, log line or audit line holds a value outside the field list of ADR-0105 D17. No test reaches a real engine; a
  real-engine check is the one `#[ignore]` test of the crate's `tests/probe.rs`. English only, with the words of CONTEXT.md.
  Where the mockup or an issue differs from ADR-0105, the ADR wins, unless `## Context` records a decision.
- Branch: `feat/1437-containers-origin`. The parent creates it at Stage 0 with `git switch -c`, in this tree, from the closing
  commit of phase D.
- Worktree setup: one tree for the whole program, `C:/Dev/ralphy/.claude/worktrees/containers-1426`, so the incremental build stays warm. Every shell runs
  with `CARGO_TARGET_DIR` unset and `CARGO_BUILD_JOBS=4` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is stopped
  through its handle. Real engines are shared with the operator: every object a check makes has the label
  `ralphy.check=1426` and a name that starts with `ralphy-check-`, and is removed by its ID. Never touch another container,
  image, volume or network, never restart Docker Desktop, never run `wsl --shutdown`.
- Machine: never stop a process by its name; the operator's own daemon runs here. Never run `scripts/update-ralphy.ps1`,
  never restart the WSL peer daemon, never run `cargo clean`. Never print the environment: it holds real secrets.
- Commit style: one commit per stage, holding the code and its report
  `containers-1426-e-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.

## Procedures
### ADE part
1. Read `docs/WORKBENCH-BUILD-GUIDE.md` and the DESIGN-SYSTEM.md sections of the components you use. Write the entry of a new
   component first (`docs/design-system/<name>.md` and its row in DESIGN-SYSTEM.md), then its code.
2. Look at the mockup image the stage names with the Read tool. It shows layout and states, not pixels or exact text.
3. Pure functions (grouping, filters, texts) go in a module with no Alpine; the component calls them. The markup calls the
   component.
4. Test through the real markup: `partMarkup`, `valueIn`, `runIn`, a golden `fixture(...)` and the socket fakes of
   `ui-tests/wb-daemon-fixture.mjs`. The model is `ui-tests/wb-resources-ports.test.mjs`.
5. Wire what is new, once: `main.ts`, `globals.d.ts`, `shell_modules.rs`, `harness-components.mjs`, `index.mjs`.

### Browser check
1. Extend `tests/browser/containers/wb_containers_1426.py`: a scratch daemon, the real engines of this machine, objects with the
   check label only. Never select, stop or remove a container without that label.
2. Take each screenshot the stage names at 1440x900 (and 390x844 for the phone) into `.ralphy/screenshots/containers-1426/`.
3. Read each screenshot beside its mockup and write the differences you keep, with the reason, in the stage report.
4. Run it once at the end of the stage. Fix what it shows, then run it again.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Containers E: the Origin, Network and Stats tabs (#1433, #1437, #1438).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/containers-1426-e.md` you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:/Dev/ralphy/.claude/worktrees/containers-1426/AGENTS.md`, `C:/Dev/ralphy/.claude/worktrees/containers-1426/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/containers-1426
Branch: feat/1437-containers-origin
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/containers-1426-e-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/containers-1426-e-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/logs/containers-1426-e-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-containers-1426-e-pre"`; record stash ref in the log + parent summary.
   - integrate-existing: leave changes in place; list them in the log + parent summary.
   - abort-until-clean: abort the plan; user resolves manually.
3. Run every gate (build, lint, tests, etc.) on the resulting baseline.
   `run_gate()` already writes its own per-command log under `docs/plans/logs/`.
4. Red -> abort. Green, with the tree still clean (or matching the
   integrate-existing manifest) -> Stage 1.

## Reviewer gate (only if Reviewer != none)
The repo guard refuses a scratch tree, so the reviewer's fault injection runs in place, on the clean committed tree, and
each file is restored after its fault.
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
`docs/plans/reports/containers-1426-e_reviewer_<seq>.md`, `<seq>` from `001` per run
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
Files that more than one stage changes; every other file has one stage.

- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts`: Stage 2, Stage 3
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html`: Stage 2, Stage 3
- `crates/ralphy-daemon/assets/ui/index.html`: Stage 2, Stage 3
- `crates/ralphy-daemon/assets/ui/main.ts`: Stage 2, Stage 3
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css`: Stage 2, Stage 3
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: Stage 2, Stage 3
- `crates/ralphy-daemon/ui-tests/`: Stage 2, Stage 3

## End-to-end verification (after final stage)
First the Final gates, on the clean tree after the last stage: `python -B docs/plans/_containers_checks.py final`. Then
`verify-all`, which reads their logs. Then what no gate proves:

Run the browser check of Stage 3 only if a commit after it changed the ADE. Read `daemon.log` and the audit log of the check's
scratch store after "Show values": neither holds the value the check's container has in its environment.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Origin and network facts, and the reveal verb | critical | extended | opus | 9/9 | `d083974ab` | integrated | stage-1-report |
| 2 | The Origin and Network tabs and Show values | standard | standard | sonnet | 5/5 | `a443e6a86` | integrated | stage-2-report |
| 3 | The Stats tab and the row sparklines | standard | standard | sonnet | 6/6 | `0f062a4e6` | integrated | stage-3-report |

Review: `reports/containers-1426-e_reviewer_001.md`, `pass-with-fixes` after two `fail`; fixes in `3f459a217`, `3cb1f6520` and
`f28515e59`. At `3e17fdae2` the Final gates (suite 5868), the doctests, `verify-all` and the browser check (163/163) are green.

The whole life of a container, through the page, on Docker, `wslc` and Podman (`tests/browser/containers/wb_containers_cycle.py`):
309/309, two runs in a row. It found four defects that no fake engine showed. A real database of the operator was read only: its
password is in no answer, log, audit line or stored file, and Show values gives it.

Not measured: Windows containers. No engine for them runs on this machine.

<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Origin and network facts, and the reveal verb
<!-- STAGE 1: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** One path leads from a label an image author wrote to a file of the operator, and one verb shows secrets on
purpose.
<!-- STAGE 1: size -->
**Size:** ~44k tokens (a floor: brief, listed files, `Read also`; ~20k of it is code the stages before this one write)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1437, #1438
<!-- STAGE 1: scope -->
**Scope:** the daemon answers where a container comes from and what it reaches, and shows its values only through an audited
verb
**Commit subject:** `feat(daemon): the origin and the values of a container (#1437, #1438)`

<!-- STAGE 1: files -->
**Files:**
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md` - D17: build arguments in a `RUN` line, a reveal on a peer
- `crates/ralphy-containers/` - history, the rebuilt Dockerfile and run command, changes, neighbors, the values
- `crates/ralphy-daemon/src/containers.rs` - the reads
- `crates/ralphy-daemon/src/containers/` - a label's path to a project's file
- `crates/ralphy-daemon/src/registry.rs` - the project that holds a path (319 lines), when it fits there
- `crates/ralphy-daemon/src/routes/api_containers.rs` - the origin route
- `crates/ralphy-daemon/src/routes/api_containers/` - the same
- `crates/ralphy-daemon/src/dispatch/engine.rs` - the verb
- `crates/ralphy-daemon/src/dispatch/verb.rs` - the verb
- `crates/ralphy-daemon/src/dispatch/verb/all.rs` - the verb
- `crates/ralphy-daemon/src/dispatch/argv.rs` - not a spawn
- `crates/ralphy-daemon/src/dispatch/tests/` - the count
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs` - the values, only where a secret may go
- `crates/ralphy-daemon/tests/containers/` - the route and the verb
- `crates/ralphy-daemon/ui-tests/fixtures/` - `api-containers-origin.json` and the reply of the verb

Read also: `crates/ralphy-daemon/src/confine.rs`, `crates/ralphy-daemon/src/vault/access.rs`.

<!-- STAGE 1: order -->
**Order of operations:**
1. Rebuild from the history: `FROM` when the base is known on this host, one line per layer, `ENV` and `ARG` values and `CMD`
   arguments marked, the source of `COPY` and `ADD` and earlier stages marked as lost. Keep `RUN` lines as the engine has them.
2. The run command: name, ports, volumes by name, networks, restart policy, limits, names of variables with a mark, image. Quote
   for the shell of the host.
3. A label's path: refuse one that is relative, on another machine or longer than the path cap; `canonicalize`, compare by
   component, without case on Windows and without `\\?\`; then `confine`. The test puts a real file outside every project.
4. Changes: at most 500, by kind. Neighbors: the containers that share a network, with the address and the aliases.
5. The verb writes its audit line before it reads the values. Search the reply path: no `debug!` or error text holds a value.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — a rebuilt Dockerfile marks what is lost and masks values · Proof: `nextest -p ralphy-containers a_rebuilt_dockerfile_marks_what_is_lost`
- C1.2 — a rebuilt run command masks values · Proof: `nextest -p ralphy-containers a_rebuilt_run_command_masks_values`
- C1.3 — a path outside every project is not in the answer · Proof: `nextest -p ralphy-daemon a_label_path_outside_every_project_is_not_answered`
- C1.4 — a compose file inside a project is a project and a path · Proof: `nextest -p ralphy-daemon a_compose_file_in_a_project_is_named_by_its_project`
- C1.5 — the audit line of a reveal holds no value · Proof: `nextest -p ralphy-daemon a_reveal_is_audited_without_a_value`
- C1.6 — a reveal is refused where a secret may not go · Proof: `nextest -p ralphy-daemon a_reveal_is_refused_on_a_plain_connection`
- C1.7 — a container lists the containers it shares a network with · Proof: `nextest -p ralphy-containers a_container_lists_its_network_neighbors`
- C1.8 — a `RUN` line hides its build arguments · Proof: `nextest -p ralphy-containers a_run_line_hides_its_build_arguments`
- C1.9 — a peer reveals only for a signed-in page · Proof: `nextest -p ralphy-daemon a_peer_reveals_only_for_a_page`
Verify script: `docs/plans/containers-1426-e-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The Origin and Network tabs and Show values
<!-- STAGE 2: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Markup over a settled contract; the care is that a shown value never stays.
<!-- STAGE 2: size -->
**Size:** ~52k tokens (a floor: brief, listed files, `Read also`; ~16k of it is code the stages before this one write)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1437, #1438
<!-- STAGE 2: scope -->
**Scope:** the detail pane has Origin and Network, and Overview shows a container's values when the operator asks
**Commit subject:** `feat(ade): a container's Origin and Network (#1437, #1438)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-containers-origin.ts` - (new) the Origin tab
- `crates/ralphy-daemon/assets/ui/wb-containers-network.ts` - (new) the Network tab
- `crates/ralphy-daemon/assets/ui/wb-containers-origin.part.html` - (new) both tabs' markup
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts` - the tabs and the shown values
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html` - Show values and the header's Open
- `crates/ralphy-daemon/assets/ui/index.html` - the marker of the new part
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts` - the types
- `crates/ralphy-daemon/assets/ui/wb-port-action.ts` - (new) the rule of Open and Copy address, when it must move
- `crates/ralphy-daemon/assets/ui/wb-resources-ports.ts` - imports it from there
- `crates/ralphy-daemon/assets/ui/wb-api.ts` - the route
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - the reply of the verb
- `crates/ralphy-daemon/assets/ui/main.ts` - the components
- `crates/ralphy-daemon/assets/ui/styles/` - `16-containers-detail.css` or a new sheet: the cards
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - `SHELL_FAMILY`
- `crates/ralphy-daemon/ui-tests/` - `wb-containers-origin.test.mjs`, `wb-containers-network.test.mjs`, the barrel and the
  harness lists
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the new hash
- `docs/design-system/detail-pane.md` - the origin card and the lost line

Read also: `crates/ralphy-daemon/assets/ui/wb-tabs-store.ts`, `crates/ralphy-daemon/assets/ui/wb-containers-view.ts`,
`crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`.

<!-- STAGE 2: order -->
**Order of operations:**
1. Run `ADE part`. Mockups 04 and 12 (Origin), 05 (Network). Texts stay short: one line above a rebuilt file.
2. "Open compose" and "Open Dockerfile" call `$store.tabs.openTab` with the project and the path the daemon gave; a peer's
   project has its composite key. The rebuilt files have Copy, and no "Open in editor": they are not files.
3. Shown values live in the component, in no store and no storage. They go when the selection, the tab or the page's visibility
   changes, and "Hide values" takes the button's place.
4. "Open :port" in the header is the first published TCP port the rule lets open. The address to copy is the one the engine
   published, so a WSL container's port shows `127.0.0.1`.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — Origin opens the compose file of a project · Proof: `ui-tests: Origin opens the compose file of a project`
- C2.2 — a container with no source shows the rebuilt files · Proof: `ui-tests: a container with no source shows what was rebuilt`
- C2.3 — shown values go with the selection, and a late answer is dropped · Proof: `ui-tests: shown values go when the container changes`
- C2.4 — Open needs a loopback page on the container's daemon · Proof: `ui-tests: Open shows only on a loopback page of the same daemon`
- C2.5 — the address to copy is the one the engine published · Proof: `ui-tests: Copy address gives the published address`
Verify script: `docs/plans/containers-1426-e-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none; Stage 3 runs the browser check.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The Stats tab and the row sparklines
<!-- STAGE 3: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** The chart module exists; the new part is a second scale and a ring of five minutes.
<!-- STAGE 3: size -->
**Size:** ~47k tokens (a floor: brief, listed files, `Read also`; ~16k of it is code the stages before this one write)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1433
<!-- STAGE 3: scope -->
**Scope:** Stats shows tiles and the last five minutes of CPU and memory, and each row draws its CPU
**Commit subject:** `feat(ade): a container's Stats and a CPU line per row (#1433)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-chart.ts` - the second scale and its units
- `crates/ralphy-daemon/assets/ui/wb-containers-stats.ts` - (new) the tab
- `crates/ralphy-daemon/assets/ui/wb-containers-load.ts` - (new) pure: the ring, the rates, the tiles
- `crates/ralphy-daemon/assets/ui/wb-containers-stats.part.html` - (new) its markup
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts` - the tab
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.part.html` - the tab's button
- `crates/ralphy-daemon/assets/ui/wb-containers.ts` - the ring is fed by each load frame
- `crates/ralphy-daemon/assets/ui/wb-containers.part.html` - the row's sparkline
- `crates/ralphy-daemon/assets/ui/index.html` - the marker of the new part
- `crates/ralphy-daemon/assets/ui/main.ts` - the component
- `crates/ralphy-daemon/assets/ui/styles/` - the tiles, the charts and the sparkline
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - `SHELL_FAMILY`
- `crates/ralphy-daemon/ui-tests/` - `wb-containers-stats.test.mjs`, `wb-chart.test.mjs`, the barrel and the harness lists
- `docs/DESIGN-SYSTEM.md` - Time chart: the second scale; the stats tile
- `docs/design-system/container-row.md` - the sparkline
- `tests/browser/containers/` - the three tabs
- `changelog.d/1437.md` - (new) the fragment of this phase

Read also: `crates/ralphy-daemon/assets/ui/wb-resources.ts`, `crates/ralphy-daemon/assets/ui/wb-resources-performance.ts`,
`crates/ralphy-daemon/ui-tests/wb-resources.test.mjs`.

<!-- STAGE 3: order -->
**Order of operations:**
1. Run `ADE part`. Mockup 03. The design entries come first: ADR-0106 asks for them before a new chart.
2. The ring holds 60 points per container (5 minutes at 5 s) while the view is open, outside Alpine's state; a container that is
   gone leaves it. A rate is the difference of two totals over their time; a total that falls gives a gap.
3. Copy the owner's duties from `wb-resources.ts`: charts in a `Map`, `destroy` with their holder, plain arrays, nothing drawn
   while hidden.
4. The sparkline's range is 0 to 100 today, and a container can use 400 %: draw it against the engine's CPU count.
5. The tab says "Every 5 s while this view is open". Run `Browser check`: `stats.png` (03), `origin.png` (04),
   `origin-rebuilt.png` (12), `network.png` (05).

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — the page keeps five minutes of load per container · Proof: `ui-tests: a container keeps five minutes of load`
- C3.2 — network and disk show a rate from two totals · Proof: `ui-tests: network and disk show a rate`
- C3.3 — a stopped container adds no point · Proof: `ui-tests: a stopped container adds no point`
- C3.4 — a chart can have a second scale on the right · Proof: `ui-tests: a time chart takes a second scale on the right`
- C3.5 — a hidden Stats tab draws nothing · Proof: `ui-tests: a hidden Stats tab draws nothing`
- C3.6 — a row draws its CPU against the engine's CPUs · Proof: `ui-tests: a row draws its CPU as a line`
Verify script: `docs/plans/containers-1426-e-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---
