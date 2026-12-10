# Stage 1 — host add writes the port describe reports — Post-stage report

**Backlog items:** #1129
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-g.md

## Files changed
- `crates/ralphy-cli/src/host/pair/tests/add_windows.rs` - new: a fake Windows host whose `describe`
  reports port 7259 and no socket; `host add` writes `peer_port = 7259` and no `peer_socket`.
- `crates/ralphy-cli/src/host/pair/tests.rs` - `mod add_windows;`.
- `changelog.d/1129.md` - new, `kind: feature`.

## Gate results
- `gate --fast`: every row ok except `fmt` on the first run (line wrap in the new test); fixed with
  rustfmt, then `cargo fmt --all --check` passes. No other row failed.
- `cargo nextest run -p ralphy-cli -p ralphy-daemon --locked`: 2366 passed, 0 failed.
- `xtask changelog --check`: passes.

## Acceptance criteria audit
- C1.1 add_to_a_windows_host_writes_the_port_describe_reports: pass.
- C1.2 add_to_a_host_that_reports_a_socket_writes_peer_socket: pass.
- C1.3 a_hello_from_another_daemon_is_refused_and_names_both_ids: pass.
- C1.4 changelog fragment with `kind:` and the check: pass.
- Red: mutation `peer.rs` line 169 (`d.port` -> `7257`) fails only the new test (C1.2 and the
  fallback test stay green). Reverted.

## Deviations from plan
- `crates/ralphy-daemon/src/peer/client.rs` is not changed. The only text there that says to give a
  daemon a different `--port` is a string in the user-facing refusal message of `classify_self_dial`
  (line ~104), not a comment. The brief says "comment only"; changing a message needs a wording
  decision, so it is left for the parent.
- Production code is unchanged: the behavior already holds after phase A.

## Surprises / notes
- A cold worktree build takes about 15 minutes for `ralphy-daemon`.
- The refusal message in `client.rs` still tells the user to pass `--port`; the port is now stored by
  `daemon install`. Decision for the parent: reword that message.
