# Stage 2 — The daemon machine module and the 24-hour history — Post-stage report

**Backlog items:** #1452 (history)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-c.md

## Files changed
- `crates/ralphy-daemon/src/machine.rs` - `Machine::start(read: ReadFn)`, the permanent 5 s hold
  (`hold_forever`), the latest `Reading`, `subscribe()` of the latest meter entry (`watch`), `with_history`.
- `crates/ralphy-daemon/src/machine/history.rs` - the hour ring (720 points) and the day ring (1,440 closed
  minutes with mean and peak), keyed by the reading's own `at_ms`.
- `crates/ralphy-daemon/src/machine/wire.rs` - the serde `Entry`; reason words `not_allowed`, `timed_out`,
  `not_supported`, `failed`, and `first_reading` for a CPU share that is not yet known.
- `crates/ralphy-daemon/src/machine/tests.rs` - proofs C2.1 to C2.4.
- `crates/ralphy-daemon/src/lib.rs` - `mod machine;`
- `crates/ralphy-daemon/Cargo.toml`, `Cargo.lock` - the `ralphy-machine` edge.

## Gate results
- Whole `ralphy-daemon` suite: 2150 passed (5 leaky), 2 skipped, exit 0.
- Proofs C2.1 to C2.4 pass. Each was seen red alone by one production mutation (see the commit body).
- `gate --fast` runs in the verify script, after the commit.

## Acceptance criteria audit
- C2.1 720 points in the hour ring: pass.
- C2.2 1,440 minute points; readings 10, 90, 20 give mean 40, peak 90: pass.
- C2.3 12 reads in 60 s of paused time with no subscriber: pass.
- C2.4 `Unknown` memory gives `memory: null` and `unknown.memory = "not_allowed"`: pass.

## Deviations from plan
None. `Cargo.lock` was written with `cargo metadata --offline` (the `--locked` run refused the new edge).

## Surprises / notes
- The module carries a module-level `#![cfg_attr(not(test), expect(dead_code, ...))]`: nothing outside tests calls
  it until the `machine` channel (Stage 3). Stage 3 must remove that line when it wires `Machine::start`.
- The day ring holds only closed minutes; the open minute joins it when a reading from a later minute arrives.
- `commit` and `swap` are `null` without a reason when this system does not have them.
