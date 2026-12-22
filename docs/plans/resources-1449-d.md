# Resources D (#1453): meters for every daemon of the local fleet - Staged Execution Plan

<!-- scaffolded 2026-12-22 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/resources-1449-d.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/resources-1449-d-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/resources-1449-d.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/resources-1449-d.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/resources-1449-d-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/resources-1449-d/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/resources-1449-d.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/resources-1449-d.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close resources-1449-d with end-to-end summary`, so the tree ends clean.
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
- Worktree root: `C:/Dev/ralphy/worktrees/` — `.gitignore` already ignores `/worktrees/`. The Ralphy guard
  hook refuses `git worktree add` from Bash: create a tree from PowerShell with backslash paths
  (`git worktree add C:\Dev\ralphy\worktrees\<tree-name> -b <new-branch> <base-commit>`).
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
- Reviewer: deep  # program of 9 PRs, 32 stages, a peer wire contract and native readers on three
  systems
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
`chore(plans): land resources-1449-d staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase D of the program `docs/plans/resources-1449.md` (epic #1449, issue #1453, ADR-0107 slice 1b: D1, D10, D11).
It starts from phase C's tip and builds on its layout: `ralphy-machine`, the daemon `machine` module
(`machine.rs`, `machine/wire.rs`), the `machine` channel kind (`mux/kinds/machine.rs`, open `{"level": "meter"}`,
frame `machine.meter {"daemons": [Entry]}`, golden `ui-tests/fixtures/machine-meter.json`), and the ADE modules
`wb-machine-store.ts`, `wb-machine-meter.ts` and their parts. Read phase C's `## Context` for the shapes.

Every machine header now shows its meter: each WSL distro and each peer of the **local fleet** (the descriptors in
the store's peers folder, `peer::read_store`). Three parts:

1. **One shared peer subscription** (D11), `crates/ralphy-daemon/src/peer/subscription.rs`: `PeerSubscriptions`,
   built from the shape of `PeerPollers` (`routes/ws_tree/peer_pollers.rs`) but on the peer socket-channel link
   (`peer/client/channel.rs` `open_channel`; P7 of the program: the file tree stays on `PeerPollers`). Key: (peer
   daemon id, `SharedKind`). `enum SharedKind { Machine }` is the closed set of kinds a peer subscription serves
   (#1436 adds `Containers`); `SharedKind::union(&[Value]) -> Value` is its payload rule (for `Machine`: the object
   with `level`, `own: true`, and `views` as the sorted union of the holds' `views` arrays, absent when none). A
   local reader calls `hold(peer, kind, payload) -> SubscriptionHold`, which gives a `watch::Receiver<PeerState>`;
   one upstream channel runs while at least one hold lives; when the union changes, the upstream channel is opened
   again with the new union; the upstream ends `linger` after the last hold drops (30 s in production; a
   constructor parameter, so a test runs it at 200 ms). `PeerState` is `Live(frame) | Disconnected | Unsupported`.
   An upstream `channel.closed` with reason "refused" is `Unsupported` and is not retried (P1: a peer that does not
   know the kind). A failed probe or dial, or `PeerEvent::Gone`, is `Disconnected`, retried every 15 s while held.
   The subscription only probes and dials (`peer/client.rs` `websocket` → `probe`); it never calls the nudge or a
   tunnel wake (`peer/nudge.rs`, `peer/tunnel.rs`), so a sleeping peer stays asleep and reads `Disconnected`.
2. **The meter joins the peers**, `crates/ralphy-daemon/src/machine/fleet.rs`: while at least one local `meter`
   channel is open, the machine module holds `SharedKind::Machine` with `{"level": "meter", "own": true}` on every
   peer of the store (re-read every 30 s and at each open). A `meter` open with `own: true` (what a main daemon
   sends) answers with the local entry only, so two daemons that are peers of each other never loop. A page's
   `meter` open (no `own`) gets one entry per daemon: `local`, then each peer by its daemon id, with `state` =
   "live" (its numbers), "disconnected" (no numbers, never the last ones: D1) or "unsupported" (no meter). A frame
   goes out when any entry changes. The main daemon writes the peer's numbers into its own frame, so no page type
   reads a peer's frame as the peer wrote it: `peer_reply_pin` does not change, and `PEER_PROTOCOL_VERSION` stays 7.
3. **The ADE** shows each state in each header: two bars, the word "Disconnected", or nothing. A WSL group (its
   environment starts with `WSL`) says "WSL virtual machine" in the meter's tooltip and the summary's title.

Out of scope: the `detail` level on a peer (phase F holds `views` on the same subscription), the Containers peers
(#1436), and moving the file tree onto the shared subscription (later, by the ADR).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C2.2 — a `meter` open with `own: true` answers the local entry only
- failure modes: C1.4, C2.3 — a refused open is `unsupported`; a dead or unreachable peer is `disconnected`, never its last numbers
- idempotency / retry: C1.5 — a disconnected peer is dialed again every 15 s while held; a refused one is not retried
- authorization: existing: the upstream carries the peer's bearer token (`peer/client.rs`); P2 for the local open
- concurrency / ordering: C1.1, C1.2 — two holds of one peer share one upstream; the union changes reopen it once
- data lifecycle: C1.3 — the upstream ends 30 s (the linger) after the last hold; nothing is stored
- external-dependency failure: C1.4, C2.3 — the peer is the outside party; its failures map to the two states
- state transitions: C3.1–C3.3 — live → disconnected → live, and unsupported, each shown in the header
- observability: existing: `tracing::debug!` on a failed peer socket (`peer/client/channel.rs`); the stage adds one `debug!` per upstream open and end

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The shared peer subscription** — shape: `peer::subscription::PeerSubscriptions`, key (peer, `SharedKind`),
  `hold(peer, kind, payload)`, union per kind, 30 s linger, on the socket-channel link. Rejected: extending
  `PeerPollers` — it is an HTTP long poll shaped for tree paths, with no linger (P7 of the program).
- **`own: true` on the meter open** — shape: a field of the open payload that limits the answer to the daemon's own
  machine. Rejected: a peer that also forwards its own peers — two daemons that list each other would loop.
- **Entry `state` words** — shape: "live" | "disconnected" | "unsupported", in `machine.meter` entries and in the
  golden fixture `machine-meter--fleet.json`. Rejected: an absent entry for an unsupported peer — the page could
  not tell "no meter" from "not read yet".

## Alternatives considered
- One stage for the subscription and the join. Rejected: the subscription is the piece #1436 and the remote
  observer reuse, so it ships with its own tests and its own commit before any user of it.

## Global conventions
Stage gates: while working, run only the stage's named proofs (`cargo nextest run -p <crate> --locked -E
  'test(<name>)'`, `node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`). Before the commit, the whole
  suite of each crate the stage changed (Known traps). After the commit, the verify script runs ONE
  `cargo run -q -p xtask -- gate --fast` (8–14 min on Windows: every lint row, clippy for Linux through
  `cargo-zigbuild`, the UI suite, the daemon's source pins); a stage that changes macOS code also runs
  `cargo clippy --target x86_64-apple-darwin -p <crate> --locked --all-targets -- -D warnings` with
  `CARGO_TARGET_DIR=target/mac-clippy` (the target is installed; nothing links, so no SDK is needed). Then the proof
  runs: `cargo nextest run -p <crate> --locked --retries 2`. At integration the parent re-runs the proofs
  (`STAGED_PLAN_PROOFS_ONLY=1`) but not the gate when the stage's gate log at the same commit is green (the operator
  approved this on 2026-12-06); a cherry-picked stage keeps the full gate.
- Final gates: `cargo run -q -p xtask -- gate --fast`, then the Windows suite `cargo nextest run --workspace --locked
  --retries 2` and `cargo test --doc --workspace --locked`, then `cargo run -q -p xtask -- changelog --check`
  (AGENTS.md: the local run is the only Windows test before a merge; a pull request runs the Linux suite).
- Known traps:
  - Size: a `.rs`, `.ts`, `.html` or `.mjs` file has at most 500 lines; a `.rs` or `.ts` line at most 100 characters.
    A file a stage grows near the cap is split first, in its own commit that changes no behavior (ADR-0022; ADE
    modules by ADR-0073), with the subject `refactor(<crate>): split <file> by <responsibility>`. New tests go into
    a new sibling file when the old one is near the cap. Measure with `wc -l` first.
  - Complexity: a production function scores at most 10 (`cargo run -q -p xtask -- complexity --check --base main`;
    oxlint for TypeScript); no new exception line.
  - Rust baseline (AGENTS.md): no `unwrap`/`expect` on a recoverable path, no `let _ =` on a `Result`, lowercase
    errors with `.context()`; a closed set is an `enum` matched exhaustively. `unsafe_code` is denied in the
    workspace: each FFI call site carries `#[expect(unsafe_code, reason = "...")]` and a `// SAFETY:` line, as
    `ralphy-proc-util` does today.
  - Platform code: a parser of system data (`/proc` text, a `sock_diag` dump, `pcblist_n` records, a recorded
    Windows table) is a pure function compiled on every platform, so the Windows suite runs the Linux and macOS
    parsers on recorded data in `tests/fixtures/`. Only the native call is behind `#[cfg(...)]`. A native read is
    checked by the one `#[ignore]` probe of the crate (`tests/probe.rs`, program P11), which a person runs on
    that system; extend that test, never add a second ignored test.
  - Every new test is seen red alone: one production mutation, only the new test fails, revert, and a line `red:
    <file> <mutation> fails <test>` in the commit body.
  - Before the commit, run the whole suite of each crate the stage changed (`cargo nextest run -p <crate> --locked
    --retries 2`, and `-p xtask` when a ratchet moved): a registry pin slipped before when only the named proofs ran.
  - Load-flaky tests fail under parallel load and pass alone, on `main` too: `tests::console_usage::*`,
    `repo_facts_reads`, the mux flood test, the UI tests of `worktree.add`, Run scripts and `wb-console-frames`.
    `--retries 2` absorbs them; name one that passed only on a retry in the report.
  - Ratchets that a new module, reply or verb moves: `reply_fields` (`FLAT_REPLIES`), `failure_free_text`,
    `markup_bindings`, the source pins of `src/tests/shell_modules.rs` (a new ADE module), `peer_reply_pin` (a page
    type it lists moves its hash; `PEER_PROTOCOL_VERSION` stays 7), `every_kind_is_read_from_its_name`
    (`mux/kinds.rs`), `vendored_files_match_the_manifest`, `every_ui_test_file_is_imported_by_the_barrel`.
  - ADE: a new `.ts` module, never `.js`; `import type`; the markup holds bindings only; a reply is typed through
    `apiFetch` and a socket frame through `socketFrame` (`wb-api.ts`); no `any`, no cast; a new `*.test.mjs` runs
    only when `ui-tests/index.mjs` imports it and a new component is listed in `MODULE_COMPONENTS`
    (`ui-tests/harness-components.mjs`); a new component or icon gets its `docs/DESIGN-SYSTEM.md` entry first; UI
    text follows ADR-0065 §10; names and paths of processes go through `wb-html.ts` as text; jscpd fails a new
    duplicated block. The class prefix `meter-*` belongs to the Spend bars: the header meter uses `machine-meter-*`.
  - Text a user reads never cites an ADR or an issue and uses plain, literal English; cite the ADR in a `//` comment.
  - A changelog fragment `changelog.d/<issue>.md` per phase (`changelog.d/README.md`); a refactor is `kind: internal`.
  - Line endings: write every file with LF; CRLF failed oxfmt before (a CRLF copy under `eol=lf`: `git rm --cached
    <f>` then `git checkout <f>`). Write files with the editor tool, never a Bash heredoc. When `oxfmt` fails, the
    first command of its log without `--check` writes the format.
  - Judge a command by its exit code, never through `| tail`. `gh` in Bash: `unset GH_TOKEN` first.
  - Never stop a process by its name: the operator's own daemon runs on this machine, and a WSL peer daemon runs in
    WSL. Stop only a PID your script started. Never run `scripts/update-ralphy.ps1` and never restart the WSL peer.
    A daemon a check starts uses a scratch store (`RALPHY_DAEMON_DIR` set to a temp dir) and port 0.
  - Disk: each tree's `target/` grows to about 30 GB. The parent deletes an integrated stage tree's `target/` before
    it removes the tree.
  - Subagents read the AGENTS.md of the session start: this list carries the rules that matter here.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**daemon**, **peer**, **local
  fleet**, **socket channel**, **memory state**, **engine container**, **process registry**, **attention request**,
  **detached fence**). No command line and no environment of any process is read (no `cmdline`, `environ`,
  `KERN_PROCARGS2`, `ProcessCommandLineInformation`). No spawned process reads a machine fact (no `Command::new` in
  `ralphy-machine`). No privilege is asked for. No action on another process. A value the system does not let Ralphy
  read is unknown, shown as "—" with a tooltip, never 0. `sysinfo` is never a dependency. The public Rust API of each
  crate keeps its paths (add or re-export, never move). Where the code and ADR-0107 differ, the ADR wins unless the
  program's `## Context` records a decision (`docs/plans/resources-1449.md`).
- Commit style: one commit per stage, holding the code and its report
  `resources-1449-d-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: phase D runs in its phase tree on branch `feat/1453-peer-meters` (the program's `## Context` names
  its base). The plan and verify scripts are tracked, so every tree has them. An isolated stage gets its own worktree
  of the phase tree's `HEAD` under the Worktree root. Every shell in a tree runs with `CARGO_TARGET_DIR` unset (the
  verify scripts set it to `<tree>/target`), so two trees never share a target dir. No other setup.
- Shared runtime: no test binds a fixed port: a daemon or a fake peer a test starts binds `127.0.0.1:0`, with its own
  temp `RALPHY_DAEMON_DIR` or store, and is stopped through its handle. No proof touches `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Resources D (#1453): meters for every daemon of the local fleet.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/resources-1449-plan/docs/plans/resources-1449-d.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/resources-1449-plan
Branch: feat/1453-peer-meters
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11 (win32), Git Bash for shell commands  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/resources-1449-d-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/resources-1449-d-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/docs/plans/logs/resources-1449-d-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-resources-1449-d-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/resources-1449-d_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/peer/subscription.rs`, `peer/subscription/tests.rs` (new) | 1 |
| `crates/ralphy-daemon/src/peer.rs` | 1 |
| `crates/ralphy-daemon/src/machine.rs`, `machine/fleet.rs`, `machine/wire.rs` | 2 |
| `crates/ralphy-daemon/src/mux/kinds/machine.rs`, `src/routes.rs`, `routes/shared.rs` | 2 |
| `crates/ralphy-daemon/tests/mux/machine_fleet.rs` (new), `tests/mux/main.rs` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-machine-*`, `wb-fleet.ts` | 3 |

## End-to-end verification (after final stage)
- Manual, by the operator: the Projects tree with the WSL peer and the Mac peer shows a meter in each header; the
  WSL tooltip says "WSL virtual machine"; stopping the Mac's daemon turns its header to "Disconnected" within 20 s;
  a sleeping WSL distro is not started by the page. Compare with `docs/design-system/resources/01-header-meters.png`.
  A daemon a check starts uses a scratch store; never restart the operator's WSL peer.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | One shared peer subscription with a 30 s linger | judgment | extended | opus | 6/6 | d64f234e3 | green | stage-1 report |
| 2 | The meter level joins the peers | judgment | extended | opus | 5/5 | a1f9bc619, 8236d8efc | green | stage-2 report |
| 3 | Peer header states in the ADE | standard | standard | sonnet | 4/4 | e63128d97 | green | stage-3 report |

Run serially in the session tree (operator ruling of 2026-12-22). Parent rulings: the fleet golden is
`machine-meter--fleet.json` (a variant name the shared-reply ratchet reads) with a reader in the UI tests; Stage 3
extends the `machine` store (phase C built no meter component). Reviewer (deep) and re-review: `pass-with-fixes`,
`docs/plans/reports/resources-1449-d_reviewer_001.md`; fixes `5547dbbd5` (a peer silent for 10 s reads as
disconnected), `c4a8b1b0e` (the peer's own numbers in the golden), `4e79bbc99` (a heartbeat restarts the limit).
Final gates: `gate --fast` green at `4e79bbc99`; Windows suite 5109 passed, doctests ok and `verify-all` 3/3 at
`c4a8b1b0e`; the daemon suite 2166 passed at `4e79bbc99`. Left for a person: the manual check with the WSL and
Mac peers (meter per header, "WSL virtual machine", "Disconnected" within 20 s of stopping the Mac's daemon, a
sleeping distro not started), and a follow-up for phase F: prove that a change of the union reopens the upstream.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - One shared peer subscription with a 30 s linger
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Concurrency with holds, a linger, reconnection and a payload union over real peer sockets; #1436
  and the remote observer reuse this contract.
<!-- STAGE 1: size -->
**Size:** ~25k tokens (`peer_pollers.rs`, `peer/client/channel.rs`, `peer/client/diagnose.rs`, `websocket` of `peer/client.rs`, `tests/mux/peer_channel.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1453 (D11)
<!-- STAGE 1: scope -->
**Scope:** A daemon holds one subscription per peer and kind while a local reader holds it, sends the union of the
  holds' payloads, and drops it after the linger.
**Commit subject:** `feat(daemon): one shared subscription per peer and kind (#1453)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/peer/subscription.rs` - (new) `PeerSubscriptions`, `SharedKind`, `SubscriptionHold`,
  `PeerState`, the union, the linger and the 15 s retry
- `crates/ralphy-daemon/src/peer/subscription/tests.rs` - (new) proofs C1.x; the peer is the daemon router
  (`crate::routes::router` on `127.0.0.1:0`, built as in `src/tests/vault_on_peer.rs`), or a stand-in that refuses
  opens
- `crates/ralphy-daemon/src/peer.rs` - `pub(crate) mod subscription;` (424 lines; one line)

<!-- STAGE 1: order -->
**Order of operations:**
1. Write `peer/subscription/tests.rs` from the checks; the count of upstream channels is read through a `#[cfg(test)]
   fn upstreams(&self) -> usize` (as `Observers::running` is); see them fail.
2. Write `subscription.rs` until they pass; grep it for `nudge` and `wake` (C1.6).

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(two_holds_of_one_peer_share_one_upstream)'`
Claim: two holds of `Machine` on one peer make exactly 1 upstream channel
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_machine_union_merges_the_views)'`
Claim: `SharedKind::Machine.union` of `views` ["b"] and ["a", "b"] gives `views` ["a", "b"] and keeps `own: true`
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_upstream_ends_after_the_linger)'`
Claim: with a 200 ms linger, the upstream still runs 100 ms after the last hold drops and is gone after 400 ms
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_refused_open_is_unsupported_and_not_retried)'`
Claim: a peer that refuses the open gives `PeerState::Unsupported` and no second open
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(an_unreachable_peer_is_disconnected_and_dialed_again)'`
Claim: a peer with no listener gives `PeerState::Disconnected` and is dialed again after the retry delay
- C1.6 · Proof: `V.assert_grep_zero(r'nudge|wake', ['crates/ralphy-daemon/src/peer/subscription.rs'])`
Claim: `peer/subscription.rs` calls no nudge and no wake
Verify script: `docs/plans/resources-1449-d-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The meter level joins the peers
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Changes the wire shape of the `meter` level that the page and peers read; the `own` rule prevents
  a loop between two daemons.
<!-- STAGE 2: size -->
**Size:** ~28k tokens (`machine.rs`, `machine/wire.rs`, `mux/kinds/machine.rs`, `peer/subscription.rs`, `tests/mux/peer_channel.rs`, `tests/mux/machine.rs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1453 (meter of the local fleet)
<!-- STAGE 2: scope -->
**Scope:** A page's `meter` channel gets one entry per daemon of the local fleet, each live, disconnected or
  unsupported, and a peer's `own` open gets its own entry only.
**Commit subject:** `feat(daemon): the machine meter carries every daemon of the local fleet (#1453)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/src/machine/fleet.rs` - (new) holds `SharedKind::Machine` on each peer while a meter reader is
  open; joins their entries
- `crates/ralphy-daemon/src/machine.rs` - the module owns the fleet join; `start_native` takes the peers folder and
  this daemon's `SelfRef` data
- `crates/ralphy-daemon/src/machine/wire.rs` - `Entry.state` gains "disconnected" and "unsupported"
- `crates/ralphy-daemon/src/mux/kinds/machine.rs` - `own: true` answers the local entry only; otherwise the fleet
- `crates/ralphy-daemon/src/routes.rs` - the `Machine::start_native(...)` line gets its arguments (stays under 500)
- `crates/ralphy-daemon/src/routes/shared.rs` - only if the machine needs a value the router builds later
- `crates/ralphy-daemon/tests/mux/machine_fleet.rs` - (new) two daemons, a refusing stand-in, a dead peer
- `crates/ralphy-daemon/tests/mux/main.rs` - `mod machine_fleet;`
- `crates/ralphy-daemon/ui-tests/fixtures/machine-meter--fleet.json` - (new) golden frame with one entry of each state
  (parent ruling 2026-12-22: named as a variant of `machine-meter`, so the shared-reply ratchet reads it)
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` - (parent ruling) one test reads
  `fixture("machine-meter--fleet")` and asserts one entry of each state word

<!-- STAGE 2: order -->
**Order of operations:**
1. Write `tests/mux/machine_fleet.rs` from the checks (the peer daemon as in `tests/mux/peer_channel.rs` `peer()`, its
   descriptor written into the main daemon's peers folder with `peer::write_descriptor`); see them fail.
2. Write `machine/fleet.rs` and the kind changes until they pass; write the golden fixture with `UPDATE_GOLDEN=1`.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_meter_carries_the_local_daemon_and_its_peer)'`
Claim: a page's meter channel on a main daemon with one live peer gets 2 entries: "local" and the peer's daemon id,
    both "live"
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(an_own_meter_open_answers_the_local_entry_only)'`
Claim: a meter open with `own: true` gets 1 entry, "local", even with a peer in the store
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_stopped_peer_turns_disconnected_with_no_numbers)'`
Claim: a peer whose daemon stops turns to "disconnected" with `cpu` and `memory` null within 20 s
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_peer_that_refuses_machine_is_unsupported)'`
Claim: a stand-in peer that refuses `machine` is "unsupported"
- C2.5 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_fleet_meter_frame_keeps_its_shape)'`
Claim: the fleet frame matches the golden `machine-meter--fleet.json`
Verify script: `docs/plans/resources-1449-d-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - Peer header states in the ADE
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Extends phase C's store and component with three states and one tooltip rule; the frame shape is
  fixed by Stage 2's fixture.
<!-- STAGE 3: size -->
**Size:** ~22k tokens (the machine store, component and parts, `wb-fleet.ts`, the C ui-test, the meter page)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1453 (ADE)
<!-- STAGE 3: scope -->
**Scope:** Each peer header shows its bars, "Disconnected", or no meter, and a WSL header says the load is the WSL
  virtual machine's.
**Commit subject:** `feat(ade): the meter of each peer header (#1453)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` - entries by daemon id for every group; the three states
- (parent ruling 2026-12-22) no `wb-machine-meter.ts`: phase C built no component, the `machine` store holds the
  view methods (`markup_bindings` forbids a component reading outer `x-for` names); the state of a group's meter
  and the WSL tooltip go into `wb-machine-store.ts`
- `crates/ralphy-daemon/assets/ui/wb-machine-meter.part.html` - the "Disconnected" word, bindings only
- `crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html` - the WSL title, bindings only
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css` - the disconnected word
- `crates/ralphy-daemon/ui-tests/wb-machine-peers.test.mjs` - (new) proofs C3.x, fed with `machine-meter--fleet.json`
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file
- `docs/design-system/machine-meter.md` - the three states of a peer header
- `changelog.d/1453.md` - (new) `kind: feature`: the meter of every machine of the local fleet

<!-- STAGE 3: order -->
**Order of operations:**
1. Add the states to `design-system/machine-meter.md`.
2. Write `wb-machine-peers.test.mjs` from the checks; see it fail.
3. Extend the store, component, parts and CSS until it passes; add the changelog fragment.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `node --test --test-reporter=spec --test-name-pattern "a live peer header shows its two bars" crates/ralphy-daemon/ui-tests`
Claim: a "live" peer entry gives its header two bars with the peer's numbers
- C3.2 · Proof: `node --test --test-reporter=spec --test-name-pattern "a disconnected peer header shows Disconnected" crates/ralphy-daemon/ui-tests`
Claim: a "disconnected" peer entry shows the word "Disconnected" and no bar
- C3.3 · Proof: `node --test --test-reporter=spec --test-name-pattern "an unsupported peer header shows no meter" crates/ralphy-daemon/ui-tests`
Claim: an "unsupported" peer entry shows no meter and no error text
- C3.4 · Proof: `node --test --test-reporter=spec --test-name-pattern "a WSL header names the WSL virtual machine" crates/ralphy-daemon/ui-tests`
Claim: a group whose environment is "WSL: Ubuntu" has a meter tooltip that says "WSL virtual machine"
Verify script: `docs/plans/resources-1449-d-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** the operator's check in `## End-to-end verification`
<!-- END STAGE 3 -->
---
