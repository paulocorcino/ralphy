# Stage 2 — The crate: one client, two transports, the field list and the fake engine — Post-stage report

**Backlog items:** #1427
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-a.md

## Files changed

- `Cargo.toml`, `Cargo.lock`: the member, its workspace entry, `bollard = "=0.22.0"`. The lock file only gains crates: `bollard`,
  `bollard-stubs`, `hyper-named-pipe`, `hyperlocal`, `tokio-util`.
- `deny.toml`: `bollard` is banned outside `ralphy-containers` (`wrappers`). `cargo deny check` asked for nothing else.
- `crates/ralphy-containers/src/`: `client.rs` (`Engine::connect`, `facts`), `list.rs` (`Engine::containers`), `shown.rs` (every
  answer type, and `Masked`), `transport.rs`, `tunnel.rs`, `endpoint.rs` (D6), `error.rs` (D7), `kind.rs`, `limits.rs`.
- `crates/ralphy-containers/src/bin/engine_test_child.rs`: the fake, with the standard library only.
- `crates/ralphy-containers/tests/engine/` and `tests/fixtures/{docker,podman}/`: the tests and their invented answers.
- `crates/xtask/tests/crate_dependencies.rs`: the leaf rule, and the test over the full graph.
- `crates/xtask/tests/ratchets/engine_programs.rs`, `main.rs`: the program names, with the three exceptions.
- `docs/ARCHITECTURE.md` (§4, §5, §6, §8), `docs/TESTING.md`: the crate and the fake are no longer planned.

## Gate results

The verify script runs once, after this commit; its stamp holds the result.

## Acceptance criteria audit

Each test was seen red alone, under the mutation that the commit body names.

- C2.1: met, against API 1.40, 1.44 and 1.49. The fake refuses a newer version, `ping` included.
- C2.2: met. The test compares the whole answer, and every hidden value of the fixture has the word `forbidden`.
- C2.3: met, with the boundary: 2,000 give `more: 0` and 2,001 give `more: 1`.
- C2.4: met. The fake sends the headers and never the body, which the limit of `bollard` does not see.
- C2.5 and C2.6: met.
- C2.7 and C2.8: met, each with a planted violation.

## Decisions

- **`Masked` is written as `{"masked": true}`.** Rejected: a text such as `"***"`; a real value can be equal to it.
- **`log` with the feature `max_level_info`.** `bollard` 0.22 writes each whole answer to the `log` crate at debug level
  (`docker.rs`, "Decoded into string"), so a daemon with `RUST_LOG=debug`, which docs/daemon.md describes, would write secrets to
  its log. The feature removes the debug and trace calls of the `log` crate from every binary that links the crate; the `tracing`
  lines of Ralphy stay. Rejected: a filter in the log setup of the CLI; a second subscriber would not have it. A test holds this.
- **`EngineError` holds no text** of the engine or of `bollard`, because a parse error can quote a value.
- **An engine on a tunnel is `WslContainers`** unless it reports Podman or Windows. The engine in a `wslc` session reports itself
  as a plain Docker Engine. So the fake with the `docker` fixtures shows as WSL containers, in the daemon tests too.

## Deviations from plan

- None in the file list. Tests beyond the checks: the kind and size, the health limit, the refusals, a missing socket, the
  endpoint filter, and the log lines.

## Surprises / notes

- A manual read of the real engines, read only, with a temporary program that is removed: Docker Desktop answered in 35 ms, its
  Windows pipe gave `Stopped`, a missing pipe `NotInstalled`, and `wslc` answered. **The first `wslc` call took 3.9 s** for the
  connection, the facts and the list. The health limit is 5 s and the search of D5 ends at 3 s, so a cold session can miss the search.
- Not done here: the exit code and the error code of a tunnel that fails to start (D4), the "limited" state of Podman (D7), the
  sweep of D4, and the 1 MiB cut. The issue asks for the cut of every answer; ADR-0105 D21 asks for it on a history or a detail
  answer only. A list has the cap of 2,000 containers and no cap in bytes.
- Until the daemon uses the crate, cargo prints the warning "unused workspace dependency `ralphy-containers`". It fails no gate.
- `EngineFacts::id` can be absent. Whether Podman gives the same ID on each call was not measured; D5 depends on it.
