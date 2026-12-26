# Stage 1 — One askpass module and one ssh-keygen owner — Post-stage report

**Backlog items:** #1520
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-a.md

## Files changed
- `crates/ralphy-daemon/src/peer/askpass.rs` - new: `ASKPASS_ENV`, `Listener` (long-lived, one thread per
  connection, 2 s to send the request), `serve` (flow scope), `run_child`, `request`.
- `crates/ralphy-daemon/src/peer/askpass/registry.rs` - new: `Registry` (nonce, secret, `Rule`, deadline), `Rule`
  (`Password`, `Listed`).
- `crates/ralphy-daemon/src/peer/askpass/tests.rs` - new: C1.2 to C1.5 and the moved password tests.
- `crates/ralphy-daemon/src/peer/key.rs` - `ssh_keygen`, `generate_peer_key`, `peer_keygen`, argv and search tests.
- `crates/ralphy-daemon/src/peer.rs` - `pub mod askpass`.
- `crates/ralphy-cli/src/host/password.rs` - only `Password` and `add_peer_key`.
- `crates/ralphy-cli/src/host/password/tests.rs` - C1.1 test; protocol tests moved to the daemon.
- `crates/ralphy-cli/src/host.rs` - loses keygen code and the askpass wrapper (455 to 409 lines, no split needed).
- `crates/ralphy-cli/src/main.rs` - `askpass_exit_code` calls `run_child`.
- `changelog.d/1520.md` - `kind: internal`.

## Gate results
Narrow proofs only (the verify script runs the gates): daemon askpass and key tests pass; ralphy-cli test run
(166 tests) passes; `RALPHY_ASKPASS` appears in no file of `crates/ralphy-cli/src`.

## Acceptance criteria audit
C1.1 to C1.6 met, see the verify stamp.

## Deviations from plan
- `crates/ralphy-cli/src/host/ssh.rs` - consequence: its call to `password::serve` now calls
  `ralphy_daemon::peer::askpass::serve(pw.expose(), ..)`.
- No `host.rs` split: it fell below 500 lines by this change.
- `Rule::Listed` has no production caller yet; phase G uses it (public, tested).

## Surprises / notes
- The wire format `<port>:<nonce>` and `<nonce>\n<prompt>` is unchanged.
- The nonce lookup compares with the constant-time `same` over every entry.
