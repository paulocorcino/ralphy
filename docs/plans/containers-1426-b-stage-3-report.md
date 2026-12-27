# Stage 3 — WSL containers through the engine tunnel — Post-stage report

**Backlog items:** #1432
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-b.md

## Files changed

- `crates/ralphy-containers/src/wsl.rs`: new. `WslContainers` and `TunnelMarker`: the fixed argv of the tunnel, and the sweep.
- `crates/ralphy-containers/src/tunnel.rs`, `tunnel/end.rs`: the standard error of a tunnel is read for its code, and a pipe
  that ends gives the `TunnelEnd` of its program (`WSLC_E_*`, `ERROR_*`, `E_*`, or the exit code).
- `crates/ralphy-containers/src/search.rs`, `search/late.rs`: the tunnel is asked beside the search and goes on to its own 5 s.
  `Found::late` is the engine that is still asked.
- `crates/ralphy-containers/src/{answer,error,state,settings,lib}.rs`: `EngineError::TunnelFailed`, the field `code` of an
  answer, `wslc` on the `PATH` (Windows only), the exports.
- `crates/ralphy-containers/src/bin/engine_test_child.rs`: `--ends-with`, `--session`, and the event line `fail <text>`.
- `crates/ralphy-containers/tests/engine/wsl.rs`: C3.2 to C3.5. `tests/probe.rs`: the real-engine check, ignored.
- `crates/ralphy-daemon/src/containers.rs`, `containers/engines.rs` (new), `feed.rs`, `reader.rs`: a new marker at each start,
  one sweep at the first view, and a late engine that is told to the pages.
- `crates/xtask/tests/ratchets/skipped_tests.rs`: 16 to 17.
- `docs/research/containers-spike-0105.md`, `B2-1426-busy.log`, ADR-0105: the budget is measured. The Status stays.
- `tests/browser/containers/`: the load columns, the events and the WSL engine.

## Gate results

The verify script runs once, after this commit; its stamp holds the result. Before the commit: clippy (Windows, and Linux
through zigbuild), `lint-added`, `typos`, `jscpd`, `oversized`, `complexity`, and the suites of `ralphy-containers` and `xtask`
passed. The browser check passed, 24 of 24.

## Acceptance criteria audit

Each new test was seen red alone, under the mutation that the commit body names.

- C3.1 to C3.5: met by the tests the plan names.
- C3.6, C3.7: Docker 0.10 % and WSL containers 0.08 % of one core, with 30 busy containers, 60 s each, alone on the machine.
- Two more tests, in the daemon: a slow tunnel reaches the page with no second open and with no false state before it; the first
  view ends the old tunnels once.
- Step 4: `a_dead_stream_ends_with_an_error` holds two event streams and one call open, and the call log has three tunnels.

## Browser check

`containers-live.png` beside mockup 01, and `containers-wslc.png`. Kept from Stage 2: the CPU with a space, no amber bar, the
host load as plain text, the Live mark with 1 host. Kept from phase A: the engine row gives the version, the CPUs and the
memory. A Docker Desktop with no Windows engine has its row "The engine is stopped". The detail pane and the tabs for images,
volumes and networks come later.

## Decisions

- **The sweep has two steps.** Phase A measured one script that reads and kills. Here a fixed script lists `<pid> <marker>`, Rust
  picks the ones with another marker, and a second call ends them, only when there is one. Rejected: the one script; no test on
  Windows can check which tunnels it ends, only its text. Checked once with a real orphan in the session: listed and ended.
- **A slow tunnel is left out of the reply** until it answers or fails. Rejected: a new state "connecting", a new wire word.
- **The code is the wire field `code`,** absent when there is none, and is in the daemon log.
- **`E_*` is read too:** `wslc` 3.0.5 gives `E_FAIL` for a command that does not start (measured).

## Deviations from plan

- `crates/ralphy-daemon/src/serve.rs`: consequence. The search of this machine takes the marker.
- `crates/ralphy-daemon/tests/containers/main.rs`: consequence. A test daemon takes a search.
- `crates/ralphy-daemon/tests/containers/live.rs`: consequence. Its helpers are shared.
- `crates/ralphy-daemon/tests/containers/wsl.rs`: consequence. The test module of the daemon part.
- `tests/engine/live.rs`: `only_an_event_that_changes_a_list_is_a_change` no longer checks the error at the end of a stream.
  That check moved to `a_dead_stream_ends_with_an_error`, so one mutation fails one test.
- `EngineError` is no longer `Copy`: it can hold a code.

## Surprises / notes

- **The page does not show the code yet.** It says "Could not connect to the engine." The text is in `wb-containers-view.ts`,
  which is not a file of this stage.
- A stream that dies gives "not reachable" with no code: `bollard` keeps only the text of an error in a stream. The next call has
  the code.
- The CPU totals of the budget are 3 and 4 steps of the Windows clock (15.6 ms), so they do not say which engine costs less.
- After the measurement, only the printing and the job handle of `tests/probe.rs` changed, for the lint. It was not run again.
- The browser check and the probe need `alpine:latest` in WSL containers. It was pulled for them and removed.
- Noticed, not touched: the plan says that the reader logs its start, its end and each reconnect at debug level.
  `containers/reader.rs` has no log line.
