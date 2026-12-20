# Stage 2 — ralphy-proc-util: the Windows job container and the facts of one process — Post-stage report

**Backlog items:** ADR-0088 D2, D4, D5, D6, D11
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-a.md

## Files changed

- `crates/ralphy-proc-util/Cargo.toml` — `windows-sys` features `Win32_System_IO`,
  `Win32_System_JobObjects`, `Win32_System_ProcessStatus`. No new crate; `Cargo.lock` unchanged.
- `crates/ralphy-proc-util/src/lib.rs` — `pub mod container;` (493 lines).
- `crates/ralphy-proc-util/src/container.rs` (new) — `ContainerMode` + `as_wire()`, `ProcessFacts`
  (+ `ProcessFacts::unknown(pid)`), `Totals`, `MemberEvent`; re-exports; unit test
  `container_modes_have_their_wire_words`.
- `crates/ralphy-proc-util/src/container/job.rs` (new, Windows) — `JobPort::new`, `JobPort::next`,
  `Job::create(&JobPort, key)` (`KILL_ON_JOB_CLOSE | BREAKAWAY_OK`), `assign`, `members`, `totals`,
  `end`; `ReadyEvent::create`, `set`; `pub(super) fn wide`. Every handle is a `std` `OwnedHandle`.
- `crates/ralphy-proc-util/src/container/launcher_side.rs` (new, Windows) — `wait_ready(name,
  timeout)`, `ignore_ctrl_c()` (a handler routine that returns TRUE for Ctrl+C and Ctrl+Break).
- `crates/ralphy-proc-util/src/container/facts.rs` (new) — `process_facts(pid)` and `parents(pids)`
  on Windows; unknown facts / empty map elsewhere. Unit test
  `parents_names_the_parent_of_this_process`.
- `crates/ralphy-proc-util/src/bin/container_test_child.rs` (new) — `pid=` for itself, waits for a
  stdin line, starts N grandchildren (`pid=` each), `--leave-job` adds one with
  `CREATE_BREAKAWAY_FROM_JOB` (`left=`), prints `ready`, exits on stdin EOF. Grandchildren sleep 60 s.
- `crates/ralphy-proc-util/tests/job.rs` (new, `#![cfg(windows)]`) — proofs C2.1–C2.7.

## Gate results

- `cargo fmt --all --check`: pass.
- `cargo clippy --locked -p ralphy-proc-util --all-targets --all-features -- -D warnings`: pass.
- `cargo clippy --locked --target x86_64-unknown-linux-gnu -p ralphy-proc-util --all-targets -- -D warnings`: pass.
- `cargo run -q -p xtask -- oversized --check`: pass.
- `cargo run -q -p xtask -- complexity --check --base main`: pass (no new function at 7+).
- `cargo nextest run --locked -p ralphy-proc-util --no-fail-fast`: 86 passed, 3 skipped.

## Acceptance criteria audit

- [x] C2.1 `a_job_holds_a_grandchild_born_after_the_assign` — pass.
- [x] C2.2 `ending_a_job_ends_every_member` — pass.
- [x] C2.3 `dropping_the_job_ends_its_members` — pass.
- [x] C2.4 `the_port_reports_a_member_that_enters_and_leaves` — pass.
- [x] C2.5 `a_child_that_asks_for_breakaway_leaves_the_job` — pass.
- [x] C2.6 `process_facts_are_known_or_unknown` — pass.
- [x] C2.7 `wait_ready_returns_on_the_event_and_fails_on_timeout` — pass.
- [x] C2.8 `container_modes_have_their_wire_words` — pass.
- [x] C2.9 Linux clippy — pass.

Red, each mutation alone: no `KILL_ON_JOB_CLOSE` fails C2.3 only; `end` a no-op fails C2.2 only
(both hung on `Child::wait` until ended; the tests now poll with a 10 s bound instead); `NEW_PROCESS`
mapped to `None` fails C2.4; no `BREAKAWAY_OK` fails C2.5; `members` cut to 2 pids fails C2.1;
commit read as 0 fails C2.6; the exit-code check removed from `open_live` fails C2.6;
`WAIT_TIMEOUT` read as ready fails C2.7; `process_group` wire word fails C2.8; `parents` unfiltered
fails `parents_names_the_parent_of_this_process`.

## Decisions

- **`ProcessFacts::created` is Unix milliseconds**, not a raw `FILETIME`. D7 compares it with turn
  times, and Stage 3 (Linux) must give the same unit. Rejected: `FILETIME` ticks — a Windows-only
  unit that a Linux row cannot express.
- **`Job::assign` ends the process when the assignment fails**, through the handle it opened for
  the assignment (exit code 1). The handshake rule "on a failure the daemon ends the launcher
  through that process handle" needs the handle, and only `assign` holds it. Rejected: returning the
  error only — the caller would have to end the process by pid, which D5 forbids.
- **`ReadyEvent::create` refuses a name that already exists** (`AlreadyExists`), so no other
  process can hold the event and set it before the assignment.
- **The `JOB_OBJECT_MSG_*` values (4, 6, 7, 8) are local constants**: windows-sys has them only
  behind `Win32_System_SystemServices`, a feature the plan does not list.
- **`ProcessFacts::parent` is `None` from `process_facts`**: one Toolhelp snapshot per process is
  costly at a 2-second sampling; `parents(pids)` fills it for many in one snapshot.
- **`Job::totals` memory and commit**: summed over the members alive now; a member that ended (or
  could not be opened) between the list and the read is left out; a live member with an unknown
  fact makes the sum unknown. CPU and I/O come from the job's accounting.

## Deviations from plan

None in files or checks. One extra unit test (`parents_names_the_parent_of_this_process`) in
`facts.rs`.

## Surprises / notes

- nextest runs each test in its own process inside a job; nested jobs and
  `CREATE_BREAKAWAY_FROM_JOB` from the inner job both worked under it.
- Stage 4: the launcher must call `ignore_ctrl_c()` then `wait_ready(name, 10 s)` and exit 125 on
  its error; the daemon makes `ReadyEvent` before the spawn, `Job::assign(launcher_pid)`, and
  `set()` only on `Ok`.

## Noticed, not touched

- `crates/ralphy-proc-util/src/lib.rs` `kill_tree_windows` is at complexity 10 (the limit).
