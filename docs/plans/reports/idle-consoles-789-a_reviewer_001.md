# Reviewer gate 001: idle-consoles-789 phase A

Final verdict: pass-with-fixes. F1 is fixed. F2 and F3 are open for a human.

## Reviewer verdict

**Verdict: pass-with-notes.** No finding blocks the phase. One fault survived (F1).
It is a gap in a test, not a defect in the product. The arbiter should classify it
`must-fix`: the fix is one line of test data in a file of the plan.

Review range: `c3a59734b..HEAD` (HEAD = `b103a2581`). The review covers 17 commits and
83 files. Level: deep. The check is on Windows only.

### Findings, ranked

| # | file:line | Severity | Finding |
|---|-----------|----------|---------|
| F1 | `crates/ralphy-daemon/src/process_registry/observers/survey.rs:303` (test), `:18` (`KEPT_DAYS`) | medium (test gap) | `old_survey_files_are_deleted` deletes a file 47 days old and keeps one 1 day old. So the 30-day limit is not pinned: the mutant `KEPT_DAYS = 45` survived. Fix: add test files dated 31 days and 30 days before `today`. The first must go and the second must stay. |
| F2 | `crates/ralphy-proc-util/src/container/cgroup.rs:152`, `crates/ralphy-daemon/src/session.rs:223` | low (Linux only, not compiled here) | Nothing calls `Leaf::remove`. Each closed console on Linux `cgroup` mode leaves an empty `console-<id>` folder under the unit cgroup until the unit stops. A launch that fails leaves one too. The kernel allows this, and `Leaf::make` accepts a folder that already exists. Still, the folders build up over a long uptime. Fix: on `close`, after `end()`, call `remove()` and log the error. This needs a design choice, because `cgroup.kill` acts asynchronously, so the call may need a retry. |
| F3 | `crates/ralphy-daemon/src/session/manager.rs:423` | low (perf) | `ConsoleMembers::totals` holds the session mutex while `Job::totals` opens each member to read its memory. A console with many processes blocks its input, resize and close for that time. This happens once a minute while the survey is on, and on each `/api/consoles` request. Possible fix: copy the member list or a handle out of the lock first. It is a design change, so it is not mechanical. |
| F4 | `crates/ralphy-daemon/src/routes/ws_command/survey_verbs.rs:26` | info | `turn` writes `daemon.toml` with blocking file I/O on the async socket task. `quota_verbs` does the same, so this follows the existing pattern. It is not a defect at this size. |
| F5 | `crates/ralphy-daemon/src/process_registry/kind.rs:64-67` | info | `alive_after` compares a `left_at` in seconds (times 1000) with the end of a turn in milliseconds. A process that left less than 1 s after the turn ended reads as `agent`. The error is in the safe direction: it never marks a short helper as work. Write this down for the slice 1 plan. |

Security lens (ADR-0072):
- `unsafe` FFI: each block has a SAFETY comment, and handles go into `OwnedHandle` at once.
- `Job::assign` ends the process when the assignment fails.
- `ReadyEvent::create` refuses a name that already exists, so no other process can hold the event first.
- The launcher opens only the event, never the job.
- `/api/consoles` sits in `area_routes`, behind the same auth as `/api/sessions`.
- The survey verbs are `Native`. They are answered before any relay to a peer.
- The survey folder is owner-only.

No security finding.

### Check table

The proof runs: `docs/plans/idle-consoles-789-a-verify-stage-<k>.py` for k = 1 to 8, at HEAD,
with the logs in the reviewer's scratchpad. Results: stage 1 10/11 (the known fail, below),
2 18/18, 3 17/17, 4 21/21, 5 19/19, 6 14/14, 7 15/15, 8 18/18.

| Check | Proof run | Evidence | Result |
|-------|-----------|----------|--------|
| C1.1-C1.3, C1.5, C1.6 | verify-stage-1 | research note `### Point 1..5`, 1 000 children count, ADR-0088 amendment "D3, decided" | pass |
| C1.4 | verify-stage-1 | ADR-0088 reads `Status: accepted` (C8.7 changed it on purpose) | fail, accepted (superseded by C8.7) |
| C2.1-C2.8 | verify-stage-2, `tests/job.rs`, `container.rs:175` | the job, the port, breakaway, facts, wait_ready, wire words | pass |
| C2.9 | Linux clippy in verify-stage-2 | `--target x86_64-unknown-linux-gnu` clippy -D warnings | pass (type-check only) |
| C3.1-C3.8 | verify-stage-3, `cgroup.rs` and `stat.rs` tests | step order, apply, leaf files, unknown is `None`, `cgroup.kill`, stat parser, unit_dir | pass |
| C3.9 | Linux clippy | as C2.9 | pass |
| C4.1-C4.5, C4.7 | verify-stage-4, `crates/ralphy-cli/tests/console_container.rs` | the whole tree ends; the launcher waits; a failed assign starts nothing; Ctrl+C; console id; cgroup enter | pass |
| C4.6, C4.9 | `ralphy-pty` batch tests | refusal on the inner line; `batch_refusal_table` in `batch.rs` | pass |
| C4.8 | `autostart/tests.rs` | `Delegate=yes` in `[Service]` | pass |
| C4.10 | `xtask oversized --check` | no file over a limit | pass |
| C5.1-C5.7 | verify-stage-5, `process_registry/tests.rs`, `api_sessions.rs` | resync enters and leaves rows, is idempotent, catches a missed member; null facts; retire; wire block; reused pid | pass |
| C6.1-C6.6 | verify-stage-6 | observers, kinds, smallest interval, sample fills the summary | pass |
| C7.1-C7.6 | verify-stage-7 | route mode and rows, MB table, exit 2, doctor line, no ADR in `--help` | pass |
| C8.1-C8.8 | verify-stage-8 | observer while on, line keys, old files deleted (see F1), refused inside a console, boolean payload, summary fixture, `Status: accepted`, changelog check | pass (C8.3 is weak: F1) |

Scope: stages 4 to 8 touched files that are not in the plan's first list. The parent added
each of them to the plan, and the commits `bec03e7ed`, `f9349d292`, `ea4eb7f6b`, `b47aff12d`
and `26376b007` record them. Nothing outside those lists changed.
The One-way doors hold:
- The wire words come from one enum (`ContainerMode::as_wire`), and `mode_in` reads them back.
- The `ProcessSummary` shape is pinned by C5.6.
- The survey line keys are pinned by C8.2.

Not checked here (known and accepted):
- 5 symlink tests fail on this machine.
- The Linux and macOS arms did not run; they only type-checked for Linux.
- The fourth `clippy::exit` exception (`console_launcher.rs` `exit_with`) has the operator's approval.

## Fault injection

The scratch worktree was `C:/Dev/ralphy/.claude/worktrees/789-p-fault` (`git worktree add --detach … HEAD`).
It shared the target folder of `789-p`. After the run it was removed with `git worktree remove --force`.
Each mutant was applied alone and then reverted.

| # | Surface | Mutation | Proof | Result |
|---|---------|----------|-------|--------|
| M1 | `proc-util/src/container/job.rs` `Job::create` | drop `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` | `ralphy-proc-util --test job dropping_the_job_ends_its_members` | killed (red) |
| M2 | `daemon/src/process_registry.rs` `match_members` | stop setting `left_at` on a gone member | `a_resync_enters_and_leaves_rows` | killed (tests.rs:87) |
| M3 | `daemon/src/process_registry/kind.rs` `alive_after` | `is_none_or` changed to `is_some_and` | `a_process_left_running_after_its_turn_is_work` | killed (tests.rs:249) |
| M4 | `daemon/src/process_registry/observers/survey.rs` | `KEPT_DAYS` 30 changed to 45 | `old_survey_files_are_deleted` | **survived**: F1 |
| M5 | `cli/src/console_launcher.rs` `enter` | skip `wait_for_job` | `ralphy-cli --test console_container the_launcher_waits_for_the_assignment` | killed (console_container.rs:194) |

## Arbiter classification

The parent is the arbiter. It agrees with the reviewer:
- F1 is must-fix. It is a real gap in a contract test, and the fix is mechanical.
- F2 is open. Removing a leaf after `cgroup.kill` needs a design choice and a retry.
- F3 is open. Reading the totals outside the session lock needs a design choice.
- F4 and F5 are nice-to-have. No change.

## Fixes applied

- F1: `old_survey_files_are_deleted` now has a file 31 days old, which is deleted, and a
  file 30 days old, which is kept. Red: with `KEPT_DAYS` set to 31, the test fails.

## Resolved by the parent

None.

## Pending

- F2: empty `console-<id>` cgroup folders on Linux. A human decides; this could be an issue.
- F3: the session lock is held while the totals read each process. A human decides.
- The Linux and macOS code is only type-checked here. The release workflow runs it.
