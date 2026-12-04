# Stage 8 - Identify the daemon that hosts a session - Post-stage report

**Backlog items:** #1135; High ownership finding in reviewer_001
**Commit:** _filled by parent_
**Plan:** ade-fixes-and-lint-pins-1132-1137.md

## Files changed

- `docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-8-report.md:1`
- `crates/ralphy-daemon/assets/ui/wb-console-checkout.ts:119`
- `crates/ralphy-daemon/assets/ui/wb-console-dormancy.ts:140`
- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts:202`
- `crates/ralphy-daemon/assets/ui/wb-console-terminal-link.ts:161`
- `crates/ralphy-daemon/assets/ui/wb-console-terminal.ts:186`
- `crates/ralphy-daemon/assets/ui/wb-session-route.ts:10`
- `crates/ralphy-daemon/src/routes.rs:39`
- `crates/ralphy-daemon/src/routes/api_sessions.rs:142`
- `crates/ralphy-daemon/src/routes/session_target.rs:16`
- `crates/ralphy-daemon/src/routes/ws_session.rs:40`
- `crates/ralphy-daemon/src/routes/ws_session/reattach.rs:13`
- `crates/ralphy-daemon/src/routes/ws_session/relay.rs:43`
- `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs:177`
- `crates/ralphy-daemon/src/tests/console_records.rs:343`
- `crates/ralphy-daemon/src/tests/peer_session_query.rs:284`
- `crates/ralphy-daemon/tests/fleet_session/fleet_console.rs:242`
- `crates/ralphy-daemon/tests/sessions/console_reattach.rs:20`
- `crates/ralphy-daemon/tests/sessions/host_routing.rs:49`
- `crates/ralphy-daemon/tests/sessions/main.rs:21`
- `crates/ralphy-daemon/ui-tests/wb-console-checkout.test.mjs:140`
- `crates/ralphy-daemon/ui-tests/wb-console-dormancy.test.mjs:76`
- `crates/ralphy-daemon/ui-tests/wb-console-terminal-channel.test.mjs:36`
- `crates/ralphy-daemon/ui-tests/wb-console-terminal-fixture.mjs:197`
- `crates/ralphy-daemon/ui-tests/wb-console.test.mjs:339`
- `crates/ralphy-daemon/ui-tests/wb-session-route.test.mjs:28`
- `crates/xtask/tests/ratchets/failure_free_text.rs:16`
- `docs/ARCHITECTURE.md:228`
- `docs/adr/0036-workbench-daemon-integration-protocol.md:256`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-e2e.py:1`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-8.py:1`
- `docs/plans/ade-fixes-and-lint-pins-1132-1137.md:1`

ADR-0036 defines explicit, missing and empty destinations before the code.
The architecture fact index records the session host as the routing owner.
The shared resolver validates host, id and canonical project for close and
id-based opens. Peer requests carry the receiving peer's own project prefix
and explicit host, preserving confinement on older receivers.

The browser carries a known host through restore, reconnect, fallback watch,
takeover, dormant wake and both close callers. Launch routing is unchanged.
Existing owner tests cover the wire builders, terminal and chrome paths.
The daemon owner now creates local and peer sessions with the same id and
peer project, and preserves their records and all non-target session rows.

The peer regression and gzip fixture were moved in a separate, behavior-only
commit. The original peer block is token-identical to the pre-stage version;
the existing test remains registered once. Parent support changes update the
stage scope, verifier and required report count.

## Gate results

- `cargo check --locked -p ralphy-daemon`: pass.
- Stage 8 verifier: focused UI 49/49 and daemon suite 1,445/1,445 passed;
  two existing daemon skips and five existing leaky annotations remain.
- The full gate passed every executed row except Clippy, added-line lint and
  the free-text ratchet. Its Windows workspace suite passed 3,657/3,657 with
  14 existing skips and five existing leaky annotations; doctests passed.
- Exact failed-step reruns passed: workspace Clippy; added-line lint with
  zero new sites in all four scans; all 297 xtask tests, including ratchets.
- After the required split, both moved/local daemon owners passed; registration
  remained two selected tests and 1,445 filtered tests. The size check passed.
- Rust formatting, whitespace and declared-file scope checks passed. The
  editorconfig check passed after this report was written.
- Every Cargo command used `CARGO_TARGET_DIR=target-host-routing`.

Full gate evidence:
`docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-stage-8-full-20261203-120054-632.log`.
Recovered checks:
`docs/plans/logs/stage8-clippy-rerun.log`,
`docs/plans/logs/stage8-lint-added-rerun.log`,
`docs/plans/logs/stage8-ratchets-rerun.log`, and
`docs/plans/logs/stage8-moved-owner-green.log`.
The original verifier result is retained; the parent runs the final full
end-to-end gate after the stage commit.

## Acceptance criteria audit

- [x] Explicit hosts select only the named local daemon or known peer.
- [x] Empty identifies only anonymous local; missing retains legacy behavior.
- [x] Ambiguous hostless peer-project requests refuse rather than choose local.
- [x] Wrong project, unknown host, stale id and onward-relay controls refuse.
- [x] Both hosts support old/current project keys for close, watch, ordinary
  reattach and takeover; output markers and non-target rows are checked.
- [x] Browser ownership comes from row/announcement host, through every path.
- [x] Existing canonical aliases and peer protocol version remain unchanged.
- [x] No public crate API, vendor dependency, timer or browser alias store added.
- [x] No suppression grew. Shared unknown-session responses reduce the measured
  free-text sites from 182 to 180; the ratchet records that reduction.
- [x] The operator daemon stayed running. Tests use scratch stores and ports;
  no update script, daemon stop or daemon restart ran.

## Mutation evidence

All regression assertions extend existing owners; no new test duplicates an
existing behavior. The original local-precedence mutation in
`routes/session_target.rs` failed the collision owner alone. Under that same
mutation, the full daemon suite passed 1,444 tests and failed only that owner.
See `stage8-rust-precedence-red-focused.log` and
`stage8-rust-precedence-red-suite.log` in `docs/plans/logs/`.
The owner then moved from `console_reattach` to `host_routing` without changing
its behavioral assertions.

Dropping browser host fields failed each of five extended owners alone.
The bounded full UI mutation run passed 1,733 tests and failed exactly those
five owners. This demonstrates sensitivity, not unique coverage of the shared
serializer. Logs: `stage8-ui-red-{route,terminal,dormancy,spawn,checkout}.log`
and `stage8-ui-red-bounded-suite.log`.

Distinct fallback-watch and close-button caller mutations each failed their
existing owner alone. Together, the bounded UI suite passed 1,736 tests and
failed exactly those two owners. Logs: `stage8-ui-red-fallback.log`,
`stage8-ui-red-close-caller.log` and
`stage8-ui-callers-red-bounded-suite.log`.

All mutations were restored before green verification. Failing unbounded UI
runs retained Node handles after emitting the cases; only verified owned test
runner/child PIDs were ended. Force-exit was used solely for bounded mutation
evidence. The authoritative UI gate used its ordinary command and passed.

## Deviations from plan

The parent synchronized three necessary existing fixture/pin files into the
scope after compilation and owner tests exposed caller fallout. It also
allowed the required free-text ratchet reduction. No unrelated files changed.
The size gate required the two behavior-preserving fixture moves. Failed gate
steps were rerun individually; already passing workspace tests and doctests
were retained as instructed.

## Surprises / notes

The previous fixture gave the local peer-project console id 2 and the peer
session id 1. The revised fixture gives both id 1 and the same project ref.
An existing fleet fixture also needed its already known local host on reattach
and close, because its legacy request is now correctly ambiguous.
Reviewer_001 remains unchanged. Native macOS keyboard and Linux/macOS release
checks from the earlier delivery remain pending before release.
