# Stage 2 — Split attach and watch out of the session table — Post-stage report

**Backlog items:** #789
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-p.md

## Files changed

- `crates/ralphy-daemon/src/session/manager/attach.rs` (new, 133 lines): `attach`, `attach_as` and `watch`,
  moved as a second `impl SessionManager` block. The REGISTRATION INVARIANT and EXACTLY-ONCE comments moved
  with the code.
- `crates/ralphy-daemon/src/session/manager.rs`: the three methods removed, `mod attach;` added. 496 -> 374 lines.
- `changelog.d/789-idle-consoles-prep.md` (new): `kind: internal`.

## Gate results

- `cargo fmt --all --check`, clippy on `ralphy-daemon` (all targets, all features, `-D warnings`),
  `oversized --check`, `complexity --check --base main`, `changelog --check`: pass.
- Session-manager tests: 54 run, 54 passed.

## Acceptance criteria audit

- C2.1 to C2.5: pass.

## Deviations from plan

- Attempt 1 stalled on a cargo build and was discarded. Attempt 2 did the move and the lint gates, but the test
  binaries did not link: the disk C: was full (os error 1455, LNK1318). The parent freed space, ran the tests
  with `CARGO_PROFILE_DEV_DEBUG=0` (operator's choice, to make the debug build smaller), wrote this report and
  committed.

## Surprises / notes

- `attach_as` scores 8 in the complexity check (limit 10).
- A full debug build of the daemon's tests needs more than 20G of free disk on this machine.
