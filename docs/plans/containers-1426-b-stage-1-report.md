# Stage 1 — Events and load samples on a containers socket channel — Post-stage report

**Backlog items:** #1429, #1430
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-b.md

## Files changed

- `crates/ralphy-containers/src/live.rs`: new. `Engine::changes` (the event stream) and `Engine::load` (one load sample).
- `crates/ralphy-containers/src/shown/load.rs`: new. `ContainerLoad`, `LoadSample`, and the CPU percent from two samples.
- `crates/ralphy-containers/src/limits.rs`: `Limits::sampled` (50) and `Limits::watch`, a `WatchTimes` with every time of the watch.
- `crates/ralphy-containers/src/{client,answer,search,shown,lib}.rs`: `Engine::ping`, `FoundEngine::answered`,
  `EngineSearch::limits`, and the exports.
- `crates/ralphy-containers/src/bin/engine_test_child.rs`: `--events`, `--silent-at`, and an answer for the call number `n`.
- `crates/ralphy-containers/tests/`: `engine/live.rs`, the stats fixtures, and the fixture folder `podman-limited`, which
  `search.rs` now reads too.
- `crates/ralphy-daemon/src/containers.rs`, `containers/feed.rs`, `containers/reader.rs`: the subscription, the one task that
  reads for all pages, and the reader of one engine.
- `crates/ralphy-daemon/src/mux/kinds.rs`, `mux/kinds/containers.rs`: the kind `containers`, level `list`.
- `crates/ralphy-daemon/src/routes/presence.rs` and the two `mux/socket` test files: the new field of the context.
- `crates/ralphy-daemon/tests/containers/`: `live.rs`, the channel through a real socket.
- `crates/ralphy-daemon/ui-tests/fixtures/containers-{dirty,load}.json`: the goldens.
- `docs/ARCHITECTURE.md`: §4, §7 and the trust table say that the channel is built.

## Gate results

The verify script runs once, after this commit; its stamp holds the result.

## Acceptance criteria audit

Each new test was seen red alone, under the mutation that the commit body names.

- C1.1 to C1.8: met by the tests the plan names.
- Two more tests: a view that is turned off ends the watch of an open page, and an unknown level is refused.

## Decisions

- **The opening of a stream is one `containers.dirty`, the first one too.** A change made between the page's read and the
  opening of the stream sends no event to it. Rejected: a frame after a reconnection only; the page could keep an old list
  until the next event. The cost is one more read of the list each time the first page opens the view.
- **An engine that is lost is one `containers.dirty`, and its return is another.** They are one frame when both come within
  250 ms. While the engine is away the daemon tries again every 5 s and sends nothing.
- **A second page gets the last load sample at once.** The first page gets its first sample when the search ends, without the
  CPU percent, which comes 5 s later.
- **An engine that gave no load within 5 s is left out of the frame.** It does not hold back the others.
- **`memory` is without the file cache**, as `docker stats` prints it.
- **The times are in `Limits::watch`**, so a test gives short ones through `EngineSearch::of` and the public router keeps its
  signature.

## Deviations from plan

- `Cargo.lock`: consequence. `ralphy-containers` uses `jiff`, already in the workspace, to read the time of a stats answer.
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs`: consequence. A golden that no UI test reads fails the xtask test
  `message_types_without_a_shared_reply_match_the_baseline`.

## Surprises / notes

- `exec` events do not count as changes: a health check makes three of them every few seconds.
- After the first search the watch makes none. An engine that starts later is watched once a read of the page finds it, within
  5 s.
- The switch of the view is read with each load sample, so an open page stops the reads within 5 s of the switch.
- An engine that answers its `ping` and refuses `/events` gives a dirty frame every 5 s: the list is then polled.
- For Stage 2: a load number is `null` when the engine did not report it. Docker with cgroup v2 reports no disk bytes for a
  container that did no disk work, so `disk_read` is `null` there, not 0.
