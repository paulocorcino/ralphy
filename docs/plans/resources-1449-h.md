# Resources H (#1457): the listening TCP ports - Staged Execution Plan

<!-- scaffolded 2026-12-22 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/resources-1449-h.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/resources-1449-h-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/resources-1449-h.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/resources-1449-h.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/resources-1449-h-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/resources-1449-h/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/resources-1449-h.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/resources-1449-h.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close resources-1449-h with end-to-end summary`, so the tree ends clean.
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
`chore(plans): land resources-1449-h staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase H of the program `docs/plans/resources-1449.md` (epic #1449, issue #1457, ADR-0107 D4, D5, D16; ADR-0105
D19). The sub-tab Ports of the Resources tab lists the listening TCP sockets of one machine, read when the
sub-tab opens and then every 10 s, and only while it is open. Each row: the port, where it listens (this machine
only, or the whole network), who it belongs to (the rule of phase G), the process and its PID, and one action.

It builds on phases C (the crate `ralphy-machine`, the daemon's machine module), F (the `detail` level of the
`machine` socket channel with the view on screen as its payload, the Resources tab and its sub-tab frame), G (the
"Belongs to" rule: console from the process registry by PID and `StartTime`, engine container from the cgroup,
operating system service; and the Top consumers table) and B (the `process` module of `ralphy-proc-util`). Those
phases were planned in parallel with this one. **Before launching Stage 1, the parent re-reads the final layout of
C, F and G** (`git ls-files crates/ralphy-machine crates/ralphy-daemon/src/machine* crates/ralphy-daemon/assets/ui |
grep -i -e machine -e resources`) and corrects the paths of this plan's `Files:` lists to it. A file name that
drifted (the module of the Belongs to rule, the frame type of `detail`, the Resources tab markup) is a consequence,
not a design choice; a missing piece (no `detail` level, no Belongs to rule) is a STOP.

Sources (ADR-0107 D5; measured in `docs/research/host-resources-0107/`):
- Windows: `GetExtendedTcpTable` with `TCP_TABLE_OWNER_MODULE_LISTENER`, IPv4 and IPv6 (0.08–0.15 ms), and
  `GetOwnerModuleFromTcpEntry` / `GetOwnerModuleFromTcp6Entry` for the service of a socket (13 of 18 named without
  administrator; a protected process gives error 5, shown as "—"). No process handle is needed.
- Linux: one `NETLINK_SOCK_DIAG` `SOCK_DIAG_BY_FAMILY` dump of TCP v4 and v6 in state LISTEN (0.9 ms), with the
  uid, the inode and `INET_DIAG_CGROUP_ID` (attribute 21, kernel 5.8 or later) of every socket, root's included.
  The cgroup id maps to a path by one walk of `/sys/fs/cgroup` keyed by inode (on cgroup v1 hybrid, under
  `/sys/fs/cgroup/unified`); the path of a systemd service names its unit. The PID of a socket is known only for
  the daemon's own user (the socket inodes of its own processes); for another user it is "—". Kernel 5.4 (the
  Ubuntu 20.04 peer) has no attribute 21: there the owner is "—" with a tooltip. The structs of `inet_diag` are not
  in `libc`: the crate declares the few it needs, with the kernel header named in a `//` comment.
- macOS: `sysctlbyname("net.inet.tcp.pcblist_n")` (0.05 ms) gives every socket with `so_last_pid`, `so_e_pid` and
  `so_uid`, root's included. The record layout (`xinpgen`, `xsocket_n`, `xinpcb_n`, `xtcpcb_n`, tagged by
  `xgn_kind` and `xgn_len`) is private: the crate declares it from XNU `xnu-8019.41.5` (macOS 12), checks each
  record's length before it reads it, skips an unknown kind, and stops with "—" on a short record. Any symbol that
  may go away is looked up at run time, never linked. A socket that launchd opened for an on-demand job shows pid 1.

The action of a row follows ADR-0105 D19 (ADR-0107 D16 defers to it): "Open" is a link to
`http://localhost:<port>` when the page's own address is a loopback name and the machine is the daemon the page
talks to; every other row offers "Copy address" (`<host>:<port>`), through the clipboard contract of
`docs/WORKBENCH-BUILD-GUIDE.md`. A port of a peer never gets "Open" (it waits for ADR-0090 `port.preview` on a peer).

"Belongs to" for a port reuses G's rule over the socket's PID; the service comes first from the socket itself
(the owner module on Windows, the unit of the socket's cgroup on Linux), then from the PID (G's service lookup).
The container that publishes a port comes from the Containers module of ADR-0105 when it exists; it does not exist
yet (#1426), so such a port shows the engine's own process (`com.docker.backend`, `wslrelay`), as the issue says.

Out of scope: UDP and established connections (ADR-0107 out of scope), per-socket bytes, "Open" for a peer's port,
any action on the process.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.2, C1.4, C2.2 — a table or record shorter than its header gives a reason, never a read past the buffer
- failure modes: C1.5, C2.3 — no cgroup id (kernel 5.4) or an unknown record kind gives "—" with a reason; the other rows stay
- idempotency / retry: not in scope — each read is a fresh snapshot; a failed read shows "—" until the next 10 s read
- authorization: existing: the `machine` channel's open rule (program decision P2); no new route
- concurrency / ordering: C3.2 — the ports hold exists only while a page shows the sub-tab; two pages share the one sampler hold (phase A)
- data lifecycle: not in scope — nothing is stored; each frame replaces the last
- external-dependency failure: C1.5, C2.3 — the kernel and the OS calls are the dependencies; a failed call is "—" for that read
- state transitions: C3.1, C3.2 — sub-tab opened → read once, then every 10 s → sub-tab left → reads stop
- observability: existing: the machine module's `tracing` warning for a failed read (phase C); no new log

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **Private macOS record layout declared in the crate** — shape: `#[repr(C)]` mirrors of `xinpgen`, `xsocket_n`,
  `xinpcb_n`, `xtcpcb_n` from `xnu-8019.41.5`, read only after a length check. Rejected: `netstat -anv` — a spawned
  process (ADR-0107 D5 forbids it) whose text format is not a contract either.
- **Linux `inet_diag` structs declared in the crate** — shape: `inet_diag_req_v2`, `inet_diag_msg` and the
  attribute header, from `include/uapi/linux/inet_diag.h`. Rejected: a netlink crate — a new dependency for three
  structs the kernel ABI keeps stable.
- **One action per row** — shape: "Open" (link) when the page's address is loopback and the machine is the page's
  daemon, else "Copy address". Rejected: both buttons on every local row — the mockup `06-ports.png` shows one.

## Alternatives considered
- One stage per platform reader, with the daemon and the ADE in one stage: rejected — the daemon wiring and the
  ADE sub-tab read different code (the channel and the frame vs. the Alpine component and its markup) and together
  pass ~60k tokens.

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
  `resources-1449-h-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: phase H runs in its phase tree on branch `feat/1457-ports` (the program's `## Context` names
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
You are executing Stage {{N}} of Resources H (#1457): the listening TCP ports.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/resources-1449-plan/docs/plans/resources-1449-h.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/resources-1449-plan
Branch: feat/1457-ports
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11 (win32), Git Bash for shell commands  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/resources-1449-h-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/resources-1449-h-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/docs/plans/logs/resources-1449-h-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-resources-1449-h-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/resources-1449-h_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-machine/src/ports.rs` (new) | 1 |
| `crates/ralphy-machine/src/ports/macos.rs` (new in 1 as a stub) | 1, 2 |
| `crates/ralphy-machine/Cargo.toml` | 1 |
| `crates/ralphy-proc-util/src/process.rs` | 1 |
| `crates/ralphy-daemon/src/machine/ports.rs` (new) | 3 |
| `crates/ralphy-daemon/src/machine/detail.rs` (phase F) | 3 |
| `crates/ralphy-daemon/assets/ui/wb-resources-ports.ts` (new) | 4 |
| `docs/DESIGN-SYSTEM.md` | 4 |

## End-to-end verification (after final stage)
- Manual, by a person before the pull request: on the operator's Mac (macOS 12, Intel) the Ports sub-tab of that
  peer lists port 22 with pid 1 (launchd) and the root sockets with their PID; on the Ubuntu 20.04 peer (kernel
  5.4) every port shows "—" in "Belongs to" with the tooltip about the kernel; a manual run of the release workflow
  (`gh workflow run release.yml --ref feat/1457-ports`) is green on Linux and macOS.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | Listening sockets on Windows and Linux | judgment | extended | opus | 7/7 | 0b0e1d1ee | integrated | stage-1 report |
| 2 | Listening sockets on macOS | judgment | extended | opus | 3/3 | 2e5c18f1b | integrated | stage-2 report |
| 3 | The ports view of the machine channel | standard | extended | opus | 5/5 | ebf189526 | integrated | stage-3 report |
| 4 | The Ports sub-tab | standard | standard | sonnet | 5/5 | 29e369c9f | integrated | stage-4 report |
| review | Deep reviewer, pass-with-fixes; notes 5, 7, R2 open | - | - | opus | - | 23f4d2881..9742ee2db | closed | h_reviewer_001.md |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - Listening sockets on Windows and Linux
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** FFI over two OS tables and a netlink dump with hand-declared structs; the length checks and the
  unknown-owner rules are the correctness risk.
<!-- STAGE 1: size -->
**Size:** ~38k tokens (estimate: ADR-0107, research, phase B and C files)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1457
<!-- STAGE 1: scope -->
**Scope:** `ralphy-machine` reads the listening TCP sockets on Windows and Linux, with where each listens, its PID
  when the system gives it, and its service or cgroup unit.
**Commit subject:** `feat(machine): read the listening TCP sockets on Windows and Linux (#1457)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-machine/src/ports.rs` - (new) `Listener {port, address, reach, pid, uid, service, unit}`, `Reach
  {ThisMachine, Network}`, each unknown field with its reason; `read()` dispatches by platform
- `crates/ralphy-machine/src/ports/windows.rs` - (new) `GetExtendedTcpTable` v4/v6 + owner module; the parser of the
  table bytes is a pure function compiled everywhere
- `crates/ralphy-machine/src/ports/linux.rs` - (new) the `sock_diag` dump, its parser (pure), the cgroup id → path map
- `crates/ralphy-machine/src/ports/macos.rs` - (new) a stub that returns no row and the reason "not read on this
  system yet"; Stage 2 replaces it
- `crates/ralphy-machine/src/ports/tests.rs` - (new) proofs C1.1–C1.6 over the fixtures
- `crates/ralphy-machine/src/lib.rs` - `pub mod ports;`
- `crates/ralphy-machine/Cargo.toml` - `windows-sys` features `Win32_NetworkManagement_IpHelper`,
  `Win32_Networking_WinSock`
- `crates/ralphy-machine/tests/fixtures/ports/` - recorded data: a Windows table (bytes), a `sock_diag` dump with and
  without attribute 21, a `/sys/fs/cgroup` listing
- `crates/ralphy-proc-util/src/process.rs` - `socket_inodes(pid)` (Linux): the socket inodes of one process of the
  daemon's user, so no `/proc` walk lives outside the `process` module (phase B ratchet)
- `Cargo.lock` - consequence of the new features
- `crates/ralphy-machine/tests/probe.rs` - (parent ruling 2026-12-23, program P11) the one ignored test of the crate calls a plain
  helper `probe_ports_on_this_machine`; no new `#[ignore]` test, `IGNORED_TESTS` stays 16

<!-- STAGE 1: order -->
**Order of operations:**
1. Record the fixtures with a throwaway test that is never committed (parent ruling 2026-12-23: program P11 and
   privacy): it writes the raw Windows table of this machine, and in WSL the `sock_diag` dump, never by
   restarting the WSL peer (a scratch target dir inside WSL). Keep only listening rows. Then replace every
   address that is not a wildcard or a loopback with a documentation address (`192.0.2.x`, `2001:db8::x`),
   and every PID and uid with a made-up one, keeping the byte layout; the report says what was replaced.
2. Write the tests C1.1–C1.6 from the checks; see them fail.
3. Write `ports.rs`, the two readers and `socket_inodes` until they pass.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(windows_table_gives_each_listener_and_its_reach)'`
Claim: the recorded Windows table gives every listening port with its PID, and 0.0.0.0 and :: rows are `Network` while
    127.0.0.1 and ::1 rows are `ThisMachine`
- C1.2 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_short_windows_table_gives_no_row)'`
Claim: a Windows table whose row count exceeds its byte length gives no row and the reason "short table"
- C1.3 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(sock_diag_dump_gives_each_listener_and_its_unit)'`
Claim: the recorded `sock_diag` dump gives each LISTEN socket with its uid, and the cgroup path
    `/system.slice/ssh.service` names the unit `ssh.service`
- C1.4 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_truncated_sock_diag_message_stops_the_parse)'`
Claim: a `sock_diag` message whose length field passes the buffer end stops the parse with the rows read before it
- C1.5 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_kernel_without_cgroup_id_gives_an_unknown_owner)'`
Claim: a dump with no attribute 21 (kernel 5.4) gives every row an unknown unit with the reason "this kernel does not
    name the owner"
- C1.6 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(only_own_user_sockets_get_a_pid)'`
Claim: a socket whose inode is among the daemon user's process sockets gets that PID; another uid's socket gets an
    unknown PID
- C1.7 · Proof: `cargo nextest run -p ralphy-proc-util --locked --retries 2 -E 'test(a_socket_fd_link_gives_its_inode)'`
Claim: the fd link `socket:[4242]` gives inode 4242 and `pipe:[17]` gives none (the pure part of `socket_inodes`,
    compiled on every platform)
Verify script: `docs/plans/resources-1449-h-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Listening sockets on macOS
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A private, tagged kernel record layout read with length checks; a wrong offset reads garbage
  silently, so the fixture and the short-record case carry the stage.
<!-- STAGE 2: size -->
**Size:** ~24k tokens (estimate: research, Stage 1 files, XNU notes)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1457
<!-- STAGE 2: scope -->
**Scope:** `ralphy-machine` reads the listening TCP sockets on macOS from `net.inet.tcp.pcblist_n`, with the PID of
  every socket, root's included.
**Commit subject:** `feat(machine): read the listening TCP sockets on macOS (#1457)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-machine/src/ports/macos.rs` - the `pcblist_n` reader; the record walk is a pure function compiled
  everywhere; `sysctlbyname` behind `#[cfg(target_os = "macos")]`
- `crates/ralphy-machine/src/ports/macos_tests.rs` - (new) proofs C2.1–C2.3
- `crates/ralphy-machine/tests/fixtures/ports/macos/` - a recorded `pcblist_n` buffer and a copy cut inside a record

<!-- STAGE 2: order -->
**Order of operations:**
1. Build the fixture from the XNU layout (parent ruling 2026-12-23: a recorded `pcblist_n` buffer holds every
   connection of the Mac, with its remote addresses, so no stage reaches the Mac): name the XNU header and
   version of each struct, use documentation addresses and made-up PIDs, and say so in the report.
2. Write C2.1–C2.3 from the checks; see them fail against the Stage 1 stub.
3. Write the reader until they pass; name the XNU header and version beside each declared struct.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(pcblist_n_gives_each_listener_and_its_pid)'`
Claim: the recorded buffer gives port 22 with pid 1 and every LISTEN socket with its pid and uid
- C2.2 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_short_pcblist_n_record_stops_the_walk)'`
Claim: a buffer cut inside a record gives the rows before the cut and the reason "short record"
- C2.3 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(an_unknown_pcblist_n_kind_is_skipped)'`
Claim: a record of an unknown kind is skipped by its length and the next socket is still read
Verify script: `docs/plans/resources-1449-h-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** On the operator's Mac, the one ignored probe of the crate
  (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`, helper `probe_ports_on_this_machine`)
  lists port 22 with pid 1.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The ports view of the machine channel
<!-- STAGE 3: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Wiring inside conventions phase F set (a view of `detail`, a sampler hold); the judgment is the
  Belongs to order for a socket, which reuses phase G's rule.
<!-- STAGE 3: size -->
**Size:** ~40k tokens (estimate: phase C, F and G daemon files)
**Depends on:** Stage 1
<!-- STAGE 3: items -->
**Items:** #1457
<!-- STAGE 3: scope -->
**Scope:** The `detail` level of the `machine` channel gains the view `ports`: it sends the listening sockets when the
  sub-tab opens and every 10 s while it stays open, each with its Belongs to.
**Commit subject:** `feat(daemon): the machine channel sends the listening ports (#1457)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/machine/ports.rs` - (new) the `ports` view: one read on open, a sampler hold at 10 s, the
  rows with Belongs to
- `crates/ralphy-daemon/src/machine/ports_tests.rs` - (new) proofs C3.1–C3.4 with a fake reading source
- `crates/ralphy-daemon/src/machine/detail.rs` - the view enum of `detail` gains `Ports` (phase F's file; its name may
  differ)
- `crates/ralphy-daemon/src/machine.rs` - `mod ports;`
- `crates/ralphy-daemon/tests/mux/machine_ports.rs` - (new) C3.5 through `/ws`
- `crates/ralphy-daemon/tests/mux/main.rs` - `mod machine_ports;`

<!-- STAGE 3: order -->
**Order of operations:**
1. Write C3.1–C3.5 from the checks; see them fail.
2. Add the view and its hold; build each row's Belongs to with phase G's rule, the socket's own service or unit first.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_ports_view_sends_on_open)'`
Claim: opening `detail` with view `ports` sends one frame of ports before the first 10 s tick
- C3.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(ports_are_read_every_10_s_only_while_shown)'`
Claim: with the view open for 25 s of paused time the source is read 3 times; after the view changes to `performance`
    it is read 0 more times in 30 s
- C3.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_console_port_belongs_to_its_console)'`
Claim: a socket whose PID and `StartTime` match a console's process belongs to that console, ahead of its service
- C3.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_port_with_an_owner_module_belongs_to_its_service)'`
Claim: a Windows socket with owner module `RpcSs` and no console belongs to the service `RpcSs`
- C3.5 · Proof: `cargo nextest run -p ralphy-daemon --test mux --locked -E 'test(machine_ports_reach_the_page)'`
Claim: through `/ws`, a page that opens `machine` level `detail` with view `ports` receives a frame whose rows hold
    `port`, `reach` and `belongs_to`
Verify script: `docs/plans/resources-1449-h-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The Ports sub-tab
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** An ADE table built from the Top consumers table of phase G and its design-system entry; the one
  rule with logic is the Open or Copy address choice, a pure function.
<!-- STAGE 4: size -->
**Size:** ~45k tokens (estimate: phase F and G ADE files, wb-api.ts)
**Depends on:** Stage 3
<!-- STAGE 4: items -->
**Items:** #1457
<!-- STAGE 4: scope -->
**Scope:** The Ports sub-tab lists the listening ports with a search by port number and one action per row, built to
  `06-ports.png`.
**Commit subject:** `feat(ade): the Ports sub-tab lists the listening ports (#1457)`

<!-- STAGE 4: files -->
**Files:**
- `docs/DESIGN-SYSTEM.md` - the Ports table entry, before its code
- `crates/ralphy-daemon/assets/ui/wb-resources-ports.ts` - (new) the Alpine component: rows, search,
  `portAction(pageHost, isPageDaemon, port)`
- `crates/ralphy-daemon/assets/ui/wb-resources.part.html` - the Ports sub-tab markup, bindings only (phase F's file)
- `crates/ralphy-daemon/assets/ui/main.ts` - registers the component
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css` - the Ports rows
- `crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs` - (new) proofs C4.1–C4.5
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new test
- `crates/ralphy-daemon/ui-tests/harness-components.mjs` - lists the component in `MODULE_COMPONENTS`
- `changelog.d/1457.md` - (new) one sentence: the Resources tab lists who holds each listening port

<!-- STAGE 4: order -->
**Order of operations:**
1. Write the DESIGN-SYSTEM.md entry for the Ports table (search field, reach tag, action).
2. Write C4.1–C4.5 in the harness from the checks (fake `detail` frames); see them fail.
3. Write the component and the markup until they pass; check the page against `06-ports.png` with a scratch daemon
   (`RALPHY_DAEMON_DIR` set to a temp dir, port 0).

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `node --test --test-name-pattern="a local page offers Open" crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`
Claim: on a page at `http://localhost:7257` showing its own daemon, a row offers "Open" linking
    `http://localhost:5173`
- C4.2 · Proof: `node --test --test-name-pattern="a remote page offers Copy address" crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`
Claim: on a page at a dev tunnel address, or for a peer's machine, the same row offers "Copy address" and no "Open"
- C4.3 · Proof: `node --test --test-name-pattern="the search keeps matching ports" crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`
Claim: typing `51` in the search keeps the rows 5173 and 5174 and hides 8080
- C4.4 · Proof: `node --test --test-name-pattern="a process name is text" crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`
Claim: a process name `<b>x</b>` is shown as that text, with no `b` element
- C4.5 · Proof: `node --test --test-name-pattern="an unknown pid shows a dash" crates/ralphy-daemon/ui-tests/wb-resources-ports.test.mjs`
Claim: an unknown PID shows "—" with the frame's reason as its tooltip
Verify script: `docs/plans/resources-1449-h-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** Manual Playwright check in `tests/browser/resources/` against a scratch daemon, with
  a screenshot of the Ports sub-tab compared to `06-ports.png` (saved under `.ralphy/screenshots`).
<!-- END STAGE 4 -->
---
