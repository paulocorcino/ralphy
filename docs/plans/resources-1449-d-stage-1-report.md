# Stage 1 — One shared peer subscription with a 30 s linger — Post-stage report

**Backlog items:** #1453 (D11)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-d.md

## Files changed
- `crates/ralphy-daemon/src/peer/subscription.rs` (new, 407 lines) — `SharedKind { Machine }` with
  `union(&[Value]) -> Value` (`machine_union`: the deepest known level of `MACHINE_LEVELS`, `own: true`, the
  sorted set of every hold's `views`, absent when none); `PeerState { Live(Command), Disconnected, Unsupported }`;
  `Timing { linger, retry }` with `Timing::PRODUCTION` (30 s, 15 s); `PeerSubscriptions::new(SelfRef, Timing)`,
  `hold(peer, kind, payload) -> SubscriptionHold`, the private `release` / `end_after` (the linger), and the
  `#[cfg(test)] upstreams()`; `SubscriptionHold::state() -> watch::Receiver<Option<PeerState>>`, released on
  drop. The private `Upstream` task (`run`, `attempt`, `serve`, `read`, `take`, `wait`) opens the channel with
  `peer::client::open_channel`, reopens it at once when the union or the descriptor changes, turns a
  `channel.closed` "refused" into `Unsupported` and ends (no retry), and turns a failed probe, dial or a gone
  socket into `Disconnected` and dials again after `retry`. One `tracing::debug!` at each open and each end.
- `crates/ralphy-daemon/src/peer/subscription/tests.rs` (new, 257 lines) — C1.1–C1.5. The peer is the daemon
  router (`crate::router` on `127.0.0.1:0`, bearer token, scratch store), or a stand-in axum app whose
  `/api/peer/hello` passes the handshake and whose `/ws` answers each `channel.open` with `channel.closed`
  "refused" and counts the opens. Timing in the tests: linger 200 ms, retry 300 ms.
- `crates/ralphy-daemon/src/peer.rs` — `pub(crate) mod subscription;` under
  `#[cfg_attr(not(test), expect(dead_code, reason = "the machine meter of the local fleet is its first reader"))]`
  (rustfmt spreads it over 8 lines). Stage 2 must remove that attribute: the `expect` fails once the module has a
  reader.

## Gate results
- `cargo clippy -p ralphy-daemon --locked --all-targets -- -D warnings`: exit 0.
- `cargo run -q -p xtask -- complexity --check --base main`: exit 0; `Upstream::read` (the `select!` loop) scores
  10, the cap, and every other new function is below 7. A new branch in `read` needs its own function.
- `cargo nextest run -p ralphy-daemon --locked --retries 2 --test-threads 6`: 2159 run, 2159 passed, 2 skipped,
  no test needed a retry (5 leaky tests in `collect_grandchild` and `peer_tunnel`, not this stage's).
- `gate --fast` (verify script, first run): every row ok except `lint-added`: 2 `clippy::indexing_slicing`
  sites in `machine_union`. Fixed: the union is built as a `serde_json::Map`, and the level is found in
  `MACHINE_LEVELS` without an index. `python docs/lint/gate.py added --base main` then gave 0 sites; C1.2 was
  seen red again on the new code (the `own` insert removed).
- File sizes: 407 and 257 lines; no line over 100 characters. LF endings.

## Acceptance criteria audit
- C1.1 `two_holds_of_one_peer_share_one_upstream`: pass. red: `subscription.rs` key = daemon id + hold id fails
  only this test.
- C1.2 `the_machine_union_merges_the_views`: pass. red: `machine_union` drops `own: true` fails only this test.
- C1.3 `the_upstream_ends_after_the_linger`: pass. red: `release` removes the entry at once (no linger) fails only
  this test.
- C1.4 `a_refused_open_is_unsupported_and_not_retried`: pass. red: "refused" read as `End::Lost` fails only this
  test.
- C1.5 `an_unreachable_peer_is_disconnected_and_dialed_again`: pass (the port is freed, the hold reads
  `Disconnected`, then a daemon binds the same port and the upstream count reaches 1). red: `run` returns after
  the first `Lost` fails only this test.
- C1.6: `grep -nE 'nudge|wake' crates/ralphy-daemon/src/peer/subscription.rs` finds nothing.

## Deviations from plan
None. No file outside the stage's list changed.

## Decisions
- **The hold reads `watch::Receiver<Option<PeerState>>`, not `watch::Receiver<PeerState>`.** `None` means "not
  read yet": no frame, no refusal and no failure so far. Rejected: starting at `Disconnected` — the page would show
  "Disconnected" for every peer during the first dial, and that is the state it must not be able to confuse with
  "not read yet" (the third one-way door). Stage 2 maps `None` as it chooses (for example, no numbers and no word).
- **`PeerState::Live` carries the decoded `Command`** of the last frame (for `machine`, the `machine.meter`
  command). A frame that is not a command is ignored.
- **A change of the peer's descriptor reopens the upstream**, as a change of the union does: the ask is
  (descriptor, union), so a peer whose port or address changed in the store is dialed at the new place.
- **The union's `level`** is the deepest level any hold names, from `MACHINE_LEVELS` (only "meter" today; the
  `detail` level is added to the end of that list). A level the list does not know counts as "meter".

## Surprises / notes
- `peer::client::probe` (through `websocket`) still runs `diagnose_failed_dial` after a failed handshake. For a
  tunnel peer that calls `tunnel::hold_open`, which may start `ssh`; for a WSL peer it asks whether the distro runs.
  It never starts the distro or its daemon. This is the existing probe, not code of this stage; the subscription
  itself names neither the nudge nor the tunnel.
- An `Unsupported` subscription is not retried while any hold lives, even when the peer is updated later. It is
  asked again only after the linger ends it and a new hold starts it. This follows the plan (P1).
- A peer with no listener on Windows loopback was diagnosed in well under a second here; C1.5 took 1.4 s.
- `CloseReason` of the mux is private to `mux`, so the reason word "refused" is a constant `REFUSED` in the
  module, with a comment naming `CloseReason::Refused`.
