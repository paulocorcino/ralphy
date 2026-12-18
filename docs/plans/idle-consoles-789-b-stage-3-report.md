# Stage 3 — One start queue in the daemon for every console start — Post-stage report

**Backlog items:** #755, ADR-0083 D12
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-b.md

## Files changed
- `crates/ralphy-daemon/src/session/manager/start_queue.rs` (new) — `StartQueue` (`MAX_STARTS = 2`),
  `StartPriority { Clicked, Background }`, `StartPermit` (its `Drop` hands the slot to the next waiter, clicks
  first, FIFO within a priority; a permit sent to a cancelled waiter drops and passes on), `START_LIMIT = 15 s`,
  `hold_until_started(permit, watch::Receiver<bool>)`, and the three tests.
- `crates/ralphy-daemon/src/session/manager.rs` — the manager owns `starts: StartQueue`; new
  `pub async fn admit(priority) -> StartPermit` and `pub fn hand_start_permit(id, permit)`; each
  `ManagedSession` has `started: watch::Sender<bool>`. Existing `pub` signatures unchanged.
- `crates/ralphy-daemon/src/session/manager/pump.rs` — `on_chunk` marks `started` at the first chunk.
  The permit task ends at that mark, at the session's end (the sender drops), or after 15 s.
- `routes/ws_session/agent_launch.rs`, `console_launch.rs`, `peer_console.rs` — after the record join check,
  `sessions.admit(StartPriority::Clicked).await`; on a successful spawn, `hand_start_permit(id, permit)`; a failed
  spawn drops the permit at once.

## Gate results
- `cargo fmt --all --check`: pass
- `cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings`: pass
- `xtask complexity --check --base main`: pass (no function over 10)
- `xtask oversized --check`: pass
- nextest, the three proofs: 3 passed

## Acceptance criteria audit
- C3.1 `the_start_queue_runs_two_at_most` — pass (red with `MAX_STARTS = 3`)
- C3.2 `a_click_goes_before_a_waiting_background_start` — pass (red with background popped first)
- C3.3 `a_start_ends_at_the_first_output_or_after_15_seconds` — pass (red with `START_LIMIT = 16 s`)
- C3.4 `.admit(` in all three launch files — pass

## Deviations from plan
- `crates/ralphy-daemon/src/session.rs` (not in the file list) re-exports `StartPermit` and `StartPriority`.
  This is a mechanical change: `manager` is a private module, so the launch sites could not name the
  priority without it, and `unreachable_pub` denies a `pub` item that cannot be reached. The verify
  script's `assert_only_files_touched` will report this file.
- The 15 s wait lives in `start_queue::hold_until_started`, spawned by `hand_start_permit`. The pump only marks
  the first output, through a `watch` channel. With this, C3.3 tests the rule without a PTY child.

## Surprises / notes
- A permit is handed to the session only after `spawn_attached*` returns. When the first output arrives
  before that, `wait_for` sees `true` at once.
- Stage 6 (Always on start) should call `admit(StartPriority::Background)`.
