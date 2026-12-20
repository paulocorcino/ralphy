# Stage 4 — The custody record, and orphans ended at daemon start — Post-stage report

**Backlog items:** #755, ADR-0083 D6 (and its amendment of 2026-12-17)
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-b.md

## Files changed
- `crates/ralphy-daemon/src/session/manager/custody.rs` (new) — `Custody` (`load`, `record_spawn`,
  `record_end`, `forget`, `write`, `end_orphans_at_start`), the free `end_orphans(entries, live)` with the
  matcher injected, `live_root(pid)`, `Session::root()`, and the five tests.
- `crates/ralphy-daemon/src/session/manager.rs` — field `custody`; `continuing` loads
  `<store>/consoles/custody.json` and runs the start-up pass; `spawn_attached_as` records the spawn;
  `close` forgets the entry.
- `crates/ralphy-daemon/src/session/manager/pump.rs` — `retire` calls `record_end`.
- `crates/ralphy-proc-util/src/pid.rs` — `process_created` is `pub` (Windows).

## Gate results
- `cargo fmt --all --check`: pass. `cargo clippy --locked -p ralphy-daemon -p ralphy-proc-util --all-targets
  --all-features -- -D warnings`: pass. `oversized --check`: pass. `complexity --check --base main`: pass.
  jscpd (`--fail-on-new-clones 0`): pass.

## Acceptance criteria audit
- C4.1 `the_custody_record_follows_spawn_and_end`: pass.
- C4.2 `a_matching_orphan_is_ended_at_start`: pass.
- C4.3 `a_reused_pid_is_not_touched`: pass.
- C4.4 `closing_a_console_forgets_its_custody_entry`: pass.
- C4.5 `a_bad_custody_file_is_set_aside`: pass.
- Red seen for each: see the commit body.

## Decisions
- An entry has an extra field `ended: bool` (`#[serde(default)]`). Shape: `"ended": true`. The entry stays
  until the operator closes the console (ADR-0083 amendment 2026-11-16), so the end is a mark, not a removal.
  Rejected: removing the entry at the end — a later stage could not bring the console back.
- `root` is `Option`, and `created` and `exe` inside it are `Option` (JSON `null` when not read). On Unix
  `created` is not read, so no root matches, and the start-up pass ends nothing. Rejected: required
  numbers — Unix has no cheap creation time, and a made-up value could match.
- The start-up pass does not drop entries: it marks every entry ended (gone or ended by the pass).
- `forget` and `record_end` take the session id, not the record id: a console without a window record has
  no record id.

## Deviations from plan
- The helper child of C4.2 and C4.3 is the test binary itself running an `#[ignore]` test that sleeps
  (the pattern of `ralphy-proc-util/src/pid.rs`), not `session_test_child`: `CARGO_BIN_EXE_*` is not
  visible to unit tests. It is started with `own_process_group`, so the Unix group kill reaches it.
- `Session::root()` is an inherent `impl Session` in `custody.rs` (a child module may read the private
  `pty` field), so `session.rs` is not changed.

## Surprises / notes
- The orphan pass runs synchronously in `SessionManager::continuing` (in `routes.rs` at router build).
- The tests are in `custody.rs` itself (410 lines); a later stage that grows it should move them to
  `custody/tests.rs`.
