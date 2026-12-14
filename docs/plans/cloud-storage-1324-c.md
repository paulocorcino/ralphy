# Cloud storage 3/6: send vaults after each change, with one opt-in (#1328) - Staged Execution Plan

<!-- scaffolded 2026-12-13 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/cloud-storage-1324-c.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/cloud-storage-1324-c-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/cloud-storage-1324-c.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/cloud-storage-1324-c.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/cloud-storage-1324-c-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/cloud-storage-1324-c/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/cloud-storage-1324-c.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/cloud-storage-1324-c.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close cloud-storage-1324-c with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # consent: an opt-in that sends files off the host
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
`chore(plans): land cloud-storage-1324-c staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase C of program `cloud-storage-1324`, issue #1328 (epic #1324). Decision: ADR-0103 D10 and D13 (a full quota fails
the send, raises an attention request, and is tried again at the next send), and the ADR-0072 amendment D8 (turning on
a cloud space is the operator's consent to send). Base: the tip of phase B; branch `feat/1328-cloud-auto-send`. Phase
D starts from this phase's tip.

Facts read by the planner on 2026-12-13:
- The vault capture (`vault/capture.rs`, 420 lines, `start(registry_path)`) writes each new version through
  `vault/capture/vault_file.rs`; the full-vault attention request (`vault/capture/full.rs`, `Kind::VaultFull`) is the
  precedent of a vault fact that becomes an attention request and clears itself.
- `attention.rs` (382 lines) holds `Kind`, matched exhaustively (`dismissable`, the source of each kind); the page
  reads the kinds in `assets/ui/wb-attention-kinds.ts`.
- Phase A wrote `vault/cloud.rs` (the send, the state file `cloud-vaults.json`); phase B wrote
  `routes/api_cloud_storage.rs` and `assets/ui/wb-cloud-storage.ts`.

Decisions taken in planning (the issue does not settle them):
- **The switch and the exclusions live in `cloud-vaults.json`**: `"vault_space": false` (absent means off) and
  `"excluded": ["<vault id>"]`, read at each send. Excluding is keyed by the vault id, so it follows the vault on this
  daemon. Turning the switch on sends nothing at once; the next capture starts the delay.
- **The delay is 60 s after the last captured version** (`SEND_DELAY`), one timer per vault id, restarted by each
  capture; the delay is a parameter of the scheduler so a test runs it at 50 ms.
- **Two attention kinds**: `CloudSendFailed` (any provider error but a full quota) and `CloudQuotaFull`; each names the
  checkout, is not dismissable, and clears at the next good send of that vault.
- **The switch is `POST /api/cloud-storage/space {"vaults": bool}`** (daemon-wide, a route of phase B's module); the
  exclusion is the vault verb `vault.cloud.exclude {"excluded": bool}` (the checkout's).

Out of scope: versions and conflicts (D), restore (E, F).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.6 (the switch route takes only a bool; a bad body is 400)
- failure modes: C1.4, C1.5 (a failed send and a full quota each raise their request)
- idempotency / retry: C1.2 (several captures within the delay give one send); C1.4 (the next capture tries again)
- authorization: existing: the routes of phase B need a login; C1.7 (`vault.cloud.exclude` is refused to a bearer)
- concurrency / ordering: C1.2 (one timer per vault id; a send in flight is not started twice)
- data lifecycle: C1.3 (an excluded vault is never sent; its cloud copy stays, D13)
- external-dependency failure: C1.4, C1.5
- state transitions: C1.1–C1.5 (off → on; pending → sent or failed; request raised → cleared)
- observability: C2.3 (the attention list names the checkout and the reason in plain words)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The keys `vault_space` and `excluded` of `cloud-vaults.json`** — shape in `## Context`, serde defaults (off,
  empty). Rejected: a key in the repo settings `.ralphy/settings.json` — the opt-in is per daemon (D10), and the
  settings file travels with the repo.
- **The attention kinds `cloud-send-failed` and `cloud-quota-full`** — serialized kebab-case like every kind; the page
  matches them exhaustively.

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
  `cloud-storage-1324-c-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says `split
  first` makes that split commit before its stage commit, with the subject `refactor(<crate>): split <file> by
  <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own
  attribution rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line
  per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is made by the parent before Stage 1:
  `git worktree add C:/Dev/ralphy/.claude/worktrees/cloud-storage-1324-c -b feat/1328-cloud-auto-send feat/1327-gdrive-connect`;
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
You are executing Stage {{N}} of Cloud storage 3/6: send vaults after each change, with one opt-in (#1328).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/cloud-storage-1324-c.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1328-cloud-auto-send` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/cloud-storage-1324-c-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/cloud-storage-1324-c-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/cloud-storage-1324-c-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-cloud-storage-1324-c-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/cloud-storage-1324-c_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/vault/cloud.rs` | 1 |
| `crates/ralphy-daemon/src/vault/cloud/schedule.rs` | 1 |
| `crates/ralphy-daemon/src/vault/capture/vault_file.rs` | 1 |
| `crates/ralphy-daemon/src/attention.rs` | 1 |
| `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` | 1 |
| `crates/ralphy-daemon/src/dispatch/verb.rs` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts` | 2 |
| `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` | 2 |
| `changelog.d/1328.md` | 2 |

## End-to-end verification (after final stage)
Manual, for the operator after the merge (not run by the parent): with the vault space on, change a file of a vault
entry; about a minute later the vault modal says it was sent and a new version is in `Ralphy/vaults/<vault id>/
versions/` in Google Drive.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The vault space switch, the exclusion and the send after each change | judgment | extended | opus | 8/8 | c39654f52 | green | `cloud-storage-1324-c-stage-1-report.md` |
| 2 | The switch, the exclusion and the send attention requests in the ADE | standard | standard | sonnet | 4/4 | 46451e2f6 | green | `cloud-storage-1324-c-stage-2-report.md` |

Both stages' gates were red only on load-timing tests outside this phase while phase E ran beside it (`console_usage`,
`repo_facts_reads`, the UI `worktree.add` and Run scripts tests); each passed alone, and the UI `worktree.add` test
fails 1 in 3 on phase B's tip too. Final gates at 46451e2f6: Windows nextest 4681/4682 (one flake, passes alone),
doctests, `changelog --check`; `source-pins` re-run 269/269. Reviewer: pass-with-notes
(`docs/plans/reports/cloud-storage-1324-c_reviewer_001.md`). Externally blocked: the manual checks above.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The vault space switch, the exclusion and the send after each change
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** The consent rule (nothing leaves while off or excluded) and a timer per vault; a wrong guard sends
a vault the operator did not agree to send.
<!-- STAGE 1: size -->
**Size:** ~30k tokens (`vault/capture.rs`, `capture/vault_file.rs`, `capture/full.rs`, `attention.rs`,
`vault/cloud.rs`, `api_cloud_storage.rs`, `dispatch/verb.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1328
<!-- STAGE 1: scope -->
**Scope:** With the vault space on, the daemon sends a vault 60 s after its last captured version, never an excluded
one, and a failed send or a full quota becomes an attention request until a good send.
**Commit subject:** `feat(daemon): send each vault after it changes, when the vault space is on`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/cloud.rs` - the switch, the exclusions, the outcome kept for attention
- `crates/ralphy-daemon/src/vault/cloud/schedule.rs` - new: one timer per vault id, restarted by each capture
- `crates/ralphy-daemon/src/vault/cloud/tests.rs` - the tests of C1.1–C1.5
- `crates/ralphy-daemon/src/vault/capture/vault_file.rs` - after a new version is written, tell the scheduler
- `crates/ralphy-daemon/src/vault/capture.rs` - pass the scheduler to the capture, only if `vault_file.rs` cannot
  reach it otherwise
- `crates/ralphy-daemon/src/serve.rs` - start the scheduler with the port, beside `start_capture`
- `crates/ralphy-daemon/src/attention.rs` - the two kinds, their source and `dismissable`
- `crates/ralphy-daemon/src/attention/cloud.rs` - new: the requests from the vault space state
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` - `POST /api/cloud-storage/space`; `GET` shows `vault_space`
- `crates/ralphy-daemon/src/dispatch/verb.rs` - `VaultCloudExclude` / `"vault.cloud.exclude"`, Native
- `crates/ralphy-daemon/src/dispatch/verb/class.rs` - its effect class
- `crates/ralphy-daemon/src/vault/verbs.rs` - the verb; `vault.state` `cloud` gains `excluded` and `vault_space`
- `crates/ralphy-daemon/src/vault/access.rs` - the exclusion is refused to a bearer
- `crates/ralphy-daemon/src/wording.rs` - the plain texts of the two requests, if attention texts are worded there
- `crates/ralphy-daemon/assets/wording/daemon.json` - the same, if so

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.7 first, with a delay of 50 ms over `InMemory` and a failing test port.
2. `schedule.rs`, then the hook after the capture write, then the guards (switch, exclusion) at send time.
3. The two kinds and `attention/cloud.rs`; the route and the verb.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(no_vault_is_sent_while_the_space_is_off)'`
  Claim: with the switch off, a captured version sends nothing after the delay
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(captures_within_the_delay_send_once)'`
  Claim: three captures 10 ms apart send exactly one version, after the delay
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(an_excluded_vault_is_never_sent)'`
  Claim: an excluded vault is never sent, and its cloud copy is not deleted
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_failed_send_raises_a_request_until_a_good_send)'`
  Claim: a send that fails raises `cloud-send-failed` for the checkout, and the next good send clears it
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_full_quota_raises_its_own_request)'`
  Claim: a `QuotaFull` send raises `cloud-quota-full` with the text that the Google Drive is full, and a good send
  clears it
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_space_switch_takes_only_a_bool)'`
  Claim: `POST /api/cloud-storage/space` with `{"vaults": "yes"}` is 400 and changes nothing
- C1.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_bearer_cannot_exclude_a_vault)'`
  Claim: `vault.cloud.exclude` from a bearer is refused
- C1.8 · Proof: `grep -nE 'SEND_DELAY: Duration = Duration::from_secs\(60\)' crates/ralphy-daemon/src/vault/cloud/schedule.rs (present)`
  Claim: the delay is 60 seconds
Verify script: `docs/plans/cloud-storage-1324-c-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The switch, the exclusion and the send attention requests in the ADE
<!-- STAGE 2: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** A switch, a toggle and two attention kinds on modules phases A and B wrote.
<!-- STAGE 2: size -->
**Size:** ~18k tokens (`wb-cloud-storage.ts`, `wb-vault-cloud.ts`, `wb-attention-kinds.ts`, `wb-attention.ts` index,
`ui-tests/index.mjs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1328
<!-- STAGE 2: scope -->
**Scope:** Settings → Cloud storage has the vault space switch, the vault modal can exclude its checkout, and the
attention list shows a failed send and a full quota.
**Commit subject:** `feat(ade): send vaults after each change, with one switch`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts` - the switch "Send vaults to Google Drive", with one line that
  says what leaves the machine (the encrypted vault file and the folder name)
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.part.html` - its binding
- `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts` - the toggle "Do not send this vault"
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - its binding
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - the two kinds
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs` - the switch tests
- `crates/ralphy-daemon/ui-tests/wb-vault-cloud.test.mjs` - the toggle test
- `crates/ralphy-daemon/ui-tests/wb-attention-cloud.test.mjs` - new: the kinds test (`wb-attention.test.mjs` has 453
  lines)
- `crates/ralphy-daemon/ui-tests/index.mjs` - import it
- `changelog.d/1328.md` - `kind: feature`: send each vault to Google Drive after it changes

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the UI tests of C2.1–C2.3 first.
2. The switch, the toggle, the kinds; the fragment.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the vault space switch turns sending on)`
  Claim: the switch posts `{"vaults": true}` and shows the state the reply gives
- C2.2 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the vault modal excludes its checkout from sending)`
  Claim: the toggle sends `vault.cloud.exclude` with `excluded` true for the checkout
- C2.3 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the attention list shows a failed send and a full drive)`
  Claim: `cloud-quota-full` and `cloud-send-failed` rows name the checkout and their reason
- C2.4 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragments pass the check
Verify script: `docs/plans/cloud-storage-1324-c-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---
