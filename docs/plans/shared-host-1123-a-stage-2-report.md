# Stage 2 — daemon.toml stores the port and the daemon listens on it — Post-stage report

**Backlog items:** #1124
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-a.md

## Files changed

- `crates/ralphy-daemon/src/listen.rs` (new): `stored_port` and `store_port` edit the `port` key
  of `daemon.toml` through a `toml::Table` and keep every other key; owner-only write. Tests for
  C2.1, C2.8 and a missing file or key.
- `crates/ralphy-daemon/src/lib.rs`: `pub mod listen;`, `LAST_PORT = 7266`, `PORT_RANGE`.
- `crates/ralphy-daemon/src/identity.rs`: `load_table` (crate-private); `load_from` returns
  `Ok(None)` for a file with no `id`; `save_to` writes the identity keys first, then appends the
  keys it does not own. Tests for C2.2 and C2.3.
- `crates/ralphy-cli/src/daemon.rs`: `--port` is `Option<u16>`; `run()` resolves it through
  `locate::listen_port`; `setup` and `status` get `configured_port` (flag, else `daemon_port`).
- `crates/ralphy-cli/src/daemon/locate.rs`: `daemon_port` reads the recorded `--port`, else the
  stored port, else 7257; `listen_port` probes a stored port with `TcpListener::bind`;
  `taken_port_error` and `holder_of` (reads `name` from `/api/peer/hello`). Test for C2.4 and
  the message.
- `crates/ralphy-cli/src/cli/tests/daemon_cmd.rs`: the parse test expects `None` / `Some(9000)`.
- `crates/ralphy-cli/tests/verbs/daemon_port.rs` (new) and `main.rs`: C2.5, C2.6, C2.7, C2.9.

## Gate results

- `gate --fast`: fmt, clippy and lint-added failed on the first run (format, two `eprintln!`
  in the test guard); fixed, and each failed step rerun green. Full results: the verify stamp.
- The first verify run failed the `ratchets` step: the guard's `#[expect(clippy::print_stderr)]`
  grew `lint_expects_do_not_grow`. The guard now calls `support::release`, which already holds
  that exception; no ratchet count changed.
- Crate suites: run by the verify script.

## Acceptance criteria audit

- C2.1–C2.9: each named test passes; see the verify stamp.

## Deviations from plan

- The `PORT_RANGE` test lives in `listen.rs`'s test module, not in `lib.rs`'s test tree, to
  stay inside the file list.

## Surprises / notes

- `save_to` keeps the identity key order (`id`, `name`, `avatar`) and appends other keys, so
  a file with no other key is written byte for byte as before
  (`a_daemon_toml_written_by_an_earlier_build_still_loads`).
- `store_port` rewrites the whole table, so its keys come out in sorted order.
- A stored port whose bind fails for a reason other than "in use" is not stopped at the probe:
  the daemon's own bind reports that error.
- `status` now prints the running daemon's recorded port when there is one.
