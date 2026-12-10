# Stage 1 - The neighbor flag and the one log warning - Post-stage report

**Backlog items:** #1130
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-f.md

## Files changed
- `crates/ralphy-daemon/src/neighbors.rs`: `NeighborWatch` (an `AtomicBool`); `noticed` is true only on the first non-empty read.
- `crates/ralphy-daemon/src/routes/api_security/store.rs`: `SecurityState` gains `neighbor_warning`.
- `crates/ralphy-daemon/src/routes/api_security.rs`: `security_state_route` takes the search, the watch and the auth state; on the `Localhost` policy it sets the flag from the neighbor list and logs one warning. The route wiring is in `security_state_get`, so `security_routes` stays under the 100-line limit.
- `crates/ralphy-daemon/tests/neighbor_warning.rs`: new; C1.1 to C1.4.

## Gate results
- `gate --fast`: every row ok.
- `cargo nextest run -p ralphy-daemon --locked`: 1493 passed, 2 skipped.
- Red, each alone: `noticed` always true fails `the_neighbor_warning_is_logged_once`; flag always false fails `an_open_daemon_with_a_neighbor_reports_the_warning`; flag always true fails `an_open_daemon_alone_reports_no_neighbor_warning`; no Localhost guard fails `a_daemon_with_a_login_reports_no_neighbor_warning`.

## Acceptance criteria audit
- C1.1 to C1.4: pass. C1.5: `routes/api_security.rs` has no `hyper` or `/api/neighbor`.

## Deviations from plan
- `security_state_get` helper added in `api_security.rs` (complexity of line count only, same file).

## Surprises / notes
- The search runs only on the `Localhost` policy, so a daemon with a login never asks the ports.
- The warning is logged when the state route is read, not on a timer.
