# Stage 5 — The daemon's process registry and its summary in /api/sessions — Post-stage report

**Backlog items:** ADR-0088 D1, D4, D6, D8, D12
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-a.md

## Files changed

- `crates/ralphy-daemon/src/lib.rs` — `mod process_registry;` and `pub use process_registry::ProcessSummary;`
  (the type is in the `pub` field `SessionInfo.processes`, so it must be nameable).
- `crates/ralphy-daemon/src/process_registry.rs` (new) — `Registry` with `register(id, mode, Arc<dyn Members>)`,
  `remove`, `summary`, `resync`, `resync_all`, `on_event`; the `Members` trait (`members()` and a default
  `facts()` that reads `process_facts` and `parents`). A resync that enters or leaves a row logs at `info`.
  Rows of processes that left are capped at 256 per console.
- `crates/ralphy-daemon/src/process_registry/rows.rs` (new) — `ProcessRow` keyed by (pid, created);
  `ProcessSummary` in the One-way door shape; `mode` (de)serialized through `ContainerMode::as_wire`.
- `crates/ralphy-daemon/src/process_registry/events.rs` (new) — `start_resync` (tokio task, 60 s, `spawn_blocking`)
  and, on Windows, `start_job_reader` (one thread on the `JobPort`, 1 s wait); both hold a `Weak<Registry>`.
- `crates/ralphy-daemon/src/process_registry/tests.rs` (new) — the seven proofs, over a fake `Members`.
- `crates/ralphy-daemon/src/session/manager.rs` — `SessionManager.registry: Arc<Registry>`; `with_launcher` starts
  the resync task and the job reader; `spawn_attached_as` registers through `register()` when there are containers;
  `ManagedSession.registry` and `info_at` fill `processes`; `ConsoleMembers` reads members through the session.
- `crates/ralphy-daemon/src/session/manager/pump.rs` — `retire` removes the console from the registry.
- `crates/ralphy-daemon/src/session.rs` — `SessionInfo.processes`; `Session::members()`.
- `crates/ralphy-daemon/src/routes/api_sessions.rs` — `HostedSessionInfo.processes` (`serde(default)`, and a block
  this build cannot parse reads as `None`); test C5.6.
- `crates/ralphy-daemon/assets/ui/globals-sessions.d.ts` — `ProcessSummary` on `HostedSession`.

Outside the declared list (see Deviations):

- `crates/ralphy-daemon/src/session/containers.rs` — `Kind::Job` holds `Arc<JobPort>`; new `job_port()`.
- `crates/ralphy-daemon/src/session/tests.rs`, `crates/ralphy-daemon/src/attention/tests.rs` — `processes: None`
  in two `SessionInfo` literals.

## Gate results

- `cargo fmt --all --check`: pass.
- `cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings`: pass.
- `oversized --check`: pass. `complexity --check --base main`: pass (`start_resync` 9, `start_job_reader` 9).
- `node --test crates/ralphy-daemon/ui-tests`: 2130 pass. `tsc`, `oxlint`, `oxfmt --check`: pass.
- nextest, filtered to the seven proofs plus `attention::`, `session_info_serialises…`, `a_silent_agent_block…`:
  48 run, 48 pass. A wider run (`session::`, `api_sessions`, `process_registry`, and the CLI's
  `console_container` binary, which starts real consoles in jobs): 166 run, 166 pass.

## Acceptance criteria audit

- C5.1 `a_resync_enters_and_leaves_rows` — pass; red: no `left_at` in `match_members`.
- C5.2 `a_resync_twice_changes_nothing` — pass; red: no duplicate check in `match_members` and `enter`.
- C5.3 `a_member_the_events_missed_appears_at_the_resync` — pass; red: same mutation as C5.2.
- C5.4 `a_fact_not_read_is_null_in_the_summary` — pass; red: `memory: Some(0)` in `unsampled`.
- C5.5 `a_retired_console_leaves_the_registry` — pass; red: `remove` does nothing.
- C5.6 `the_session_row_carries_the_processes_block` — pass; red: `processes_or_unknown` returns `None`.
- C5.7 `a_reused_pid_is_a_new_row` — pass; red: `ProcessRow::is` compares the pid only.

## Deviations from plan

- **Three files outside the declared list** (a STOP by the hand-off rules; the work is left uncommitted for the
  parent). `containers.rs`: the `JobPort` is a private field of `Containers`, and the job reader thread of
  `events.rs` cannot reach it otherwise; it is now an `Arc` shared with the thread. `session/tests.rs` and
  `attention/tests.rs`: adding `SessionInfo.processes` breaks their struct literals. The verify script's
  `assert_only_files_touched` fails until the plan lists these three.
- `register` takes `Arc<dyn Members>` and not `&Container`: the container is owned by the `Session` behind its
  mutex, so the registry reads it through a `Weak<ManagedSession>` (`ConsoleMembers`), as the order of operations
  allows ("a small trait or a closure").
- C5.5 is proved on the registry (`remove`), not through a live `retire`; `retire` calls `remove` in one line.

## Decisions

- A peer's `processes` block that does not parse (for example a container mode a later build adds) reads as
  `None`, not as an error of the whole peer list. Rejected: strict parsing — one new word in a newer peer would
  name the whole peer as unanswered.

## Surprises / notes

- `complete` is `true` for `job` and `cgroup`, `false` for `process-group`; `per_process` is `true` for `job` only
  (ADR-0088 D6 table). `read_at` is the time of the last event or resync.
- Linux and macOS: only the resync keeps the rows (no `cgroup.events` reader in this stage).

## Noticed, not touched

- In cgroup mode `Leaf::remove` is never called, so a closed console leaves an empty leaf directory. `retire` now
  removes the registry entry, but the leaf belongs to `Contained` in `session/containers.rs`, outside this stage.
