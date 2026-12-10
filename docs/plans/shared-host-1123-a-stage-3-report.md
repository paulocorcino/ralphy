# Stage 3 — install chooses and keeps the port — Post-stage report

**Backlog items:** #1124
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-a.md

## Files changed

- `crates/ralphy-cli/src/daemon/first_start/install_port.rs` (new): `choose_port` (pure: stored
  port, else running port, else first port of `PORT_RANGE` where nothing answers, else an error that
  names both ends of the range), `settle_port` (reads `daemon.toml`, chooses, stores) and
  `port_answers` (TCP connect to `127.0.0.1:<port>`, 300 ms). Tests for C3.1 to C3.5.
- `crates/ralphy-cli/src/daemon/first_start.rs`: `mod install_port;`; `install()` calls
  `settle_port` before the registration, uses that port to start and wait, prints `port: <N>`.
- `crates/ralphy-cli/tests/verbs/daemon_cli.rs`: `describe_reports_the_stored_port` (C3.6).
- `changelog.d/1124.md` (new): `kind: feature`.

## Gate results

See the verify stamp.

## Acceptance criteria audit

C3.1 to C3.7 are covered by the named tests and the changelog check.

## Deviations from plan

- `settle_port` takes a third argument, `running: impl Fn(&Path, u16) -> bool`; `install()` passes
  `describe::answers`. On Windows `describe::answers` probes TCP 7257, so a test of `settle_port`
  would see the person's daemon. The test passes `|_, _| false`.

## Surprises / notes

- Red: reversing the free-port predicate fails C3.3, C3.4 and C3.5; dropping the running port
  from the first branch fails C3.2. C3.1 and C3.6 hold on code that Stage 2 wrote.
