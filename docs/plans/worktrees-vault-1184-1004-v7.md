# Vault 7/7: the vault CLI and vault run (#1045) - Staged Execution Plan

<!-- scaffolded 2026-12-09 via staged-plan/lib/scaffold.py -->

## Execution model (READ FIRST)
Run the plan as written, whoever the parent is: each stage in its own fresh
subagent, launched over the `Depends on:` graph, integrated one at a time and
green at every integration, the reviewer gate as configured. Staging was
settled when the plan was approved; a track that looks small still runs this way.

0. **Pre-execution gate**, before any stage:
   ```
   python3 -B docs/plans/_verify.py gate docs/plans/worktrees-vault-1184-1004-v7.md
   ```
   (`python` where `python3` is absent.) It ends with the stage index. Non-zero:
   abort, surface the offending lines, and fix the plan; the gate is never
   bypassed. `[WARN]` lines do not block.
1. **Parent** reads the plan down to `## Stages` in one read, plus the stage
   index the gate prints in step 0 — enough to schedule the graph. It reads a
   stage's block when it launches or integrates that stage. **Subagents** read
   one document: the brief their prompt names (step 3), never the plan.
   **Run log:** `docs/plans/logs/worktrees-vault-1184-1004-v7-run.md` is the parent's memory; one
   line per event:
   ```
   python3 -B docs/plans/_verify.py run-log docs/plans/worktrees-vault-1184-1004-v7.md <N> <event> "<detail>"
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
     `python3 -B docs/plans/_verify.py brief docs/plans/worktrees-vault-1184-1004-v7.md <N>`, verbatim.
     The command writes the stage's brief to
     `docs/plans/logs/worktrees-vault-1184-1004-v7-stage-<N>-brief.md` (a retry gets `-brief-2.md`)
   - description: the stage title
   - `model` per Tier/Effort (`## Executor adapter`)
   - **in place** (foreground, the main working tree) when it is the only
     stage in flight at launch; otherwise **isolated**: background, in its own
     worktree of the current `HEAD` on a branch of its own
     (`staged/worktrees-vault-1184-1004-v7/stage-N` when you create it; whatever name the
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
     ran on. `python3 -B docs/plans/_verify.py verified docs/plans/worktrees-vault-1184-1004-v7.md <N>`:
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
   `python3 -B docs/plans/_verify.py verify-all docs/plans/worktrees-vault-1184-1004-v7.md` (every
   stage's proofs, stamped). Run the `## Reviewer gate` unless `none`, fill
   `## End-to-end summary`, and commit the plan and the reviewer output as
   `docs(plans): close worktrees-vault-1184-1004-v7 with end-to-end summary`, so the tree ends clean.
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
- Reviewer: deep  # secrets reach a child's environment + a public CLI command group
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
`chore(plans): land worktrees-vault-1184-1004-v7 staged plan + verify scripts`: the plan, `_verify.py`,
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
Phase V7 of program `worktrees-vault-1184-1004`, issue #1045. Decision: ADR-0092 D10–D14 and the V1 amendment.
Base: the tip of phase V4 (which holds V1 and V2); branch `feat/1045-vault-cli`.

Facts read by the planner on 2026-12-09:
- The CLI reaches the daemon with `ureq` and the daemon token (`ralphy_daemon::auth::effective_token()`), one
  `ureq::Agent` per call site (`host.rs` `nudge`, `daemon/confirm.rs`); `POST /api/command` answers a verb with one
  reply. The CLI's clap enum is `cli.rs` (464 lines); its dispatch is `main.rs` (488 lines). Output goes through
  `output.rs` (`out!`, `outln!`, `eoutln!`).
- Test children live in `src/bin/*_test_child.rs`; the daemon's `child_env_hygiene` test shows the environment pattern.

Decisions taken in planning:
- **The bearer scope opens** in V1's access function for `vault.list`, `vault.show`, `vault.env`, `vault.set` and
  `vault.add` (checkout files only). `vault.env` replies the environment for the named secrets and the hidden values
  to mask; it is the one reply that carries hidden values to a bearer, and each call is recorded (D13).
- **The checkout of the current directory:** the CLI sends its absolute `cwd`; the daemon finds the registered repo or
  Checkout that holds it, else refuses ("This folder is not in a project the daemon knows."). There is no flag to
  name another checkout (D12).
- **The record of uses** is `<store>/vaults/<id>.uses.jsonl`, appended owner-only (`append_owner_only`), one line
  `{"verb": "run"|"set", "secret", "program", "args", "time", "origin"}`; `origin` is the console or run id the CLI
  finds in its environment, else `terminal`.
- **Masking** reads the child's stdout and stderr in chunks and keeps the last `longest value - 1` bytes back, so a
  value split across two reads is still replaced by `***`.
- The `--help` text and errors cite no ADR; the user guide says the masking stops an accident, not an agent that
  encodes a value or writes it to a file.

## Swept (requirements the source did not state)
Each theme resolves to the check ids that cover it, to `existing: <where the
code already enforces it>`, or to `not in scope — <why>`. Every theme gets an
answer; none is passed over in silence.
- validation: C1.3, C1.5 (variable names; a duplicate fails before the spawn), C2.2, C2.5
- failure modes: C1.8, C2.6 (a closed vault fails with no prompt)
- idempotency / retry: not in scope — `run` runs the command the agent gives, once
- authorization: C1.1 (the bearer scope), C1.7 (a folder outside every checkout), C2.7
- concurrency / ordering: existing: the record is appended line by line, owner-only
- data lifecycle: C1.6 (each `run` and `set` recorded, never the environment)
- external-dependency failure: C2.6 (no daemon or a closed vault: a message, no prompt, exit non-zero)
- state transitions: not in scope — the CLI changes no vault state but `set` and `add`
- observability: C1.9 (the record in the modal), C2.8 (no hidden value in a log or the record)

## One-way doors
Choices whose reversal costs more than a refactor: a persisted schema, a
contract someone else consumes, a new dependency, a data backfill, a pattern
the codebase does not have yet. Each row: the literal shape the next person
will copy, and the alternative rejected — named with the property that
disqualified it ("cannot express the next state", never "cleaner"). Stages
build to these rows; a stage that finds a new door records it in its report.

- **`ralphy vault list|show|run|set|add`** — shape: `run --secret <name>... -- <command> [args]` (at least one
  `--secret`), variable `<SECRET>_<FIELD>` in upper case with every non-alphanumeric character as `_`, unless the field
  has its own name; `set <secret> <field> [--hidden]` reads stdin only. Rejected: `vault get` — D11.
- **Verb `vault.env` and the bearer scope** — shape: by `## Context`. Rejected: the CLI reading the key store itself —
  the fact index forbids a read of `.ralphy.vault` outside the daemon.
- **The record of uses** — shape: by `## Context`. Rejected: the record inside the vault — D13 keeps it in the store.

## Global conventions
- Stage gates: while working, run only the stage's named proofs (`cargo nextest run -p <crate> --locked -E
  'test(<name>)'`, `node --test crates/ralphy-daemon/ui-tests`). After the commit, the verify script runs ONE `cargo
  run -q -p xtask -- gate --fast` (8–10 min on Windows: every lint row, the UI suite, the daemon's source pins), then
  the whole nextest suite of each crate the stage changes, which is also the proof run. At integration the parent
  re-runs the proofs (`STAGED_PLAN_PROOFS_ONLY=1`) but not the gate when the stage's gate log at the same commit is
  green (the operator approved this on 2026-12-06); a cherry-picked stage keeps the full gate.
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
    new trait, generic or crate without a second caller.
- Every new test is seen red alone: apply one production mutation, see only the new test fail, revert, and write `red:
    <file> <mutation> fails <test>` in the commit body. Tests live next to the code (`#[cfg(test)]`, a sibling
    `tests.rs`); a test helper child binary is `src/bin/<name>_test_child.rs`.
- Changelog: one fragment per phase, `changelog.d/<issue>.md`, in the phase's last stage (`kind: internal` for a
    refactor); check with `cargo run -q -p xtask -- changelog --check`. Never edit `CHANGELOG.md`.
- Line endings: write every file with LF (Python `newline='\n'`); CRLF failed oxfmt and editorconfig before. A working
    copy with CRLF under `eol=lf`: `git rm --cached <f>` then `git checkout <f>`. Write scripts and multi-line files
    with the editor tool, never a Bash heredoc (it mangles `\`). When the `oxfmt` step fails, the first command of its
    log without `--check` writes the format.
- Judge a command by its exit code, never through `| tail`: log to a file and print `$?`.
- Processes: never stop a process by its name (`taskkill /IM ralphy.exe` and the like): the operator's own daemon runs
    on this machine. Stop only a PID your own script started, through its handle. Never run
    `scripts/update-ralphy.ps1` and never restart the installed daemon.
- Browser checks of the ADE (`tests/browser/<area>/`, rules in docs/TESTING.md → Browser checks) run against a scratch
    daemon: `RALPHY_DAEMON_DIR` set to a fresh temp dir, a port the script finds free at run time (bind
    `127.0.0.1:0`), never 7257. In a phase tree, `unset CARGO_TARGET_DIR` before the first build; then
    `RALPHY_TEST_SKIP_BUILD=1`. Screenshots go to `.ralphy/screenshots/` (gitignored).
- Vendor CLIs are never run live in this plan, with or without bypass flags: a vendor's behavior is proven by unit
    tests of the command line, the generated config or the guard's answer. A live probe is a post-merge item for the
    operator.
- The daemon does not import `ralphy-core` and runs no git of its own (ADR-0032 §10, ADR-0069; the spawn-site ratchet
    baseline is zero in `crates/ralphy-daemon/src`): a change to a repo is a `ralphy` invocation (a Spawn verb's
    argv), a read-only git fact goes through `ralphy-git-read` and its `READ_ONLY` list. A new browser capability is a
    verb in the registry (`crates/ralphy-daemon/src/dispatch/verb.rs` after phase P0), not a new route (ADR-0036 §1).
- ADE code: new code is a `.ts` module, never `.js`; `import type` for a type; the markup holds bindings only (no HTML
    comment; an Alpine attribute is one member read or one call); a new `*.test.mjs` runs only when
    `crates/ralphy-daemon/ui-tests/index.mjs` imports it; build from a component docs/DESIGN-SYSTEM.md lists, and a
    new icon is Lucide (`<svg x-icon="'…'">`). jscpd fails a pull request on a new duplicated block.
- Text a user reads (UI, log lines, `--help`, errors, changelog) never cites an ADR or an issue number and uses plain,
    literal English with no tool jargon; cite the ADR in a `//` comment next to the code.
- Cross-platform: build paths with `std::path`, temp dirs with `tempfile`, spawn programs directly with their
    arguments. Windows is proven here; `cfg(unix)` code is proven by the release workflow before the tag, or in WSL
    Ubuntu-22.04 with `CARGO_TARGET_DIR=$HOME/ralphy-target-wsl` when a stage names it.
- Subagents read the AGENTS.md of the session start: this list carries the rules that matter here.
- Vault secrets in tests: every test that writes a password or a hidden value uses a value no other test uses (e.g.
    `correct-horse-vault-<test>`), so a leak check can grep logs, audit records and replies for it. A password or
    hidden value never goes into a log line, an event, an error, an audit record or a panic message (ADR-0092 D14):
    format errors say what failed, never with what.
- The vault verbs live in `crates/ralphy-daemon/src/vault/`; each phase puts its verbs in its own child module of
    `vault/verbs/` and adds only its arms to `vault/verbs.rs`, and its ADE logic in its own `wb-vault-*.ts` module
    with one section block at the end of the body of `wb-vault-dialog.part.html` (parts cannot nest), so parallel
    phases meet only at those lines.
- The access rule is one function over `VaultCaller` (`vault/access.rs`, from V1): a verb decides its caller scope
    there, never in a handler.
- Vault verbs (parent ruling 2026-12-10, from V1 Stage 2): a vault verb that changes state is `EffectClass::Native`
  (in-daemon, answered only by the daemon the browser talks to), never `Mutate`; reads are `Observe`. A refusal or
  failure of a vault verb is a `DaemonFailure` variant (`crates/ralphy-daemon/src/wording.rs`) with its entry in
  `assets/wording/daemon.json`, never a free-text `"message"`/`"reason"`/`"error"` key: the
  ratchets `failure_cli_text_verbs_match_the_baseline` and `failure_free_text_matches_the_baseline` may not rise.
  Both files are a consequence of any stage that adds a vault verb or refusal.
  A new vault verb also gets its shared reply fixture `crates/ralphy-daemon/ui-tests/fixtures/<verb>[--variant].json`
  and a UI test that calls `fixture("<name>")` on it, in the same stage (ratchet
  `message_types_without_a_shared_reply_match_the_baseline`); the fixtures, the test and `ui-tests/index.mjs` are a
  consequence. The catalog is `assets/wording/daemon.json` at the repo root.
  A flat vault reply also needs its row in `FLAT_REPLIES` (`crates/xtask/tests/ui_contract/reply_fields.rs`),
  pointing at the file that writes it. Prove a fixture is the real reply by comparing a daemon test's reply with it
  (`assert_shared` in `vault/tests/keystore.rs`). Run `cargo nextest run -p xtask --locked --no-fail-fast` once
  before the verify run.
- Invariants: English in every file and commit; words from `CONTEXT.md` only (**Checkout**, **Agent worktree**, the
  **primary**, **Vault**, **Vault entry**, **Vault secret**, **peer**; a tree no agent made is a tree of the
  operator). `ralphy-core` stays vendor-free (no vendor name in core strings either, ADR-0100 D14). The public Rust
  API of each crate keeps its paths (add or re-export, never move). The ADR-0040 vendor inventory does not change.
  Where the code and the ADR differ, the ADR wins unless this plan records an amendment. The vault is written in the
  working tree and never committed or pushed by Ralphy, and no git command changes it (ADR-0092 D2); git facts are
  read through `ralphy-git-read` only.
- Commit style: one commit per stage, holding the code and its report
  `worktrees-vault-1184-1004-v7-stage-{N}-report.md`; the End-to-end summary maps stage to SHA. A stage whose `Files:`
  line says `split first` makes that split commit before its stage commit, with the subject
  `refactor(<crate>): split <file> by <responsibility>`. Trailer: `Co-Authored-By: $EXECUTOR_NAME
  $EXECUTOR_EMAIL`, as the executor names itself (its own attribution rule wins; without a name, no
  trailer). The body carries one `red: <file> <mutation> fails <test>` line per new test.
- Staging: the stage's files, consequences and report by explicit path; never `git add -A`.
- Worktree setup: the phase tree is `git worktree add C:/Dev/ralphy/.claude/worktrees/worktrees-vault-1184-1004-v7 -b
  feat/1045-vault-cli feat/1001-vault-secrets`, made by the parent before Stage 1; the plan and the verify scripts are
  tracked, so the tree has them. Every shell in the tree runs with `CARGO_TARGET_DIR` unset (cargo then builds in
  `<tree>/target`; the verify scripts set it so), so two phases never share a target dir and a test never runs the
  binary of another tree. A stage isolated inside the phase gets its own worktree from the phase branch, with the same
  rule.
- Shared runtime: the daemon tests start loopback daemons on `127.0.0.1:0`, each with its own temp `RALPHY_DAEMON_DIR`
  (the key store lives there); a checkout under test is a temp git repo. The browser check picks its own free port and
  store. No proof reads or writes `~/.ralphy`.

## Hand-off prompt
`_verify.py brief` (`## Execution model` step 3) fills this prompt per stage and
follows it with the stage block and the plan sections the stage works under.

<!-- BEGIN HANDOFF TEMPLATE -->
```text
You are executing Stage {{N}} of Vault 7/7: the vault CLI and vault run (#1045).
This brief is your whole hand-off: this prompt, your stage block (your spec), and
the sections of C:/Dev/ralphy/docs/plans/worktrees-vault-1184-1004-v7.md you work under. The plan file is the
parent's. Read also the repo's agent instructions, whichever exist:
`C:\Dev\ralphy/AGENTS.md`, `C:\Dev\ralphy/CLAUDE.md`, or your executor's equivalent.

Repo root: C:/Dev/ralphy
Branch: `feat/1045-vault-cli` (the phase tree's branch)
Your working tree is `git rev-parse --show-toplevel` from where you start; when it
differs from the repo root (or a `Working directory:` line ends this prompt), that
worktree replaces the repo root everywhere and you commit on its branch.
Platform: Windows 11, Git Bash and PowerShell 7  (Windows: use bash syntax, forward slashes)

Status: every stage your `Depends on:` names is integrated green at your starting
`HEAD`; build only on what they wrote, since other stages may still be running.
Git is the source of truth: `git log --oneline`, `git show --stat <sha>`, and for a
specific surprise `docs/plans/worktrees-vault-1184-1004-v7-stage-K-report.md`. Line numbers drift; grep for symbols.

Your scope: Stage {{N}} only - {{TITLE}}. Items: {{ITEMS}}.

Done means: your Order of operations ran (a named procedure runs its recipe from
`Procedures` on the step's input), every Check's proof and every Stage gate passes,
and the commit step below closed the stage. Ground rules and the return:
`Hand-off conventions` below.

Commit step: fill `docs/plans/_report-template.md` into
`docs/plans/worktrees-vault-1184-1004-v7-stage-{{N}}-report.md`, then commit it with the code, as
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
   `C:\Dev\ralphy/docs/plans/logs/worktrees-vault-1184-1004-v7-stage-0-baseline.log` (gitignored) and
   return the same summary to the parent.
2. Apply the working-tree policy from `## Execution policy`:
   - clean-required: tree must be clean; if not, abort.
   - stash-authorized: `git stash push -u -m "staged-plan-worktrees-vault-1184-1004-v7-pre"`; record stash ref in the log + parent summary.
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
`docs/plans/reports/worktrees-vault-1184-1004-v7_reviewer_<seq>.md`, `<seq>` from `001` per run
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
| `crates/ralphy-daemon/src/vault/access.rs` | 1 |
| `crates/ralphy-daemon/src/vault/verbs/cli.rs` | 1 |
| `crates/ralphy-daemon/src/vault/verbs.rs` | 1 |
| `crates/ralphy-daemon/src/vault/locate.rs` | 1 |
| `crates/ralphy-daemon/src/vault/uses.rs` | 1 |
| `crates/ralphy-daemon/src/vault.rs` | 1 |
| `crates/ralphy-daemon/src/dispatch/verb.rs` | 1 |
| `crates/ralphy-daemon/src/dispatch/tests.rs` | 1 |
| `crates/ralphy-daemon/src/vault/tests/cli.rs` | 1 |
| `crates/ralphy-daemon/src/vault/tests.rs` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-vault-uses.ts` | 1 |
| `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` | 1 |
| `crates/ralphy-daemon/ui-tests/wb-vault-uses.test.mjs` | 1 |
| `crates/ralphy-daemon/ui-tests/index.mjs` | 1 |
| `crates/ralphy-cli/src/vault.rs` | 2 |
| `crates/ralphy-cli/src/vault/client.rs` | 2 |
| `crates/ralphy-cli/src/vault/run.rs` | 2 |
| `crates/ralphy-cli/src/cli.rs` | 2 |
| `crates/ralphy-cli/src/main.rs` | 2 |
| `crates/ralphy-cli/src/bin/vault_env_test_child.rs` | 2 |
| `crates/ralphy-cli/Cargo.toml` | 2 |
| `crates/ralphy-cli/tests/verbs/vault_cli.rs` | 2 |
| `crates/ralphy-cli/tests/verbs/main.rs` | 2 |
| `docs/vault.md` | 2 |
| `changelog.d/1045.md` | 2 |

## End-to-end verification (after final stage)
Manual, for the operator after the merge (the epic's last criterion): in a console, an agent runs a command through
`ralphy vault run --secret <name> -- <command>` that prints its environment, and the transcript has `***` where the
hidden value would be. ADR-0092 then moves to accepted, in its own docs change.

## End-to-end summary (parent fills after final stage)
| Stage | Title | Tier | Effort | Model used | Checks proven | Commit SHA | Status | Report |
|-------|-------|------|--------|------------|---------------|------------|--------|--------|
<!-- one row per stage. `Model used`: what the executor selected for the Tier/Effort.
`Checks proven`: `proven/total` from the `verify-all` stamps at the final `HEAD`. -->
| 1 | The daemon side of the vault CLI and the record of uses | critical | extended | opus | 9/9 | 4de3ed72 | green | stage-1-report |
| 2 | ralphy vault and the masking of run | critical | extended | opus | 10/10 | 28c3ad37 | green | stage-2-report |

Ruled at Stage 1: `vault.env` and `vault.set` are under the clear-text rule. Reviewer (deep, 5 faults injected, 3
survived): pass-with-notes; split 95fa26f4 and fix 71dd862d (tests for the surviving faults, a Windows retry of the
vault-file rename, the masking limits in the docs, a bounded record of uses, a new CLI field hidden unless `--text`);
report `docs/plans/reports/worktrees-vault-1184-1004-v7_reviewer_001.md`. Final: Windows suite 4103 passed after the
fix, `gate --fast` green, doctests green, `verify-all` 2/2 green.

## Stages
<!-- STAGES: the parent's one-pass read ends above. Each block below is read
when its stage is launched or integrated, and copied into that stage's brief. -->

<!-- BEGIN STAGE 1 -->
## Stage 1 - The daemon side of the vault CLI and the record of uses
<!-- STAGE 1: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 1: tier-rationale -->
**Tier rationale:** Opens part of the vault to the daemon token, including the one reply that carries hidden values to
a process.
<!-- STAGE 1: size -->
**Size:** ~20k tokens (`vault/access.rs`, `vault/verbs.rs`, `vault/secrets.rs`, `owner_only.rs`, `registry.rs`)
**Depends on:** none
<!-- STAGE 1: items -->
**Items:** #1045
<!-- STAGE 1: scope -->
**Scope:** The daemon gives the CLI's verbs to the daemon token, finds the checkout of a folder, and records each use,
which the modal shows.
**Commit subject:** `feat(daemon): the vault verbs of the CLI and the record of uses`

<!-- STAGE 1: files -->
**Files:**
- `crates/ralphy-daemon/src/vault/access.rs` - the bearer scope of `## Context`
- `crates/ralphy-daemon/src/vault/verbs/cli.rs` - new: `vault.show`, `vault.env`, `vault.set`, the bearer `vault.list` reply
- `crates/ralphy-daemon/src/vault/verbs.rs` - their arms
- `crates/ralphy-daemon/src/vault/locate.rs` - the checkout that holds a `cwd`
- `crates/ralphy-daemon/src/vault/uses.rs` - new: the record of uses
- `crates/ralphy-daemon/src/vault.rs` - `mod uses;`
- `crates/ralphy-daemon/src/dispatch/verb.rs` - the three new verbs
- `crates/ralphy-daemon/src/dispatch/tests.rs` - their rows
- `crates/ralphy-daemon/src/vault/tests/cli.rs` - new: tests of the bearer verbs and the record
- `crates/ralphy-daemon/src/vault/tests.rs` - one `mod cli;` line
- `crates/ralphy-daemon/assets/ui/wb-vault-uses.ts` - new: the record section of the modal
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - the record section block
- `crates/ralphy-daemon/ui-tests/wb-vault-uses.test.mjs` - new: the section's test
- `crates/ralphy-daemon/ui-tests/index.mjs` - imports the new test file

**Learned in V1 to V4 (parent, 2026-12-10):**
- `vault/access.rs` has two clear-text rules after the bearer scope: `carries_password` (`vault-password-in-clear`)
  and `carries_hidden_value` (`vault-secret-in-clear`, today `Reveal` and `SecretSave`). Ruling: `vault.env` (its
  reply carries hidden values) and `vault.set` (its payload carries one) are in `carries_hidden_value` too, so a
  bearer on a forwarded or plain-http request gets no value. Both matches stay exhaustive, with no wildcard.
- A save that leaves out a field's `env` clears its variable name, and a field sent without `value` keeps its value;
  a hidden field becomes text only with a new value (`vault-kind-needs-value`). `vault.set` sends the field's
  current `env` and kind, so a set changes the value only.
- Every write of the vault file goes through `capture::change` (`vault/capture.rs`, 475 lines: split it first if
  this stage grows it). The record of uses is not the vault file: write it owner-only (`owner_only.rs`).
- `every_vault_verb()` in `src/tests/vault_access.rs` must name the new verbs; it is checked against the registry,
  and the bearer and peer refusal tests loop over it. Two tests in `dispatch/tests.rs` pin the verb count.
- `crates/ralphy-daemon/assets/ui/globals.d.ts` is at 494 lines: if the new section needs a typed event there,
  split it first (its own commit). `dispatch/verb.rs` is at 464 lines; three verbs keep it under the cap here.
- A new ADE module is registered in `main.ts`, `ui-tests/harness.mjs` (`MODULE_COMPONENTS`) and
  `src/tests/shell_modules.rs` (`SHELL_FAMILY`): consequences. New Rust lines take no `[]` indexing
  (`lint-added`); clippy refuses `map_err` that drops the error. gitleaks flags `let password = "..."` in tests.
  The report's Deviations take one path per bullet.
- Stage 0 baseline: V4's final gates at `8905bce6` (Windows suite 4069 passed, `gate --fast` green); not re-run.

<!-- STAGE 1: order -->
**Order of operations:**
1. Write the tests of C1.1–C1.9 first.
2. The scope, `locate`, the verbs, the record, the section.

<!-- STAGE 1: checks -->
**Checks:**
- C1.1 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_bearer_caller_reaches_the_cli_verbs_only)'`
  Claim: a table of 9 verbs: the 5 CLI verbs answer a bearer; remove, restore, reveal and open refuse it
- C1.2 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(list_and_show_never_carry_a_hidden_value)'`
  Claim: the replies of `vault.list` and `vault.show` do not contain the hidden marker string
- C1.3 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(env_names_follow_secret_underscore_field_in_upper_case)'`
  Claim: secret `my-api`, field `token` gives `MY_API_TOKEN`
- C1.4 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_field_s_own_variable_name_wins)'`
  Claim: a field with `env: GITHUB_TOKEN` gives `GITHUB_TOKEN`
- C1.5 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(two_fields_with_one_variable_name_fail_naming_both)'`
  Claim: `vault.env` for two secrets giving one name fails, naming both fields
- C1.6 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(each_env_and_set_is_recorded_without_the_environment)'`
  Claim: one record line per call, with secret, program, args, time and origin, and no value
- C1.7 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_folder_outside_every_checkout_is_refused)'`
  Claim: `vault.list` with a `cwd` outside every registered checkout is refused
- C1.8 · Proof: `cargo nextest run -p ralphy-daemon --locked -E 'test(a_closed_vault_fails_every_cli_verb_with_the_open_it_message)'`
  Claim: each CLI verb on a closed vault replies "Open the vault in the workbench first."
- C1.9 · Proof: `node --test crates/ralphy-daemon/ui-tests (test: the record of uses shows secret program time and origin)`
  Claim: each record line shows its secret, program, time and origin
Verify script: `docs/plans/worktrees-vault-1184-1004-v7-verify-stage-1.py`

<!-- STAGE 1: manual -->
**Manual verification (if any):** none
<!-- END STAGE 1 -->
---

<!-- BEGIN STAGE 2 -->
## Stage 2 - ralphy vault and the masking of run
<!-- STAGE 2: tier-effort -->
**Tier:** critical
**Effort:** extended
<!-- STAGE 2: tier-rationale -->
**Tier rationale:** `run` puts hidden values into a child's environment and must mask them in its output; a public
command group.
<!-- STAGE 2: size -->
**Size:** ~25k tokens (`cli.rs`, `main.rs`, `host.rs`, `output.rs`, `child_env.rs`, a test child)
**Depends on:** Stage 1
<!-- STAGE 2: items -->
**Items:** #1045
<!-- STAGE 2: scope -->
**Scope:** `ralphy vault list|show|run|set|add` work on the vault of the current checkout, and `run` masks every
hidden value in the command's output.
**Commit subject:** `feat(cli): ralphy vault and the masking of vault run`

<!-- STAGE 2: files -->
**Files:**
- `crates/ralphy-cli/src/vault.rs` - new: `VaultCommand` and its dispatch
- `crates/ralphy-cli/src/vault/client.rs` - new: `POST /api/command` with the daemon token
- `crates/ralphy-cli/src/vault/run.rs` - new: environment, warnings, spawn, masking
- `crates/ralphy-cli/src/cli.rs` - no split: one `Vault(vault::VaultCommand)` variant (464 → 466 lines)
- `crates/ralphy-cli/src/main.rs` - no split: one dispatch line (488 → 489)
- `crates/ralphy-cli/src/bin/vault_env_test_child.rs` - new: prints its environment and its arguments
- `crates/ralphy-cli/Cargo.toml` - the `[[bin]]` entry of the test child, if the crate lists bins
- `crates/ralphy-cli/tests/verbs/vault_cli.rs` - new: tests against a loopback daemon
- `crates/ralphy-cli/tests/verbs/main.rs` - one `mod vault_cli;` line
- `docs/vault.md` - the CLI section, and what the masking does not stop
- `changelog.d/1045.md` - one sentence: agents run commands with vault secrets, masked in the output

**Learned in Stage 1:** the payloads the CLI sends (`cwd` absolute, the bearer never sends `repo`):
`vault.list {cwd}`, `vault.show {cwd, secret}`, `vault.env {cwd, secrets, program, args?, origin?}`,
`vault.set {cwd, secret, field, value, hidden?, program?, args?, origin?}`, `vault.add {cwd, path}`. `vault.env`
replies `{env: [{name, value, hidden}]}`; mask exactly the values with `hidden: true`. Refusals the CLI shows as
they come: `vault-folder-outside-projects`, `vault-closed-for-the-cli` (remedy: open the vault in the workbench),
`vault-same-variable` (names both fields), `vault-secret-in-clear`. The record of uses is written by the daemon
(one line per call; `origin` defaults to `terminal`), so the CLI records nothing itself. The reply fixtures
`vault.show`, `vault.env`, `vault.set` exist in `ui-tests/fixtures/`; a CLI test can read them as the daemon's
shape. Output goes through `crates/ralphy-cli/src/output.rs` (`out!`, `outln!`, `eoutln!`); a print elsewhere
fails the lint. Subprocess behavior is tested against the Rust test child, never a shell script.

<!-- STAGE 2: order -->
**Order of operations:**
1. Write the tests of C2.1–C2.8 first (a daemon on a free port, a temp store, a vault created and opened through
   `/api/command` as the operator, then the CLI with the token).
2. The command group, the client, `run`; the guide; the fragment.

<!-- STAGE 2: checks -->
**Checks:**
- C2.1 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(run_masks_every_hidden_value_in_the_child_output)'`
  Claim: the test child prints its environment and the output has `***` for each hidden value
- C2.2 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(a_value_split_across_two_reads_is_masked)'`
  Claim: a value written in two halves with a flush between them is still `***`
- C2.3 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(run_with_no_secret_is_refused)'`
  Claim: `vault run -- x` exits non-zero before any spawn
- C2.4 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(run_returns_the_exit_code_of_the_command)'`
  Claim: a child that exits 7 makes `vault run` exit 7
- C2.5 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(set_reads_the_value_from_stdin_and_refuses_it_as_an_argument)'`
  Claim: `vault set s f` stores stdin; a value given as an argument is refused
- C2.6 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(every_command_fails_without_a_prompt_when_the_vault_is_closed)'`
  Claim: each of the 5 commands exits non-zero with stdin closed and the open-it message
- C2.7 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(a_command_outside_a_checkout_does_not_reach_the_vault)'`
  Claim: `vault list` from a temp folder outside the project exits non-zero
- C2.8 · Proof: `cargo nextest run -p ralphy-cli --locked -E 'test(the_hidden_value_is_in_no_log_line_or_record_of_use)'`
  Claim: after `run`, the temp store's daemon log and record of uses do not contain the value
- C2.9 · Proof: `grep -nE '"[^"\n]*ADR-[0-9]|^\s*///.*ADR-' crates/ralphy-cli/src/vault.rs crates/ralphy-cli/src/vault/ (none)`
  Claim: no string literal or `///` help line of the vault commands cites an ADR
- C2.10 · Proof: `cargo run -q -p xtask -- changelog --check`
  Claim: the changelog fragment `changelog.d/1045.md` passes the changelog check
Verify script: `docs/plans/worktrees-vault-1184-1004-v7-verify-stage-2.py`

<!-- STAGE 2: manual -->
**Manual verification (if any):** none
<!-- END STAGE 2 -->
---
