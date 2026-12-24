# Resources F (#1455): the Resources tab, Performance, uPlot and the popup - Staged Execution Plan

<!-- scaffolded 2026-12-22 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/resources-1449-f.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/resources-1449-f-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/resources-1449-f.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/resources-1449-f.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/resources-1449-f-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/resources-1449-f/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/resources-1449-f.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/resources-1449-f.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close resources-1449-f with end-to-end summary`, so the tree ends clean.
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
`chore(plans): land resources-1449-f staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase F of the program `docs/plans/resources-1449.md` (epic #1449, issue #1455; ADR-0107 D5, D7, D8, D10, D14;
ADR-0106; ADR-0051; ADR-0073). It starts from phase D's tip with phase E's tip merged (the program's `## Context`).
"Expand" in the load summary opens a canvas tab "Resources · <machine>", one per machine, with the sub-tab Performance;
the tab detaches into a popup window with its own page and socket.

**Built on phases C, D and E.** C: the crate `crates/ralphy-machine` (CPU, memory, `lib.rs`), the daemon's machine
module (`crates/ralphy-daemon/src/machine.rs`, `machine/`, its `Sampler` of phase A), the history (P7), the
`machine` channel `meter` level (`mux/kinds/machine.rs`), the ADE meter store `wb-machine-store.ts`, the load summary
`wb-machine-summary.part.html` and `styles/14-resources.css` (P8). D: the shared peer subscription in the daemon's `peer`
module (`peer/subscription.rs`), with its payload union. E: the volumes of `ralphy-machine` and the
`workbench:machine-open` event (P9). These names are the program's plan; before launching Stage 1 the parent reads
the final trees of C, D and E (`git show --stat` of their stage commits) and corrects a path in a `Files:` line that
drifted (a consequence, logged in the run log, not a scope ruling).

**Decisions settled here** (the stages build them):
- **uPlot (P4)** is vendored from the npm tarball of `uplot@1.6.32` (fetched into a fresh empty folder outside the
  repo): `vendor/uplot/uPlot.esm.mjs` (the tarball's `dist/uPlot.esm.js`, byte for byte, renamed as the loader needs
  `.mjs`), `vendor/uplot/uPlot.min.css`, `vendor/uplot/LICENSE`, each with its SHA-256 in `vendor/manifest.json`, and
  a section in `docs/WORKBENCH-BUILD-GUIDE.md`. It is loaded on first use through `loadVendor` (ADR-0091 D8 pattern).
- **Its types.** P4 named the upstream `uPlot.d.ts`. That file is not served (the binary embeds no `*.d.ts`), so the
  manifest test, which compares the embedded files with the manifest, would report it "in the manifest, but not
  vendored". The repo's way for a library loaded on first use is a type of **the part the module uses** with a guard
  on the loaded module (`wb-viewer-sheet.ts`: `TabulatorKit`, `isKit`). `wb-chart.ts` does the same (`UplotKit`,
  `isUplot`); no `.d.ts` is vendored. The program's P4 text is corrected by the parent (this plan's return names it).
- **`wb-chart.ts`** is the only module that loads uPlot (ADR-0106 D2): `sparkline(holder, series)` and
  `timeChart(holder, spec)`, colors read from the design tokens with `getComputedStyle` when a chart is made,
  `update(data)` through `setData`, nothing drawn while its tab is hidden (D4), no timer of its own. A load that fails
  shows the loader's failure text in the chart's place.
- **The tab.** A tab id per machine, `resources:<daemon id>`, opened by `workbench:tab-open` as the Spend tab is;
  title `Resources · <machine>`; it takes the whole canvas (no viewer pane, as Spend). One Alpine component
  `wbResources` (`wb-resources.ts`, markup `wb-resources.part.html`) shows the active Resources tab; its state per
  machine (sub-tab, selected item, range) lives in the component, keyed by daemon id. Layout from the mockup
  (`03-performance.png`): a toolbar with the sub-tabs Performance, Top consumers, Ports (the last two disabled until
  phases G and H), the rhythm label `Every 1 s` and Detach; the item list on the left (CPU, memory, each disk, each
  network interface; a sparkline and two lines of numbers each); on the right the large chart of the selected item,
  its title and model, the range buttons (60 s, 5 min; 1 h and 24 h for CPU and memory only), and a stat row. G, H
  and I add their sub-tabs and items to this component and this markup.
- **The `detail` level** of the `machine` channel: opened with `{ "level": "detail", "daemon": <id or null>, "view":
  "summary" | "performance" }`, changed by a frame `{ "view": ... }` as the tree channel changes its watches. Each
  view holds its metrics on the machine module's sampler (summary: disks and network every 5 s; performance: CPU,
  memory, disks and network every 1 s) and drops them when the view changes or the channel closes. The CPU and
  memory history is sent once, in the first frame of `performance`. A peer's `detail` goes through D's shared peer
  subscription; the upstream payload is the union of the local views. An unknown view refuses the open
  (`channel.closed {reason: "refused"}`). G and H add the views `top` and `ports`.
- **Disks and network** (D5): `ralphy-machine` gains per-disk busy %, read and write bytes per second, and per
  interface send and receive bytes per second, from two readings, on the three systems (`IOCTL_DISK_PERFORMANCE`,
  `GetIfTable2` once then `GetIfEntry2`; `/proc/diskstats`, `/proc/net/dev`; IOKit `IOBlockStorageDriver`
  statistics, `NET_RT_IFLIST2`). The free space of a disk comes from E's volumes. A read that can block runs off the
  sampler's thread with a time limit (1 s); past it, that value is unknown with the reason `the system did not
  answer in time`. A counter that went back (a reset or a new device) gives no rate for that reading. The macOS
  IOKit read adds `objc2-io-kit` 0.3 (P6), with the `objc2` 0.6 of `ralphy-tray`; `cargo deny check` must pass.
  The stat row's up time and the process and thread counts come from one cheap call where the system has one
  (`GetTickCount64` and `GetPerformanceInfo`; `/proc/uptime` and `/proc/loadavg` threads; `kern.boottime`); a count
  the system does not give in one call is "—" with its reason (no process walk here: that is phase G).
- **The popup** (D14, ADR-0051): a fourth `Shell` page, route `resources`, file `detached-resources.html`, entry
  `detached-resources-main.ts`. It starts Alpine with the `wbResources` component and its own `createDaemon` socket,
  reads the machine from its URL (`resources?daemon=<id>`; an id is not content), and opens its own `detail`
  channel. Detach keeps the tab in the main window. The CSP hashes follow `Shell::ALL` with no other change.

Out of scope: Top consumers (G), Ports (H), GPU (I); history past 24 h or on disk; "Open" for a peer's port.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C3.6 — an unknown `view` or `level` refuses the open; existing: the payload is parsed by the kind
- failure modes: C2.7, C2.8, C1.7, C4.4 — slow read, counter reset, failed library load, unknown value: each shows a dash with a reason, never 0
- idempotency / retry: C1.8 — a second Expand shows the open tab; existing: a failed `loadVendor` import is tried again
- authorization: existing: the `/ws` guard admits the socket; `machine` opens as `tree` does (program P2)
- concurrency / ordering: C3.1, C3.5 — holds of several channels and peers union on one sampler; the history frame comes before the first 1 s frame
- data lifecycle: not in scope — nothing is stored; the history is phase C's, in memory
- external-dependency failure: C2.9 gate: `cargo deny check` with `objc2-io-kit`; C3.5 — a peer that does not answer shows its tab as Disconnected (D's states)
- state transitions: C3.2, C4.7 — the view on screen moves the holds: summary ↔ performance ↔ closed
- observability: C4.6 — each view says how often it updates; C5.6 — the daemon's cost with Performance open is measured and written

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **uPlot vendored** — shape: `vendor/uplot/{uPlot.esm.mjs, uPlot.min.css, LICENSE}` of `uplot@1.6.32`, pinned in
  the manifest, loaded only by `wb-chart.ts`. Rejected: the IIFE build as a page `<script>` — it loads on every page
  start, while the header meter never needs it (ADR-0091 D8 loads a library on first use).
- **The type of uPlot** — shape: the part `wb-chart.ts` uses, with a guard (`UplotKit`, `isUplot`). Rejected: the
  upstream `uPlot.d.ts` pinned in the manifest — `*.d.ts` is not embedded, so `vendored_files_match_the_manifest`
  fails on it (conflict with program P4, resolved here).
- **A fourth page** — shape: `Shell::Resources`, route `/resources`, `detached-resources.html`. Rejected: the file
  popup page `/popup` — it has no Alpine and holds a file viewer; a page that holds both would load Monaco for a
  chart.
- **The `detail` payload** — shape: `{ level: "detail", daemon, view }` and the frame `{ view }`; views `summary`,
  `performance` (G adds `top`, H `ports`). Rejected: one channel per view — two sub-tabs would open and close
  channels on every click, and a peer would see churn instead of one held union.
- **A new dependency** — shape: `objc2-io-kit = "0.3"` (macOS only) in `ralphy-machine`. Rejected: hand-written IOKit
  bindings — the repo picks a maintained crate of the `objc2` family it already uses (P6).

## Alternatives considered
- uPlot and `wb-chart.ts` as a stage alone, first: rejected — a module that no page imports fails
  `the_desk_loads_every_asset_it_embeds`, so the chart module ships with the tab that draws it (Stage 1 still puts
  the library first in its order, so a load problem shows before any other ADE work).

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
  `resources-1449-f-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. Trailer:
  `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself
  (its own attribution rule wins; without a name, no trailer).
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: phase F runs in its phase tree on branch `feat/1455-resources-tab` (the program's `## Context` names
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
You are executing Stage {{N}} of Resources F (#1455): the Resources tab, Performance, uPlot and the popup.
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/.claude/worktrees/resources-1449-plan/docs/plans/resources-1449-f.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/AGENTS.md`, `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy/.claude/worktrees/resources-1449-plan
Branch: feat/1455-resources-tab
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11 (win32), Git Bash for shell commands  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/resources-1449-f-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/resources-1449-f-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy\.claude\worktrees\resources-1449-plan/docs/plans/logs/resources-1449-f-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-resources-1449-f-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/resources-1449-f_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/assets/ui/vendor/manifest.json` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-chart.ts` (new) | 1 |
| `crates/ralphy-daemon/assets/ui/wb-resources.ts` (new) | 1, 4 |
| `crates/ralphy-daemon/assets/ui/wb-resources.part.html` (new) | 1, 4 |
| `crates/ralphy-daemon/assets/ui/wb-tabs-store.ts` (split first) | 1 |
| `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` (phase C) | 1, 4 |
| `crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html` (phase C) | 1, 4 |
| `crates/ralphy-daemon/assets/ui/styles/14-resources.css` (phase C) | 1, 4 |
| `crates/ralphy-machine/src/lib.rs` (phase C) | 2 |
| `crates/ralphy-daemon/src/mux/kinds/machine.rs` (phase C) | 3 |
| `crates/ralphy-daemon/src/machine.rs` (phase C) | 3 |
| `crates/ralphy-daemon/src/assets.rs` | 5 |

## End-to-end verification (after final stage)
- Manual (the person, before the pull request): the Playwright checks in `tests/browser/resources/` against a daemon
  with a scratch store (`RALPHY_DAEMON_DIR` set to a temp dir, port 0), with screenshots compared to
  `03-performance.png`, `04-performance-24h.png` and `07-detached.png`; one run on a phone through a dev tunnel.
- Manual: the `#[ignore]` probes of Stage 2 on the Mac (macOS 12, Intel) and the Ubuntu 20.04 peer
  (`cargo test -p ralphy-machine --test probe -- --ignored --nocapture`), and `gh workflow run release.yml --ref feat/1455-resources-tab`.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
| 1 | uPlot, the chart module and the Resources tab | judgment | extended | opus | 12/12 | 463aa7189, 2138b7690 | integrated | stage-1 report |
| 2 | Disks and network interfaces on three systems | judgment | extended | opus | 10/10 | 924dbdae3 | integrated | stage-2 report |
| 3 | The machine channel detail level | judgment | extended | opus | 7/7 | 331559bc4 | integrated | stage-3 report |
| 4 | Performance sub-tab, summary disks and network | standard | extended | opus | 9/9 | ffaa6042b | integrated | stage-4 report |
| 5 | The detached Resources popup and the measured cost | judgment | standard | opus | 6/6 | a95d55191, e1dc63b3f | integrated | stage-5 report |
| review | Deep reviewer, pass-with-fixes; N1-N4 open | - | - | opus | - | fbbe240d1..3142006d6 | closed | f_reviewer_001.md |
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - uPlot, the chart module and the Resources tab
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** A new vendored library loaded on first use, the one module that may call it, a new canvas tab kind
  with a split of a file at its cap, and design-system entries before the code.
<!-- STAGE 1: size -->
**Size:** ~52k tokens (tabs store, Spend panel, vendor loader, guide, DESIGN-SYSTEM, pages: ~130 KB / 2.5)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1455
<!-- STAGE 1: scope -->
**Scope:** Expand opens one Resources tab per machine whose Performance list shows CPU and memory with uPlot
  sparklines drawn through `wb-chart.ts`.
**Commit subject:** `feat(ade): uPlot, the chart module and the Resources tab (#1455)`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-tabs-store.ts` - split first (480 lines): move one responsibility it already has
  (the viewer-pane decision: `PANELESS_TABS`, `syncViewer`) into a new module, then make `resources:` tabs paneless
- `crates/ralphy-daemon/assets/ui/wb-tabs-panes.ts` - (new) the viewer-pane decision the split moves out
- `crates/ralphy-daemon/assets/ui/vendor/uplot/` - (new) `uPlot.esm.mjs`, `uPlot.min.css`, `LICENSE` of `uplot@1.6.32`
- `crates/ralphy-daemon/assets/ui/vendor/manifest.json` - the uPlot entry: npm, version, tarball source, three SHA-256
- `docs/WORKBENCH-BUILD-GUIDE.md` - a section `### uPlot (pinned 1.6.32)`
- `docs/DESIGN-SYSTEM.md` - entries Sparkline, Time chart and Resources tab (toolbar, item list), before the code
- `crates/ralphy-daemon/assets/ui/wb-chart.ts` - (new) `UplotKit`, `isUplot`, `sparkline`, `timeChart`, `update`,
  colors from tokens, nothing drawn while hidden
- `crates/ralphy-daemon/assets/ui/wb-resources.ts` - (new) `wbResources`: tabs per machine, sub-tabs, the item list of
  CPU and memory fed by the meter store
- `crates/ralphy-daemon/assets/ui/wb-resources.part.html` - (new) bindings only
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css` - (phase C) the tab, toolbar and item list styles
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` and `wb-machine-summary.part.html` - (phase C; parent
  ruling 2026-12-23: no `wb-machine-meter.ts` exists, the `machine` store holds the view methods) Expand
  sends `workbench:tab-open` for `resources:<id>`
- `crates/ralphy-daemon/assets/ui/index.html` - the part marker of `wb-resources.part.html`; the uPlot CSS is loaded
  by `wb-chart.ts` with the library
- `crates/ralphy-daemon/assets/ui/main.ts` - `Alpine.data("wbResources", wbResources)`
- `crates/ralphy-daemon/assets/ui/globals.d.ts` - only if a new event is needed (Expand reuses `workbench:tab-open`)
- `crates/ralphy-daemon/ui-tests/harness-components.mjs` - `wbResources` in `MODULE_COMPONENTS`
- `crates/ralphy-daemon/ui-tests/wb-chart.test.mjs` - (new) C1.4-C1.7 with a fake uPlot class passed to the loader
- `crates/ralphy-daemon/ui-tests/wb-resources.test.mjs` - (new) C1.8-C1.10
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the two new test files
- `crates/ralphy-daemon/src/tests/shell_modules.rs` - the source pins of a new ADE module, if `SHELL_FAMILY` needs it
- `changelog.d/1455.md` - (new) one sentence: the Resources tab shows the load of a machine

<!-- STAGE 1: order -->
**Order of operations:**
1. Split `wb-tabs-store.ts` along the viewer-pane decision, in its own commit with no behavior change
   (`refactor(daemon): split wb-tabs-store.ts by the viewer-pane decision`).
2. Run `npm pack uplot@1.6.32` in a new empty folder outside the repo; copy the three files byte for byte; write the
   manifest entry and the guide section; run `vendored_files_match_the_manifest`.
3. Write the DESIGN-SYSTEM.md entries (Sparkline, Time chart, Resources tab) from the mockup PNGs.
4. Write `wb-chart.test.mjs` from C1.4-C1.7, then `wb-chart.ts` until it passes.
5. Write `wb-resources.test.mjs` from C1.8-C1.10, then `wb-resources.ts`, its markup, CSS and the wiring until it
   passes. UI text plain (ADR-0065 §10): `Resources · <machine>`, `Performance`, `Top consumers`, `Ports`, `every 5
   s`, `Detach`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `V.assert_grep_nonzero(r'"npm": "uplot",\s*"version": "1.6.32"', ['.../vendor/manifest.json'])`
Claim: the manifest pins `uplot` 1.6.32 with its npm tarball as source
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(vendored_files_match_the_manifest)'`
Claim: every vendored file, uPlot's three included, matches its manifest hash
- C1.3 · Proof: `grep vendor/uplot in wb-resources.ts, wb-machine-store.ts: no match`
Claim: no feature module names the uPlot path; only `wb-chart.ts` does
- C1.4 · Proof: `node --test --test-name-pattern="a sparkline takes its colors from the design tokens" crates/ralphy-daemon/ui-tests`
Claim: a sparkline's line and fill colors are the values of the design tokens it names
- C1.5 · Proof: `node --test --test-name-pattern="a chart update replaces its data and makes no new chart" crates/ralphy-daemon/ui-tests`
Claim: an update calls `setData` on the same chart and makes no second chart
- C1.6 · Proof: `node --test --test-name-pattern="a hidden chart draws nothing until it shows" crates/ralphy-daemon/ui-tests`
Claim: an update while the chart's tab is hidden draws nothing; the chart draws when it shows
- C1.7 · Proof: `node --test --test-name-pattern="a chart whose library fails to load shows the failure text" crates/ralphy-daemon/ui-tests`
Claim: a chart whose library fails to load shows the loader's failure text in its place
- C1.8 · Proof: `node --test --test-name-pattern="Expand opens one Resources tab per machine" crates/ralphy-daemon/ui-tests`
Claim: two Expands of one machine open one tab `resources:<id>`; Expand of a second machine opens a second tab
    `Resources · <machine>`
- C1.9 · Proof: `node --test --test-name-pattern="the Performance list shows CPU and memory with a sparkline each" crates/ralphy-daemon/ui-tests`
Claim: the Performance list shows CPU and memory, each with a sparkline and its numbers
- C1.10 · Proof: `node --test --test-name-pattern="a Resources tab takes the whole canvas" crates/ralphy-daemon/ui-tests`
Claim: a Resources tab takes the whole canvas: the viewer pane is not shown beside it
- C1.11 · Proof: `V.assert_grep_nonzero(r'^#+ Sparkline', ['docs/DESIGN-SYSTEM.md'])`
Claim: DESIGN-SYSTEM.md has the Sparkline entry
- C1.12 · Proof: `V.assert_grep_nonzero(r'^#+ Time chart', ['docs/DESIGN-SYSTEM.md'])`
Claim: DESIGN-SYSTEM.md has the Time chart entry
Verify script: `docs/plans/resources-1449-f-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** Open the tab in a browser against a scratch daemon and check that uPlot loads with
  no CSP error in the console; write the result in the report.
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - Disks and network interfaces on three systems
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Three native sources per fact, rates from cumulative counters with resets, a timed read off the
  sampler's thread, and a new macOS dependency under `cargo deny`.
<!-- STAGE 2: size -->
**Size:** ~26k tokens (C's crate files, E's `volumes.rs`, research sections: ~65 KB / 2.5)
**Depends on:** none
<!-- STAGE 2: items -->
**Items:** #1455
<!-- STAGE 2: scope -->
**Scope:** `ralphy-machine` reads each disk's busy %, read and write speed and each network interface's send and
  receive speed on the three systems, with a time limit on a read that can block.
**Commit subject:** `feat(machine): disks and network interfaces on three systems (#1455)`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-machine/src/disks.rs` - (new) per-disk counters, the parsers and the rate of two readings; native
  reads behind `#[cfg]`
- `crates/ralphy-machine/src/disks/tests.rs` - (new) C2.1-C2.3, C2.8
- `crates/ralphy-machine/src/network.rs` - (new) per-interface counters, the Windows interface filter, parsers, rates
- `crates/ralphy-machine/src/network/tests.rs` - (new) C2.4-C2.6
- `crates/ralphy-machine/src/timed.rs` - (new) a read run off the calling thread with a time limit; unknown with its
  reason past it
- `crates/ralphy-machine/src/timed/tests.rs` - (new) C2.7 with a fake blocking source
- `crates/ralphy-machine/src/uptime.rs` - (new) up time and the process and thread counts where one call gives them
- `crates/ralphy-machine/src/uptime/tests.rs` - (new) C2.10
- `crates/ralphy-machine/tests/fixtures/disks/` - (new) `diskstats-a.txt`, `diskstats-b.txt`,
  `windows-disk-perf.json`, `macos-block-storage.json`
- `crates/ralphy-machine/tests/fixtures/network/` - (new) `net-dev-a.txt`, `net-dev-b.txt`, `windows-if-rows.json`,
  `macos-iflist2.bin` (a recorded `NET_RT_IFLIST2` buffer)
- `crates/ralphy-machine/src/lib.rs` - (phase C) `pub mod disks; pub mod network; pub mod uptime;` and re-exports
- `crates/ralphy-machine/Cargo.toml` - `windows-sys` features (Ioctl, IpHelper, NetworkManagement, SystemInformation);
  `objc2-io-kit` 0.3 for macOS
- `Cargo.lock` - the new dependency
- `crates/ralphy-machine/tests/probe.rs` - (parent ruling 2026-12-23, program P11) the one ignored test of
  the crate calls two plain helpers, `probe_disks_on_this_machine` and `probe_network_on_this_machine`; no new
  `#[ignore]` test, `IGNORED_TESTS` stays 16
- `deny.toml` - only if `objc2-io-kit` needs a `skip` that `deny.toml` already uses for the same kind of duplicate;
  anything else is a STOP

<!-- STAGE 2: order -->
**Order of operations:**
1. Add `objc2-io-kit` and run `cargo deny check bans licenses sources`: a failure that needs a new kind of exception
   is a STOP, before any reader is written.
2. Write the fixtures and the tests from C2.1-C2.8 and C2.10; see them fail to build.
3. Write `timed.rs`, then the parsers and the rate rule, then the native reads with the helpers
   `probe_disks_on_this_machine` and `probe_network_on_this_machine` in `tests/probe.rs`.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(two_diskstats_readings_give_busy_and_bytes_per_second)'`
Claim: two `/proc/diskstats` readings 1 s apart give busy % from field 10 and read and write bytes per second from
    fields 3 and 7 (512 B sectors); `ram*` and partitions are left out
- C2.2 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(two_windows_disk_records_give_busy_and_bytes_per_second)'`
Claim: two recorded Windows `DISK_PERFORMANCE` records give busy % as 1 - idle time over query time and bytes per
    second
- C2.3 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(two_macos_disk_statistics_give_bytes_per_second)'`
Claim: two recorded `IOBlockStorageDriver` statistics give read and write bytes per second
- C2.4 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(two_net_dev_readings_give_send_and_receive_rates)'`
Claim: two `/proc/net/dev` readings give send and receive bytes per second; `lo` is left out
- C2.5 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_windows_interface_list_keeps_hardware_interfaces)'`
Claim: the Windows interface rows keep the hardware interfaces and drop filter, loopback and tunnel rows
- C2.6 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(two_iflist2_readings_give_send_and_receive_rates)'`
Claim: two recorded `NET_RT_IFLIST2` buffers give send and receive bytes per second; a short record ends the parse
    with no panic
- C2.7 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_read_past_its_time_limit_is_unknown)'`
Claim: a source that blocks past the 1 s limit gives an unknown value whose reason is `the system did not answer in
    time`
- C2.8 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(a_counter_that_went_back_gives_no_rate)'`
Claim: a counter lower than its previous reading gives no rate for that reading, never a negative or a huge one
- C2.9 · Proof: `V.assert_grep_nonzero(r'fn probe_network_on_this_machine', ['crates/ralphy-machine/tests/probe.rs'])`
Claim: the one ignored probe of the crate reads the disks and the network
- C2.10 · Proof: `cargo nextest run -p ralphy-machine --locked --retries 2 -E 'test(the_linux_uptime_and_thread_count_are_read_from_proc)'`
Claim: `/proc/uptime` and the thread field of `/proc/loadavg` give the up time and the thread count
Verify script: `docs/plans/resources-1449-f-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** Run the two probes on this Windows machine and in WSL; paste their output in the
  report.
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The machine channel detail level
<!-- STAGE 3: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** A second level on a socket channel whose holds follow the view on screen, local and through the
  shared peer subscription; a wrong hold leaves a 1 s read running with no viewer.
<!-- STAGE 3: size -->
**Size:** ~34k tokens (mux kinds, C's channel and machine module, D's subscriptions: ~85 KB / 2.5)
**Depends on:** Stage 2
<!-- STAGE 3: items -->
**Items:** #1455
<!-- STAGE 3: scope -->
**Scope:** The `machine` channel serves `detail` for one daemon: what it reads follows the view on screen, starts with
  the first subscriber and stops with the last, locally and on a peer.
**Commit subject:** `feat(daemon): the detail level of the machine channel (#1455)`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/mux/kinds/machine.rs` - (phase C) parse `level: detail`, `daemon`, `view`; the view frame;
  refuse an unknown view
- `crates/ralphy-daemon/src/mux/kinds/machine/detail.rs` - (new) the detail connection: holds per view, the history
  frame, the peer relay through D's shared subscription
- `crates/ralphy-daemon/src/machine.rs` - (phase C) the disks, network and up time metrics on the sampler; the detail
  frames with unknown values as `null` plus a reason
- `crates/ralphy-daemon/src/machine/detail_tests.rs` - (new) C3.1-C3.4, C3.7 with a fake reading source
- `crates/ralphy-daemon/tests/mux/machine_detail.rs` - (new) C3.5, C3.6 through `/ws` with the mux test support and a
  fake peer
- `crates/ralphy-daemon/tests/mux/main.rs` - `mod machine_detail;`
- `crates/ralphy-daemon/ui-tests/fixtures/machine-detail.json` - (new) golden frame of `performance`, for Stage 4

<!-- STAGE 3: order -->
**Order of operations:**
1. Write `machine/detail_tests.rs` and `tests/mux/machine_detail.rs` from the checks; see them fail.
2. Write the detail connection on the frame pattern of `mux/kinds/tree.rs` (a frame changes the view; a dropped
   connection releases its holds) until they pass.
3. Write the golden frame with `UPDATE_GOLDEN=1`.

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(detail_starts_reads_with_the_first_subscriber_and_stops_with_the_last)'`
Claim: with no `detail` channel nothing but the permanent holds is read; the first `performance` channel starts the 1
    s reads and closing the last stops them
- C3.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_view_frame_changes_what_is_read)'`
Claim: a frame `{ view: summary }` moves disks and network from every 1 s to every 5 s
- C3.3 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(performance_reads_the_totals_every_second)'`
Claim: `performance` sends CPU, memory, disks and network totals once per second
- C3.4 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_history_is_sent_once_when_performance_opens)'`
Claim: the first `performance` frame holds the 720 + 1,440 point history; later frames do not
- C3.5 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_peer_detail_goes_through_the_shared_peer_subscription)'`
Claim: two pages on one peer's `performance` make one upstream subscription whose payload is the union of their views
- C3.6 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(an_unknown_view_is_refused)'`
Claim: an open with `view: "cpu-hog"` is closed with reason `refused`
- C3.7 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(a_detail_frame_shows_an_unknown_value_with_its_reason)'`
Claim: a value the reader marks unknown reaches the frame as `null` with its reason
Verify script: `docs/plans/resources-1449-f-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - The Performance sub-tab and the load summary's disks and network
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** extended
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** UI inside components Stage 1 built, fed by the frames Stage 3 pinned; the 24 h mean and peak chart
  and the range rules need care.
<!-- STAGE 4: size -->
**Size:** ~30k tokens (`wb-resources.ts`, `wb-chart.ts`, C's summary, frame, mockup: ~75 KB / 2.5)
**Depends on:** Stage 1, Stage 3
<!-- STAGE 4: items -->
**Items:** #1455
<!-- STAGE 4: scope -->
**Scope:** Performance shows every disk and interface, the large chart of the selected item over its ranges and its
  stat row; the load summary gains the fullest disk and the network.
**Commit subject:** `feat(ade): the Performance sub-tab with disks, network and the large chart (#1455)`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-resources.ts` - disks and interfaces in the item list, selection, ranges, the
  stat row, the `detail` subscription that follows the sub-tab
- `crates/ralphy-daemon/assets/ui/wb-resources-performance.ts` - (new) the large chart and the stat row of the
  selected item, if `wb-resources.ts` would pass 400 lines
- `crates/ralphy-daemon/assets/ui/wb-resources.part.html` - the large chart, the range buttons, the stat row
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css` - the large chart and the stat row
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts` and `wb-machine-summary.part.html` - (phase C; parent
  ruling: the store and its part) the fullest disk and the network rows from `summary`; `workbench:machine-open` now opens the Resources tab (P9)
- `docs/DESIGN-SYSTEM.md` - entries Large chart and Stat row, before the code
- `crates/ralphy-daemon/ui-tests/wb-resources-performance.test.mjs` - (new) C4.1-C4.8
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file

<!-- STAGE 4: order -->
**Order of operations:**
1. Write the DESIGN-SYSTEM.md entries from `03-performance.png` and `04-performance-24h.png`.
2. Write `wb-resources-performance.test.mjs` from C4.1-C4.8 on the golden frame of Stage 3; see it fail; then build
   until it passes.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `node --test --test-name-pattern="selecting an item shows its large chart and numbers" crates/ralphy-daemon/ui-tests`
Claim: a click on a disk item shows its large chart, its name and model, busy %, read and write speed and free space
- C4.2 · Proof: `node --test --test-name-pattern="the range buttons offer 1 h and 24 h only for CPU and memory" crates/ralphy-daemon/ui-tests`
Claim: CPU and memory offer 60 s, 5 min, 1 h and 24 h; a disk or an interface offers 60 s and 5 min only
- C4.3 · Proof: `node --test --test-name-pattern="the 24 h chart draws the mean and the peak of each minute" crates/ralphy-daemon/ui-tests`
Claim: the 24 h chart draws two series per minute: the mean and the peak
- C4.4 · Proof: `node --test --test-name-pattern="an unknown value shows a dash with its reason as tooltip" crates/ralphy-daemon/ui-tests`
Claim: a `null` value shows `—` with its reason as the tooltip, never 0
- C4.5 · Proof: `node --test --test-name-pattern="the summary shows the fullest disk and the network" crates/ralphy-daemon/ui-tests`
Claim: the load summary shows the fullest disk (full % and free space) and network up and down
- C4.6 · Proof: `node --test --test-name-pattern="each view says how often it updates" crates/ralphy-daemon/ui-tests`
Claim: Performance says `Every 1 s` (the ui-copy rule starts a label with a capital) and the summary `every 5 s`
- C4.7 · Proof: `node --test --test-name-pattern="the detail subscription follows the sub-tab" crates/ralphy-daemon/ui-tests`
Claim: moving from Performance to another sub-tab sends the view frame; closing the tab closes the `detail` channel
- C4.8 · Proof: `node --test --test-name-pattern="a machine attention request opens the Resources tab" crates/ralphy-daemon/ui-tests`
Claim: `workbench:machine-open` opens the Resources tab of that machine
- C4.9 · Proof: `V.assert_grep_nonzero(r'^#+ Stat row', ['docs/DESIGN-SYSTEM.md'])`
Claim: DESIGN-SYSTEM.md has the Stat row entry
Verify script: `docs/plans/resources-1449-f-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none
<!-- END STAGE 4 -->
---

<!-- BEGIN STAGE 5 -->
## Stage 5 - The detached Resources popup and the measured cost
<!-- STAGE 5: tier-effort -->
**Tier:** judgment
**Effort:** standard
<!-- STAGE 5: tier-rationale -->
**Tier rationale:** A new page touches the shell list, the CSP and four asset pins; the popup must keep its own socket
  and never write the desk.
<!-- STAGE 5: size -->
**Size:** ~40k tokens (`assets.rs`, headers, asset pins and graphs, fence page: ~100 KB / 2.5)
**Depends on:** Stage 4
<!-- STAGE 5: items -->
**Items:** #1455
<!-- STAGE 5: scope -->
**Scope:** Detach opens the Resources tab of the same machine in a popup window with its own page and socket, which
  keeps updating while the main window is used; the daemon's cost is measured.
**Commit subject:** `feat(ade): the Resources tab detaches into a popup window (#1455)`

<!-- STAGE 5: files -->
**Files:**
- `crates/ralphy-daemon/src/assets.rs` - split first (480 lines): `Shell` and its `impl` move to `assets/shell.rs`,
  re-exported; then the file list of its test gains the page
- `crates/ralphy-daemon/src/assets/shell.rs` - (new) `Shell` with `Shell::Resources`: route `resources`, file
  `detached-resources.html`; `ALL` gains it
- `crates/ralphy-daemon/assets/ui/detached-resources.html` - (new) Alpine, the `wb-resources.part.html` part, its own
  styles
- `crates/ralphy-daemon/assets/ui/detached-resources-main.ts` - (new) entry: messages, `createDaemon`, Alpine with
  `wbResources` for the machine of `?daemon=`
- `crates/ralphy-daemon/assets/ui/wb-resources.ts` - Detach: `window.open("resources?daemon=<id>", ...)`; the popup
  mode has no Detach
- `crates/ralphy-daemon/src/tests/asset_graph.rs` - the new page in `SHELLS`, its floor, its entry in `popup_entries`
- `crates/ralphy-daemon/src/tests/module_graph.rs` - the new page and entry module
- `crates/ralphy-daemon/src/tests.rs` - split first (482 lines): the page constants move to `tests/pages.rs`,
  re-exported as `crate::tests::*`; `mod resources_popup;`
- `crates/ralphy-daemon/src/tests/pages.rs` - (new) `INDEX_HTML`, `DETACHED_HTML`, `DETACHED_FENCE_HTML`,
  `DETACHED_RESOURCES_HTML`
- `crates/xtask/src/asset_pins/collect.rs` - the pin of the new page
- `crates/xtask/src/asset_pins/collect/tests.rs` - the expected page list
- `crates/ralphy-daemon/src/tests/resources_popup.rs` - (new) C5.1; `src/tests.rs` declares it
- `crates/ralphy-daemon/ui-tests/wb-resources-popup.test.mjs` - (new) C5.3, C5.4
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file
- `tests/browser/resources/` - (new) the manual Playwright checks and their README
- `docs/research/host-resources-0107/windows.md` - the measured daemon CPU with Performance open

<!-- STAGE 5: order -->
**Order of operations:**
1. Split `assets.rs` and `src/tests.rs` as their `Files:` lines say, in one commit with no behavior change
   (`refactor(daemon): split the shell list and the page constants out`).
2. Grep `DETACHED_FENCE_HTML`, `BUILT_PAGES` and `Shell::ALL` over the repo: every reader of the page list gets the
   new page (symbol fallout).
3. Write C5.1, C5.3 and C5.4; see them fail; build the page until they pass and the asset pins agree.
4. Write the Playwright checks; run them once against a scratch daemon and keep the screenshots in
   `.ralphy/screenshots/` (not committed).
5. Measure the daemon's CPU over 60 s with Performance open and with no page, on this machine (the daemon you started,
   by its PID), and write both numbers in the research file.

<!-- STAGE 5: checks -->
**Checks:**
- C5.1 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(the_resources_popup_route_serves_its_page)'`
Claim: `GET /resources` answers 200 with the popup page; `GET /detached-resources.html` is 404
- C5.2 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(each_popup_loads_its_floor)'`
Claim: the popup page loads its floor of modules
- C5.3 · Proof: `node --test --test-name-pattern="Detach opens the popup of the same machine" crates/ralphy-daemon/ui-tests`
Claim: Detach opens `resources?daemon=<id>` in a popup and the main tab stays open
- C5.4 · Proof: `node --test --test-name-pattern="the popup subscribes on its own socket" crates/ralphy-daemon/ui-tests`
Claim: the popup opens its own `detail` channel on its own socket
- C5.5 · Proof: `cargo nextest run -p ralphy-daemon --locked --retries 2 -E 'test(each_entry_module_creates_the_instances_before_it_wires_the_page)'`
Claim: the popup's entry module creates its instances before it wires the page
- C5.6 · Proof: `V.assert_grep_nonzero(r'Performance open', ['docs/research/host-resources-0107/windows.md'])`
Claim: the research file holds the measured daemon CPU with Performance open
Verify script: `docs/plans/resources-1449-f-verify-stage-5.py`

<!-- STAGE 5: manual -->
**Manual verification (if any):** The Playwright checks in `tests/browser/resources/` with screenshots against
  `03-performance.png` and `07-detached.png`; the operator compares them before the pull request.
<!-- END STAGE 5 -->
---
