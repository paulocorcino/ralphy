# Cloud storage 1/6: the port, the vault id and Send now (#1326) - Staged Execution Plan

<!-- scaffolded 2026-12-13 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/cloud-storage-1324-a.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/cloud-storage-1324-a-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/cloud-storage-1324-a.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/cloud-storage-1324-a.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/cloud-storage-1324-a-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/cloud-storage-1324-a/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/cloud-storage-1324-a.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/cloud-storage-1324-a.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close cloud-storage-1324-a with end-to-end summary`, so the tree ends clean.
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
- Reviewer: light  # public contract: the port crate's trait and the vault file format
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
`chore(plans): land cloud-storage-1324-a staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase A of program `cloud-storage-1324`, issue #1326 (epic #1324). Decision: ADR-0103 (proposed) D1–D5, D9 and its
amendments to ADR-0092 (D2: the plain header carries the vault id) and ADR-0072; the rows of `docs/ARCHITECTURE.md`
(§4 crate map line "Cloud storage (the port)", §5 the leaf rule, §7 the fact "Cloud copies") and the terms of
`CONTEXT.md` (**Vault id**, **Cloud storage**, **Storage provider**, **Cloud space**, **Cloud copy**). The spike #1325 is
done: a second installation of the same OAuth client sees the `drive.file` files of the first (D14 holds). Base: local
`main` at the landing commit; branch `feat/1326-cloud-storage-tracer`. Phase B starts from this phase's tip.

Facts read by the planner on 2026-12-13:
- `DaemonConfig` (`crates/ralphy-daemon/src/lib.rs`, `#[derive(Debug)]`, fields `port`, `bind`, `allowed_hosts`,
  `peer_stores`, a `Default`) is built in `crates/ralphy-cli/src/daemon.rs` and in two daemon tests
  (`tests/boot_secrets.rs`, `tests/serve_pidfile.rs`). `run` passes its fields to `serve::serve(addr, allowed_hosts,
  peer_stores, env_token)` (`serve.rs`, 462 lines), which builds `routes::RouterShared` (`routes.rs`, 447 lines).
- The vault file (`vault/format.rs`): `HEADER = b"RALPHY-VAULT 1\n"`, then a 4-byte length, the locked identity and
  the sealed body; `create`, `open`, `read_body`, `write_body`, `change_password` all go through `split` and
  `assemble`. Two tests pin the v1 header (`vault/tests.rs`, `vault/tests/keystore.rs`).
- The vault verbs: `dispatch/verb.rs` (457 lines) names each verb and its effect class; `vault/verbs.rs` runs them;
  `vault/access.rs` decides who may call each (`refusal`); `routes/ws_command/vault_verbs.rs` runs a verb on a local
  checkout off the runtime or relays it to the peer that holds the checkout. A peer's vault verbs answer from that
  peer, so the peer's own cloud state reaches the modal with no new relay.
- The crate rules live in `crates/xtask/tests/crate_dependencies.rs` (`core_and_adapters_keep_their_dependency_edges`,
  `each_forbidden_edge_is_reported`).

Decisions taken in planning (the issue does not settle them):
- **The composition root passes `None` in this phase.** No network adapter exists before phase B, so `ralphy-cli`
  sets `cloud_storage: None`; the daemon's tests inject the in-memory adapter. The modal shows the cloud row only when
  the daemon has a storage provider, so a released build shows nothing new. The changelog fragment is `kind: internal`.
- **The port shapes the device flow for phase B now**: `connect` starts it and returns the code; `status` makes at
  most one poll while a code waits. The trait is synchronous, `Send + Sync`, and the daemon calls it in
  `spawn_blocking` (ADR-0103 D2).
- **The contract tests are a public module of the port crate** (`ralphy_cloud_storage::contract`), plain functions over
  `&dyn CloudStorage` that panic on a broken rule, so phase B runs the same tests against the Google Drive adapter.
- **The layout file** `Ralphy/layout.json` is a rule of the port crate (`LAYOUT_VERSION`, written by an adapter before
  its first `create` when missing), so every provider writes the same root.
- **The vault id is a UUID v4** (`uuid` is already a workspace dependency in `Cargo.lock`); the vault space's state on
  this daemon is `cloud-vaults.json` in the daemon store (shape in `## One-way doors`).
- **The Google check of ADR-0103's compliance** (no crate but the adapter names a Google URL) is added here, before any
  Google code, so it is red the moment a stray URL lands.
- **Three files near the 500-line cap are split first** (`dispatch/verb.rs` 457, `serve.rs` 462, `routes.rs` 447).

Out of scope: the network adapter and Settings → Cloud storage (B), the send after each change (C), versions and
conflicts (D), restore (E, F).

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.2 (a space name or key outside `[a-z0-9-]` segments is refused); C2.3 (a header with a bad id is
  `NotAVault`)
- failure modes: C3.4 (a failed send leaves the state `failed` with a plain message, and the vault untouched)
- idempotency / retry: C1.3 (two `create` calls never overwrite: the second key is new); a second Send now makes a
  second version
- authorization: C3.5 (Send now is refused to a bearer, as the other vault writes are)
- concurrency / ordering: existing: a vault verb runs off the runtime one request at a time per checkout
  (`blocking_read`); the state file is written whole by temp file and rename
- data lifecycle: C2.2 (the vault id never changes after it is written); not in scope — deletes come in D and F
- external-dependency failure: C3.4 (a provider error becomes `failed`); no network in this phase
- state transitions: C3.3 and C4.2 (none → sent with its time; pending while the request runs; failed)
- observability: C4.2 (the modal shows sent N minutes ago, pending or failed)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **The port trait `ralphy_cloud_storage::CloudStorage`** — shape: `pub trait CloudStorage: Send + Sync + Debug { fn
  connect(&self) -> Result<Connection, StorageError>; fn disconnect(&self) -> Result<(), StorageError>; fn
  status(&self) -> Result<Connection, StorageError>; fn create(&self, space: &Space, key: &Key, bytes: &[u8], meta:
  &Meta) -> Result<Object, StorageError>; fn list(&self, space: &Space, prefix: &str) -> Result<Vec<Object>,
  StorageError>; fn get(&self, space: &Space, key: &Key) -> Result<Vec<u8>, StorageError>; fn stat(&self, space:
  &Space, key: &Key) -> Result<Option<Object>, StorageError>; fn delete(&self, space: &Space, key: &Key) -> Result<(),
  StorageError>; }`. `Connection` is `Disconnected | Waiting { user_code, verify_url, expires_at } | CodeExpired |
  Connected { account }`; `Object { key, size, created, meta }`; `Meta` a `BTreeMap<String, String>` of at most 8
  pairs, each key and value at most 100 bytes together (Drive's appProperties limit is 124); `Space` and `Key` newtypes
  (segments `[a-z0-9-]`, a key's last segment may end in `.vault` or `.json`); `StorageError` a `thiserror` enum
  `NotConnected | QuotaFull | NotFound | Refused(String) | Unreachable(String) | BadAnswer(String)`. Rejected: an
  `overwrite` or `If-Match` write — Drive v3 cannot do it atomically (ADR-0103 D3); an async trait — the adapter uses
  `ureq` and the daemon already runs blocking work in `spawn_blocking`.
- **The vault header version 2** — shape: the first line `RALPHY-VAULT 2 <vault id>\n`, the id a lowercase hyphenated
  UUID v4; the rest as version 1. A version 1 file is read, and its next write is version 2 with a new id. Rejected:
  the id inside the sealed body — Install (E) and the Restore list must read it with no password.
- **The provider layout** — shape: `Ralphy/layout.json` `{"layout": 1}`; `Ralphy/vaults/<vault id>/meta.json`
  `{"version": 1, "label": {"folder": "<checkout folder name>", "remote": "<origin url or null>"}, "origin_host":
  "<host name>", "created": "<RFC 3339>"}` written once by the first daemon that finds none (create-only: two racing
  daemons may both write one, and a reader takes the oldest); versions `Ralphy/vaults/<vault id>/versions/<utc>-<host>-
  <random>.vault` with `<utc>` = `YYYYMMDDTHHMMSSZ`, `<host>` the host name lowercased to `[a-z0-9-]`, at most 32
  characters, `<random>` 8 lowercase hex characters; version meta `{"host": "<host>", "parent": "<version file name or
  empty>"}`. Rejected: a shared index file — two daemons would write it (D4).
- **The vault space state `cloud-vaults.json`** in the daemon store — shape: `{"version": 1, "vaults": {"<vault id>":
  {"state": "sent"|"pending"|"failed", "sent_at": "<RFC 3339 or null>", "last_version": "<version file name or
  null>", "error": "<plain text or null>"}}}`, written whole (temp file and rename), read fail-open as empty. Phases C
  and D add keys with serde defaults. Rejected: state inside the vault file — a send must not rewrite the vault.
- **`DaemonConfig.cloud_storage: Option<Arc<dyn CloudStorage>>`** — public field of the daemon crate, `Default` is
  `None` (ADR-0103 D2).
- **The verb `vault.cloud.send`** (Native, operator only) and the `cloud` object of the `vault.state` reply: `{"available":
  bool, "vault_id": "<id or null>", "state": "none"|"sent"|"pending"|"failed", "sent_at": "<RFC 3339 or null>",
  "error": "<text or null>"}`. Rejected: a route — the action is on one checkout, and the vault verbs already relay to
  the peer that holds it.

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
  `cloud-storage-1324-a-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:` line says `split
  first` makes that split commit before its stage commit, with the subject `refactor(<crate>): split <file> by
  <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME $EXECUTOR_EMAIL`, as the executor names itself (its own
  attribution rule wins; without a name, no trailer). The body carries one `red: <file> <mutation> fails <test>` line
  per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is made by the parent before Stage 1:
  `git worktree add C:/Dev/ralphy/.claude/worktrees/cloud-storage-1324-a -b feat/1326-cloud-storage-tracer main`;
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
You are executing Stage {{N}} of Cloud storage 1/6: the port, the vault id and Send now (#1326).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/cloud-storage-1324-a.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1326-cloud-storage-tracer` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/cloud-storage-1324-a-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/cloud-storage-1324-a-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/cloud-storage-1324-a-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-cloud-storage-1324-a-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/cloud-storage-1324-a_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-cloud-storage/` | 1 |
| `crates/xtask/tests/crate_dependencies.rs` | 1 |
| `crates/ralphy-daemon/src/vault/format.rs` | 2 |
| `crates/ralphy-daemon/src/vault/tests.rs` | 2 |
| `crates/ralphy-daemon/src/vault/tests/keystore.rs` | 2 |
| `crates/ralphy-daemon/src/vault/tests/header.rs` | 2 |
| `crates/ralphy-daemon/tests/fixtures/vault-v1.vault` | 2 |
| `crates/ralphy-daemon/Cargo.toml` | 2, 3 |
| `crates/ralphy-daemon/src/lib.rs` | 3 |
| `crates/ralphy-daemon/src/serve.rs` | 3 |
| `crates/ralphy-daemon/src/routes.rs` | 3 |
| `crates/ralphy-daemon/src/dispatch/verb.rs` | 3 |
| `crates/ralphy-daemon/src/vault.rs` | 3 |
| `crates/ralphy-daemon/src/vault/cloud.rs` | 3 |
| `crates/ralphy-daemon/src/vault/verbs.rs` | 3 |
| `crates/ralphy-daemon/src/vault/access.rs` | 3 |
| `crates/ralphy-daemon/src/routes/ws_command/vault_verbs.rs` | 3 |
| `crates/ralphy-cli/src/daemon.rs` | 3 |
| `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` | 4 |
| `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts` | 4 |
| `crates/ralphy-daemon/ui-tests/index.mjs` | 4 |
| `docs/DESIGN-SYSTEM.md` | 4 |
| `changelog.d/1326.md` | 4 |

## End-to-end verification (after final stage)
none — the provider is unwired in a released build. The operator's check of the whole flow comes with phase B.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The port crate, its in-memory adapter and the crate rules | judgment | extended | opus | 8/8 | 59280373e | green | `cloud-storage-1324-a-stage-1-report.md` |
| 2 | The vault header version 2 with a vault id | judgment | extended | opus | 5/5 | 567920d55 | green | `cloud-storage-1324-a-stage-2-report.md` |
| 3 | The port in the daemon config and the Send now verb | judgment | extended | opus | 6/6 | 9ef4d59dc | green | `cloud-storage-1324-a-stage-3-report.md` |
| 4 | Send now and the cloud state in the vault modal | standard | standard | sonnet | 5/5 | 72dff4119 | green | `cloud-storage-1324-a-stage-4-report.md` |

Parent fixes: c618912c9 and dfc0611f6 (the verify harness on Windows: cmd.exe quoting, a pass is a passed line),
0264f1f53 (a relayed vault verb passes the storage port), 3d3150d9a (registry pins 84 to 85, missed by a
proofs-only verify), 32b90900e (reviewer must-fix: no credential of the origin in `meta.json`).
Final gates at 3d3150d9a: `gate --fast` green, Windows nextest 4652/4652, doctests, `changelog --check`,
`verify-all` green; `gate --fast` green again at 32b90900e. Reviewer: pass-with-fixes
(`docs/plans/reports/cloud-storage-1324-a_reviewer_001.md`). Externally blocked: none.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The port crate, its in-memory adapter and the crate rules
<!-- STAGE 1: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Writes the public port every later phase and every future provider builds on; its verbs and types
are a one-way door.
<!-- STAGE 1: size -->
**Size:** ~12k tokens (`crate_dependencies.rs`, `Cargo.toml`, `ralphy-telegram/Cargo.toml` as the leaf precedent,
ADR-0103)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1326
<!-- STAGE 1: scope -->
**Scope:** A leaf crate holds the cloud storage port, its in-memory adapter and its contract tests, and the crate
rules keep the daemon off every storage adapter.
**Commit subject:** `feat(cloud-storage): the cloud storage port and its in-memory adapter`

<!-- STAGE 1: files -->
**Files:**
- `Cargo.toml` - add `crates/ralphy-cloud-storage` to `members`
- `Cargo.lock` - the new package
- `crates/ralphy-cloud-storage/` - new crate: `Cargo.toml` (deps: `thiserror`, `serde`, `serde_json`, `jiff`; `[lints]
  workspace = true`), `src/lib.rs` (the trait and types of the door), `src/key.rs` (`Space`, `Key`, `Meta`
  validation), `src/memory.rs` (`InMemory`, a `Mutex` map; it writes `layout.json` like any adapter),
  `src/contract.rs` (public contract tests over `&dyn CloudStorage`), `src/tests.rs` (runs the contract on `InMemory`)
- `crates/xtask/tests/crate_dependencies.rs` - rules: `ralphy-cloud-storage` is a leaf (no `ralphy-*` dependency), no
  crate but `ralphy-cli` depends on a `ralphy-storage-*` crate, no storage adapter depends on another; a new test
  `only_the_storage_adapter_names_a_google_url` over `crates/*/src`

<!-- STAGE 1: order -->
**Order of operations:**
1. Write `each_forbidden_edge_is_reported` rows for the three new rules and the Google scan test first; see them red
   against a hand-built graph or a temp file.
2. Create the crate with the trait and types of `## One-way doors`; `Key` builds a version key from (copy id, utc,
   host, random) so phases C–F reuse one function (`Key::version`).
3. `InMemory`: `create` refuses an existing key with `Refused`, `list` returns objects under a prefix sorted by key,
   `connect` returns `Connected { account: "memory" }` at once.
4. `contract.rs`: one `pub fn` per rule (create then get gives the bytes; create never overwrites; list by prefix;
   stat of a missing key is `None`; delete then get is `NotFound`; `layout.json` exists after the first create); `pub
   fn run_all(storage: &dyn CloudStorage)`.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-cloud-storage --locked -E 'test(the_contract_holds_for_the_in_memory_adapter)'`
  Claim: the contract suite passes on the in-memory adapter
- C1.2 · Proof: `cargo nextest run -p ralphy-cloud-storage --locked -E 'test(a_name_outside_the_allowed_segments_is_refused)'`
  Claim: a space `Vaults` or a key with `..` is refused with `Refused`
- C1.3 · Proof: `cargo nextest run -p ralphy-cloud-storage --locked -E 'test(create_never_overwrites)'`
  Claim: a second `create` of the same key returns `Refused` and the first bytes stay
- C1.4 · Proof: `cargo nextest run -p ralphy-cloud-storage --locked -E 'test(a_version_key_has_the_time_the_host_and_a_random_part)'`
  Claim: `Key::version` gives `<copy>/versions/20261213T101500Z-my-host-0a1b2c3d.vault` for host `My_Host`
- C1.5 · Proof: `grep -nE 'fn (overwrite|update|replace|put)\b' crates/ralphy-cloud-storage/src/lib.rs (none)`
  Claim: the trait declares no method named `overwrite`, `update`, `replace` or `put`
- C1.6 · Proof: `cargo nextest run -p xtask --locked -E 'test(each_forbidden_edge_is_reported)'`
  Claim: a graph where `ralphy-daemon` depends on `ralphy-storage-x` reports that edge
- C1.7 · Proof: `cargo nextest run -p xtask --locked -E 'test(core_and_adapters_keep_their_dependency_edges)'`
  Claim: the workspace graph keeps the new rules (no forbidden edge)
- C1.8 · Proof: `cargo nextest run -p xtask --locked -E 'test(only_the_storage_adapter_names_a_google_url)'`
  Claim: a file under `crates/ralphy-daemon/src` with `googleapis.com` fails the scan; today none does
Verify script: `docs/plans/cloud-storage-1324-a-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - The vault header version 2 with a vault id
<!-- STAGE 2: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** Changes the persisted vault file format; a mistake loses access to a vault (data).
<!-- STAGE 2: size -->
**Size:** ~14k tokens (`vault/format.rs`, `vault/body.rs`, `vault/tests.rs`, `vault/tests/keystore.rs`,
`vault/capture/vault_file.rs`)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1326
<!-- STAGE 2: scope -->
**Scope:** A vault file carries its vault id in the plain header (`RALPHY-VAULT 2 <id>`), and a version 1 file opens
and gets an id at its next write.
**Commit subject:** `feat(daemon): the vault header carries the vault id`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-daemon/tests/fixtures/vault-v1.vault` - new: a version 1 vault made by the code of `main` before this
  change, with a test password and one entry
- `crates/ralphy-daemon/Cargo.toml` - `uuid.workspace = true`
- `Cargo.lock` - the daemon gains the `uuid` edge (no new package)
- `crates/ralphy-daemon/src/vault/format.rs` - `HEADER_V1`, the version 2 header with `VaultId`; `split` returns the
  id (`None` for version 1); `assemble` writes version 2; `pub(crate) fn vault_id(bytes)` reads it with no password
- `crates/ralphy-daemon/src/vault/tests.rs` - the header pin moves to version 2; `mod header;`
- `crates/ralphy-daemon/src/vault/tests/keystore.rs` - the header pin moves to version 2
- `crates/ralphy-daemon/src/vault/tests/header.rs` - new: the version 1 fixture and the id tests

<!-- STAGE 2: order -->
**Order of operations:**
1. Before any change: write the fixture with the current code (a test-only helper run once, then deleted; the password
   is a constant in `tests/header.rs`).
2. Write the tests of C2.1–C2.4 first.
3. Change `format.rs` by the header door; every write path keeps the id it read, and gives a version 1 file a new id.
   `create` makes a new id.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_version_1_vault_opens)'`
  Claim: the version 1 fixture opens with its password and its entry is there
- C2.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_next_write_gives_version_2_and_keeps_its_id)'`
  Claim: `write_body` on the version 1 fixture gives a file that starts `RALPHY-VAULT 2 ` and a UUID, and a second
  `write_body` keeps the same id
- C2.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_header_with_a_bad_vault_id_is_not_a_vault)'`
  Claim: a version 2 header whose id is not a UUID is `NotAVault`
- C2.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_vault_id_is_read_without_the_password)'`
  Claim: `vault_id` reads the id of a version 2 file with no password, and `None` for version 1
- C2.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_password_change_keeps_the_vault_id)'`
  Claim: `change_password` keeps the vault id
Verify script: `docs/plans/cloud-storage-1324-a-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---

<!-- BEGIN STAGE 3 -->
## Stage 3 - The port in the daemon config and the Send now verb
<!-- STAGE 3: tier-effort -->
**Tier:** judgment
**Effort:** extended
<!-- STAGE 3: tier-rationale -->
**Tier rationale:** Threads a new injected port through the composition root, the boot path and the vault verbs, and
writes the first cloud copy layout; three near-cap files split first.
<!-- STAGE 3: size -->
**Size:** ~45k tokens (`lib.rs`, `serve.rs`, `routes.rs`, `dispatch/verb.rs`, `vault/verbs.rs`, `vault/access.rs`,
`vault.rs`, `routes/ws_command/vault_verbs.rs`, `ralphy-cli/src/daemon.rs`, the port crate)
**Depends on:** Stage 1, Stage 2
<!-- STAGE 3: items -->
**Items:** #1326
<!-- STAGE 3: scope -->
**Scope:** The composition root gives the daemon an optional storage port, and `vault.cloud.send` creates a version of
the cloud copy keyed by the vault id, with its `meta.json`.
**Commit subject:** `feat(daemon): send a vault to cloud storage on request`

<!-- STAGE 3: files -->
**Files:**
- `crates/ralphy-daemon/src/dispatch/verb.rs` - split first (457 lines): `effect_class` and `takes_checkout_cwd` move
  to `dispatch/verb/class.rs` (a second `impl Verb`); then `VaultCloudSend` / `"vault.cloud.send"`, Native
- `crates/ralphy-daemon/src/dispatch/verb/class.rs` - new (split): the effect class of each verb
- `crates/ralphy-daemon/src/serve.rs` - split first (462 lines): `serve_until_stopped` and `serve_listeners` move to
  `serve/listen.rs`; then `serve` takes the port and puts it in `RouterShared`
- `crates/ralphy-daemon/src/serve/listen.rs` - new (split)
- `crates/ralphy-daemon/src/routes.rs` - split first (447 lines): `RouterShared` moves to `routes/shared.rs`,
  re-exported; then the field `cloud_storage: Option<Arc<dyn CloudStorage>>`
- `crates/ralphy-daemon/src/routes/shared.rs` - new (split)
- `crates/ralphy-daemon/src/lib.rs` - `DaemonConfig.cloud_storage` (Default `None`), passed by `run`
- `crates/ralphy-daemon/Cargo.toml` - `ralphy-cloud-storage` (path dependency)
- `Cargo.lock` - the daemon gains the edge
- `crates/ralphy-daemon/src/vault.rs` - `mod cloud;`
- `crates/ralphy-daemon/src/vault/cloud.rs` - new: the vault space (ADR-0103 D9): key, `meta.json`, the state file
  `cloud-vaults.json`, `send(storage, checkout, store, host, now)`, the `cloud` object of `vault.state`
- `crates/ralphy-daemon/src/vault/cloud/tests.rs` - new: tests over `InMemory`
- `crates/ralphy-daemon/src/vault/verbs.rs` - `VaultVerb::CloudSend`; `vault.state` adds the `cloud` object
- `crates/ralphy-daemon/src/vault/access.rs` - Send now is an operator write: refused to a bearer
- `crates/ralphy-daemon/src/routes/ws_command/vault_verbs.rs` - the send runs in `spawn_blocking` with the port from
  the context
- `crates/ralphy-daemon/src/routes/ws_command.rs` - the `CommandCtx` carries the port (only when the context has no
  other way to reach `RouterShared`)
- `crates/ralphy-daemon/tests/boot_secrets.rs` - `..Default::default()` or `cloud_storage: None`
- `crates/ralphy-daemon/tests/serve_pidfile.rs` - the same
- `crates/ralphy-cli/src/daemon.rs` - `cloud_storage: None` with a `//` comment: phase B wires Google Drive

<!-- STAGE 3: order -->
**Order of operations:**
1. The three splits, one commit each, no behavior change (`refactor(daemon): split <file> by <responsibility>`).
2. Write the tests of C3.1–C3.5 first, over `InMemory` in a temp store and a temp checkout with a vault.
3. `DaemonConfig` field, `run` → `serve` → `RouterShared` → the command context.
4. `vault/cloud.rs` by the layout and state doors: read the vault id (a version 1 vault has none: write the vault once
   through the existing capture write so it gets one, then send), `stat` for `meta.json` and create it when missing,
   `create` the version with meta `host` and `parent` = `last_version` (empty when none), then write the state. The
   host name comes from the daemon identity or the OS, lowercased by `Key::version`.
5. The verb, its access rule, and the `cloud` object of `vault.state` (`available` false and the rest null when the
   port is `None`).

<!-- STAGE 3: checks -->
**Checks:**
- C3.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(send_now_creates_a_version_and_meta_json)'`
  Claim: after a send, the in-memory adapter holds `vaults/<vault id>/meta.json` and one `vaults/<vault
  id>/versions/<utc>-<host>-<random>.vault` whose bytes equal the `.ralphy.vault` file
- C3.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_second_send_adds_a_version_and_keeps_one_meta_json)'`
  Claim: a second send creates a second version, keeps one `meta.json`, and its meta `parent` names the first
- C3.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(the_vault_state_shows_the_send)'`
  Claim: after a send, `vault.state` gives `cloud.state` `sent` with `sent_at` the send time
- C3.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_failed_send_is_shown_as_failed)'`
  Claim: a provider that answers `Unreachable` leaves `cloud.state` `failed` with a plain `error`, and the vault file
  unchanged
- C3.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_bearer_cannot_send_a_vault)'`
  Claim: `vault.cloud.send` from a bearer is refused
- C3.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(without_a_provider_the_cloud_is_not_available)'`
  Claim: with no port, `vault.state` gives `cloud.available` false
Verify script: `docs/plans/cloud-storage-1324-a-verify-stage-3.py`

<!-- STAGE 3: manual -->
**Manual verification (if any):** none
<!-- END STAGE 3 -->
---

<!-- BEGIN STAGE 4 -->
## Stage 4 - Send now and the cloud state in the vault modal
<!-- STAGE 4: tier-effort -->
**Tier:** standard
**Effort:** standard
<!-- STAGE 4: tier-rationale -->
**Tier rationale:** A new module and a row in an existing modal, from components the design system lists.
<!-- STAGE 4: size -->
**Size:** ~20k tokens (`wb-vault-dialog.ts`, `wb-vault-dialog.part.html`, `wb-vault-store.ts`, `ui-tests/index.mjs`,
one vault UI test as the precedent)
**Depends on:** Stage 3
<!-- STAGE 4: items -->
**Items:** #1326
<!-- STAGE 4: scope -->
**Scope:** The vault modal shows the cloud state of its checkout (sent N minutes ago, pending, failed) and a Send now
button, when the daemon has a storage provider.
**Commit subject:** `feat(ade): Send now and the cloud state in the vault modal`

<!-- STAGE 4: files -->
**Files:**
- `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts` - new Alpine component: reads `cloud` of `vault.state`, sends
  `vault.cloud.send`, shows the state
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - the cloud row (bindings only)
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts` - the `cloud` field of the state type
- `crates/ralphy-daemon/assets/ui/wb-app.ts` - register the component, only if components are registered there
- `crates/ralphy-daemon/ui-tests/wb-vault-cloud.test.mjs` - new
- `crates/ralphy-daemon/ui-tests/index.mjs` - import the new test file
- `docs/DESIGN-SYSTEM.md` - the cloud row, if it is not built from a listed component as is
- `changelog.d/1326.md` - `kind: internal`: the cloud storage port and the vault id

<!-- STAGE 4: order -->
**Order of operations:**
1. Write the UI tests of C4.1–C4.4 first.
2. The component and the row; "Sent 3 minutes ago" from `sent_at` with the relative-time helper the ADE already has
   (grep for it); "Sending…" while the request runs; "Failed: <error>" on failure.
3. The changelog fragment.

<!-- STAGE 4: checks -->
**Checks:**
- C4.1 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the vault modal hides the cloud row without a provider)`
  Claim: with `cloud.available` false the modal has no cloud row
- C4.2 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the vault modal shows when the vault was sent)`
  Claim: with `state` `sent` and `sent_at` 3 minutes ago the row reads `Sent 3 minutes ago`
- C4.3 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: send now sends the vault and shows it is pending)`
  Claim: Send now sends `vault.cloud.send` for the checkout and shows `Sending` until the reply
- C4.4 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the vault modal shows a failed send with its reason)`
  Claim: a `failed` state shows the error text
- C4.5 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragments pass the check
Verify script: `docs/plans/cloud-storage-1324-a-verify-stage-4.py`

<!-- STAGE 4: manual -->
**Manual verification (if any):** none
<!-- END STAGE 4 -->
---
