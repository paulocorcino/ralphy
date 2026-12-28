# Containers D: the containers of every peer (#1436) - Staged Execution Plan

<!-- scaffolded 2026-12-26 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/containers-1426-d.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/containers-1426-d-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/containers-1426-d.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/containers-1426-d.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/containers-1426-d-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/containers-1426-d/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/containers-1426-d.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/containers-1426-d.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close containers-1426-d with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # a trust boundary between machines and a contract that peers of another version
  read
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
`chore(plans): land containers-1426-d staged plan + verify scripts`: the plan, `_verify.py`,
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
Issue #1436: the view shows the containers of every connected peer under its own host header, and the operator operates them.
Read first: ADR-0105 D8, D9, D11, D13, ADR-0107 D11, and ADR-0072 (the trust zones). Builds on phases A to C, and makes each of
their reads, verbs, streams and shells work for a peer. Phases E and F add routes and verbs of the same families, so they get
peers with no work of their own.

What the investigation found, and what this phase does about it:
- **The shared peer subscription keeps only the last frame** (a `watch` value). That is right for `dirty` and for the load. A
  log follow would lose lines, so logs get a channel of their own on the peer link, relayed frame by frame.
- **`PeerSubscriptions` belongs to `machine`** (`machine/fleet.rs`). It moves to the state every route shares.
- **An operation on a peer would be audited twice.** Today the daemon of the page records a verb before it routes it, and the
  peer records it again, with no device. ADR-0105 D11 asks for one line, on the daemon that runs it, with the device and the
  daemon that relayed. Only the Engine class changes; the other verbs keep their two lines.
- **The peer read limit is 2 s** (`PEER_TIMEOUT`). A list can search for 3 s and a detail can take 10 s: the containers reads
  get a longer limit of their own, as `get_repos` has.
- **A WSL peer's free console runs through `wsl.exe` on this machine** (`peer_console.rs`). A container shell must not: the
  engine is the peer's, so the open is relayed.
- **Protocol:** `PEER_PROTOCOL_VERSION` stays 7. A peer without the route answers 404 and shows "Update Ralphy on this
  computer"; one without the channel answers `refused`, and its list is read when the view opens and every 30 s.

Rulings of the parent after phase C (2026-12-27), where the phase changed what this plan was written on:
- **The engine's own text (`engine_text`, ADR-0105 D17) crosses to a peer's page.** A bearer gets no such text, and a peer is
  asked with a bearer: a machine has one token, so its holder is a peer daemon or the CLI. RULING: the daemon of the page adds
  the header `x-ralphy-relayed-device` to the read, the verb or the shell open only when its own caller is a signed-in page (or
  the local page of a daemon with no login); a peer gives the text to a machine bearer with that header, and to no other
  bearer. A bearer that calls the daemon of the page gets none, from any host. The header is no security border: who holds the
  token of a machine is trusted as its daemon (D11, ADR-0072). It keeps the text away from a caller that did not ask for it.
  The text is in no log or audit line of either daemon. Write this in the last bullet of the D17 amendment. Places: the list,
  the detail, the reply of an Engine verb, `session-end`. Stage 1 does the reads, Stage 2 the verbs and the shell.
- **Time limits.** An operation can take 50 s on its daemon and the page waits 60 s: the relay of an Engine verb waits 55 s.
- **Podman's ID is a hash of `Name` and `DockerRootDir`**, so two computers or two distros can have the same one. The join never
  takes two engines for one by the ID alone: `runs_here` is needed, and only Docker Desktop's engine is reached from two hosts.
- **`fresh=1` of a Refresh goes to every peer**; without it a peer answers from the search it keeps (5 to 60 s, D5).
- **A log follow of a peer** keeps the five end reasons of phase C and the 2 s between two automatic follows. A peer link that
  drops is an end with a reason, never a silent stop.
- **The later tries of a shell's cleanup run on the peer** that runs the shell; the daemon of the page starts none.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: the daemon ID is looked up in the peer store before anything is sent: C1.3, C2.2
- failure modes: C1.1, C1.5, C2.5
- idempotency / retry: a relayed operation is sent once, also after a timeout: C2.5
- authorization: the peer's bearer token (ADR-0072); a peer accepts Engine verbs on `/api/peer/command` only: C2.2
- concurrency / ordering: two pages share one upstream: C1.4; log lines keep their order: C2.3
- data lifecycle: the last list of a peer lives in the page, with its time: C3.1
- external-dependency failure: a peer that sleeps is not woken by a read: existing: `PeerSubscriptions` only probes
- state transitions: a peer that comes back opens the page's channel again, which reads the list: phase B, C2.6
- observability: the peer's audit line names the device and the relaying daemon: C2.1

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **`SharedKind::Containers`** — the union of its payloads is `{ "level": "list", "own": true }`. Rejected: a second
  subscription type; ADR-0107 D11 decided on one.
- **`runs_here` in an engine's row** — a boolean each daemon says about itself: false when the engine reports "Docker Desktop"
  and the daemon is on Linux. The join keeps the row with `true`, and the other host gets `also_here: [<engine id>]`. Rejected:
  a guess in the page; it does not know the peer's system.
- **Who asked, on a relayed operation** — two headers on `/api/peer/command`, `x-ralphy-relayed-device` and
  `x-ralphy-relayed-by`, read only from a machine bearer, for the Engine class, the containers reads and a container shell;
  the audit event gains `relayed_by`.
  Rejected: fields in the payload; a page could write them.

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
- Branch: `feat/1436-containers-peers`. The parent creates it at Stage 0 with `git switch -c`, in this tree, from the closing
  commit of phase C.
- Worktree setup: one tree for the whole program, `C:/Dev/ralphy/.claude/worktrees/containers-1426`, so the incremental build stays warm. Every shell runs
  with `CARGO_TARGET_DIR` unset and `CARGO_BUILD_JOBS=4` (runs were killed for memory before).
- Shared runtime: a daemon that a test or a check starts uses a temporary `RALPHY_DAEMON_DIR` and port 0, and is stopped
  through its handle. Real engines are shared with the operator: every object a check makes has the label
  `ralphy.check=1426` and a name that starts with `ralphy-check-`, and is removed by its ID. Never touch another container,
  image, volume or network, never restart Docker Desktop, never run `wsl --shutdown`.
- Machine: never stop a process by its name; the operator's own daemon runs here. Never run `scripts/update-ralphy.ps1`,
  never restart the WSL peer daemon, never run `cargo clean`. Never print the environment: it holds real secrets.
- Commit style: one commit per stage, holding the code and its report
  `containers-1426-d-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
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
You are executing Stage {{N}} of Containers D: the containers of every peer (#1436).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/containers-1426-d.md` you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:/Dev/ralphy/.claude/worktrees/containers-1426/AGENTS.md`, `C:/Dev/ralphy/.claude/worktrees/containers-1426/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/containers-1426
Branch: feat/1436-containers-peers
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/containers-1426-d-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/containers-1426-d-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:/Dev/ralphy/.claude/worktrees/containers-1426/docs/plans/logs/containers-1426-d-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-containers-1426-d-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/containers-1426-d_reviewer_<seq>.md`, `<seq>` from `001` per run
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

- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`: Stage 1, Stage 2
- `crates/ralphy-daemon/src/peer/client/`: Stage 1, Stage 2
- `crates/ralphy-daemon/tests/containers/`: Stage 1, Stage 2

## End-to-end verification (after final stage)
First the Final gates, on the clean tree after the last stage: `python -B docs/plans/_containers_checks.py final`. Then
`verify-all`, which reads their logs. Then what no gate proves:

By hand, with a second scratch daemon in the WSL distro (its own `RALPHY_DAEMON_DIR` and port, never the operator's peer): the
Podman (3.4.4, rootless; the check of phase C) and Docker
containers of the distro show under the WSL host, Docker Desktop's engine shows once, a restart works, and a
log follow of a loop that writes 1,000 numbered lines has them all. When no scratch peer can be started, say so in the summary
and leave it to a person.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | The joined read and the shared peer subscription | judgment | extended | opus | 6/6 | `db7e43c01` | integrated | stage-1-report |
| 2 | Engine verbs, logs and shells on a peer | critical | extended | opus | 7/7 | `b1f064a25` | integrated | stage-2-report |
| 3 | Every host in the Containers tab | standard | standard | sonnet | 5/5 | `e5ed5ec11` | integrated | stage-3-report |

Review: `reports/containers-1426-d_reviewer_001.md`, `pass-with-fixes`; fixes in `0dcf51657` and `ae01d1b91`. At the last one the
Final gates (suite 5829), the doctests, `verify-all` and the browser check with Docker, `wslc` and a second daemon (112/112) are
green. The test of C3.5 has a new name: it covers two more states.

Real WSL peer (Podman 3.4.4 and Docker Desktop, two scratch daemons): logs, operations, shells, a peer that stops and returns, and
the idle cost pass. Docker Desktop was listed twice; the fix was proven in that same check.

Left for a person: a look at the view with the operator's own WSL peer, after both daemons run this version.

<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The joined read and the shared peer subscription
<!-- STAGE 1: tier-effort -->
**Tier:** judgment         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A shared mechanism of another feature moves, and the owner rule decides where an operation will go.
<!-- STAGE 1: size -->
**Size:** ~58k tokens (a floor: brief, listed files, `Read also`; ~18k of it is code the stages before this one write)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1436
<!-- STAGE 1: scope -->
**Scope:** the list and the details of every peer are answered by the page's daemon, and one upstream per peer feeds its pages
**Commit subject:** `feat(daemon): read the containers of every peer (#1436)`

<!-- STAGE 1: files -->
**Files:**
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md` - D17, how a relay gives the engine text
- `crates/ralphy-daemon/src/peer/subscription.rs` - split first (495 lines): the `machine` payload functions move out; then the
  new kind
- `crates/ralphy-daemon/src/peer/subscription/` - the split, the new kind, their tests
- `crates/ralphy-daemon/src/machine/fleet.rs` - takes the shared subscriptions
- `crates/ralphy-daemon/src/machine.rs` - the same (470 lines)
- `crates/ralphy-daemon/src/routes/shared.rs` - the one `PeerSubscriptions`
- `crates/ralphy-daemon/src/routes.rs` - its construction
- `crates/ralphy-daemon/src/peer/client.rs` - a longer read limit (467 lines: a child module when it grows)
- `crates/ralphy-daemon/src/peer/client/` - that read
- `crates/ralphy-daemon/src/routes/api_containers.rs` - the join, the forward of a detail read
- `crates/ralphy-daemon/src/routes/api_containers/` - (new) the peer side, when the file grows
- `crates/ralphy-daemon/src/containers.rs` - the hold of each peer while a page holds one
- `crates/ralphy-daemon/src/containers/` - the feed joins the peers' frames; `runs_here`
- `crates/ralphy-daemon/src/mux/kinds/containers.rs` - `own: true`
- `crates/ralphy-containers/` - `runs_here` from the engine's facts
- `crates/ralphy-daemon/tests/containers/` - two daemons
- `crates/ralphy-daemon/ui-tests/fixtures/` - `api-containers--fleet.json`

Read also: `crates/ralphy-daemon/src/peer/join.rs`, `crates/ralphy-daemon/src/routes/api_sessions/on_peer.rs`,
`crates/ralphy-daemon/tests/mux/machine_fleet.rs`.

<!-- STAGE 1: order -->
**Order of operations:**
1. Two commits that change no behavior: the split, and the move of `PeerSubscriptions` to the shared state.
2. The join follows `sessions_route`: `PeerJoin::ask`, `name_unanswered`, and a row for each peer, also for one that did not
   answer. Joined reads of details go to one peer: check the daemon ID, then forward the query and pass the status on.
3. The owner rule is a pure function over the rows (One-way doors); test it with the Windows and WSL pair.
4. The page's channel holds one subscription per peer; the linger of 30 s is the one `PeerSubscriptions` has. A frame of a peer
   goes out with its daemon ID.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 — a silent peer is named, and the others are listed · Proof: `nextest -p ralphy-daemon a_silent_peer_is_named_and_the_rest_is_listed`
- C1.2 — an engine two daemons reach is listed once, under its owner · Proof: `nextest -p ralphy-daemon an_engine_two_daemons_reach_is_listed_under_its_owner`
- C1.3 — a detail read is answered by the peer that hosts the engine · Proof: `nextest -p ralphy-daemon a_detail_read_is_answered_by_its_peer`
- C1.4 — two pages share one upstream, dropped after its linger · Proof: `nextest -p ralphy-daemon a_peer_is_read_only_while_a_page_holds_it`
- C1.5 — a peer without the route is a state, not an empty list · Proof: `nextest -p ralphy-daemon a_peer_without_the_route_says_so`
- C1.6 — `machine` and `containers` have a channel each on one peer · Proof: `nextest -p ralphy-daemon two_kinds_have_their_own_channel_to_a_peer`
Verify script: `docs/plans/containers-1426-d-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Engine verbs, logs and shells on a peer
<!-- STAGE 2: tier-effort -->
**Tier:** critical         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** extended       <!-- minimal | standard | extended -->
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A command crosses to another machine: it must run once, in the right place, and the record must say who
asked. It passes 60k because the four relays share one rule, who asked and where it runs, and one pair of daemons in the tests.
<!-- STAGE 2: size -->
**Size:** ~64k tokens (a floor: brief, listed files, `Read also`; ~14k of it is code the stages before this one write)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1436
<!-- STAGE 2: scope -->
**Scope:** an operation, a log follow and a shell for a peer's container run on that peer, with one audit line there
**Commit subject:** `feat(daemon): operate the containers of a peer (#1436)`

<!-- STAGE 2: files -->
**Files:**
- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md` - D11, only when the build differs
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs` - the relay, with who asked
- `crates/ralphy-daemon/src/routes/ws_command.rs` - no line here for a relayed Engine verb (phase A split this file)
- `crates/ralphy-daemon/src/routes/api_peer.rs` - Engine verbs are served here and never routed again
- `crates/ralphy-daemon/src/routes/audit_layer.rs` - the relayed line, in the child module of the phase C split
- `crates/ralphy-daemon/src/routes/audit_layer/` - that child module
- `crates/ralphy-daemon/src/audit/event.rs` - `relayed_by`
- `crates/ralphy-daemon/src/mux/kinds/containers/` - the logs level for a peer: its own channel
- `crates/ralphy-daemon/src/peer/client/` - only what the relay of a channel needs
- `crates/ralphy-daemon/src/routes/ws_session/relay.rs` - the fields of a container shell
- `crates/ralphy-daemon/src/routes/ws_session/peer_console.rs` - a container shell is relayed, for a WSL peer too
- `crates/ralphy-daemon/tests/containers/` - two daemons
- `crates/ralphy-daemon/src/tests/peer_session_query.rs` - the new relayed shape (406 lines)

Read also: `crates/ralphy-daemon/src/mux/kinds/machine/detail.rs`,
`crates/ralphy-daemon/src/routes/ws_command/registry_verbs.rs`, `crates/ralphy-daemon/tests/command_registry.rs`.

<!-- STAGE 2: order -->
**Order of operations:**
1. The relay copies `serve_registry_verb`: no `daemon`, or this one, is served here; a peer's goes to it without the `daemon`
   field. A timeout says that the result is unknown, and nothing is sent twice.
2. The peer reads the two headers only for the Engine class. Clip both, check the shape of the IDs, and write one line.
3. Logs: open the peer's channel for this one follow (`open_channel`, as `proxy_peer_command` does), pass each frame on, and
   close it when the page closes. A slow page slows the peer; no frame is dropped.
4. The shell: relay the open, and the close through `/api/sessions/close`, which reaches peers today. The 15 minutes count on
   the peer, where the page's daemon is the attached reader: drop that attachment when the page goes.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 — a relayed operation is audited once, on the peer, with who asked · Proof: `nextest -p ralphy-daemon a_relayed_operation_is_audited_once_on_the_peer`
- C2.2 — a peer never routes an Engine verb again · Proof: `nextest -p ralphy-daemon a_peer_serves_an_engine_verb_and_routes_it_nowhere`
- C2.3 — a log follow of a peer loses no line · Proof: `nextest -p ralphy-daemon a_log_follow_of_a_peer_loses_no_line`
- C2.4 — closing the page's channel ends the follow on the peer · Proof: `nextest -p ralphy-daemon closing_the_page_ends_the_follow_on_the_peer`
- C2.5 — a relay that times out is sent once and says the result is unknown · Proof: `nextest -p ralphy-daemon a_relay_that_times_out_is_sent_once`
- C2.6 — a shell on a WSL peer is relayed · Proof: `nextest -p ralphy-daemon a_container_shell_on_a_wsl_peer_is_relayed`
- C2.7 — a peer's engine text reaches a page and no bearer · Proof: `nextest -p ralphy-daemon the_words_of_a_peers_engine_reach_no_bearer`
Verify script: `docs/plans/containers-1426-d-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - Every host in the Containers tab
<!-- STAGE 3: tier-effort -->
**Tier:** standard         <!-- mechanical | standard | judgment | critical — see § Resource selection vocabulary -->
**Effort:** standard       <!-- minimal | standard | extended -->
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** The component already has a list of hosts with one row; this adds the states of the others.
<!-- STAGE 3: size -->
**Size:** ~45k tokens (a floor: brief, listed files, `Read also`; ~20k of it is code the stages before this one write)
**Depends on:** Stage 1, Stage 2
<!-- STAGE 3: items -->
**Items:** #1436
<!-- STAGE 3: scope -->
**Scope:** the tab shows each host with its engines or its reason, and every action goes to the right daemon
**Commit subject:** `feat(ade): the containers of every host (#1436)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-containers.ts` - the hosts, the last list of each, the frames by daemon
- `crates/ralphy-daemon/assets/ui/wb-containers-hosts.ts` - (new) pure: hosts, "no answer", "also reachable here"
- `crates/ralphy-daemon/assets/ui/wb-containers-view.ts` - the texts
- `crates/ralphy-daemon/assets/ui/wb-containers.part.html` - the host headers
- `crates/ralphy-daemon/assets/ui/wb-containers-actions.ts` - the daemon of an operation and a shell
- `crates/ralphy-daemon/assets/ui/wb-containers-detail.ts` - the daemon of the detail
- `crates/ralphy-daemon/assets/ui/wb-containers-logs.ts` - the daemon of the log
- `crates/ralphy-daemon/assets/ui/wb-containers-wire.d.ts` - the optional fields
- `crates/ralphy-daemon/assets/ui/wb-session-route.ts` - the daemon of a shell
- `crates/ralphy-daemon/assets/ui/styles/15-containers.css` - split first (479 lines): the detail pane moves to its own sheet; then the states of a host
- `crates/ralphy-daemon/ui-tests/` - `wb-containers-hosts.test.mjs` and the barrel
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` - the new hash
- `docs/design-system/container-row.md` - the host row and its states
- `docs/ARCHITECTURE.md` - §7 row: a peer's containers are built
- `tests/browser/containers/` - two hosts
- `changelog.d/1436.md` - (new) the fragment of this phase

Read also: `crates/ralphy-daemon/assets/ui/wb-fleet.ts`, `crates/ralphy-daemon/assets/ui/wb-peer-unanswered.ts`,
`crates/ralphy-daemon/ui-tests/wb-machine-peers.test.mjs`.

<!-- STAGE 3: order -->
**Order of operations:**
1. Run `ADE part`. Mockup 01: the WSL host, the row with no access, the notebook that did not answer.
2. Hosts follow the order and the names of the Projects sidebar (`fleetGroups`). A host with no answer keeps its last list out
   of sight and shows "no answer" with the age of that list; it never shows "no containers".
3. Read again only the daemon a dirty frame names when the route allows it (`?daemon=`); else read the joined list.
4. Two engines on two hosts can hold the same container name: the key of a row is daemon, engine and ID everywhere, the
   selection and the open tab included.
5. Run `Browser check` with a second scratch daemon as the peer: `containers-hosts.png` (01).

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 — a host with no answer shows the age of its last list · Proof: `ui-tests: a host with no answer shows the age of its last list`
- C3.2 — an engine reached from two hosts says so on the second · Proof: `ui-tests: an engine shown elsewhere says where`
- C3.3 — an operation, a log and a shell name the daemon of their container · Proof: `ui-tests: each action names the daemon of its container`
- C3.4 — one name on two hosts is two rows · Proof: `ui-tests: one container name on two hosts is two rows`
- C3.5 — a peer that needs an update says so · Proof: `ui-tests: a peer that answered without a list says what to do`
Verify script: `docs/plans/containers-1426-d-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** the operator looks at the view with the real WSL peer after both daemons run this version.
<!-- END STAGE 3 -->
---
