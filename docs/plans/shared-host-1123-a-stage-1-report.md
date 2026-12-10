# Stage 1 - One function finds the daemon of this account - Post-stage report

**Backlog items:** #1124 (prefactor)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-a.md

## Files changed
- `crates/ralphy-cli/src/daemon/locate.rs`: new. `daemon_port(store)` and the private `port_from_args`
  (moved from `describe.rs`), with the two tests.
- `crates/ralphy-cli/src/daemon.rs`: `mod locate;`, re-export `daemon_port`.
- `crates/ralphy-cli/src/daemon/describe.rs`: `describe()` asks `locate::daemon_port`; `port_from_args`,
  its tests and the unused `args` test helper leave.
- `crates/ralphy-cli/src/daemon/restart.rs`, `confirm.rs`, `doctor/probe.rs`, `host.rs`: ask `daemon_port`.
- `crates/ralphy-cli/src/daemon/first_start.rs`: `install()` asks `daemon_port(&store)`; the default-port
  comment is gone.

## Gate results
- `cargo nextest run -p ralphy-cli --locked`: pass (875 passed).
- `gate --fast`: see the return message.

## Acceptance criteria audit
- C1.1, C1.2: both named tests run and pass.
- C1.3, C1.4: no match in the listed files.

## Deviations from plan
- `host.rs`: the `pidfile` import became unused and was removed (consequence of the edit).
- `port_from_args` stays private in `locate.rs`; the checks only need `daemon_port`.

## Surprises / notes
- `restart.rs` read the args through `effective()`; an empty list becomes a bare `daemon`, which has no
  `--port`, so `daemon_port` gives the same port.
