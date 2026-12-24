# Stage 2 — The meter level joins the peers — Post-stage report

**Backlog items:** #1453 (meter of the local fleet; ADR-0107 D1, D10, D11)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-d.md

## Files changed
- `crates/ralphy-daemon/src/machine/fleet.rs` (new) — `Fleet` (the peers folder and one
  `PeerSubscriptions` at `Timing::PRODUCTION`), `Fleet::watch() -> FleetWatch` (one reader's holds of
  `SharedKind::Machine` with `{"level": "meter", "own": true}` on each peer of the store, read at the first wait,
  then every 30 s; the new holds are taken before the old ones drop, so a peer that stays keeps its upstream),
  `peer_entry(daemon, Option<&PeerState>) -> Option<Entry>` (the join rule), `live_entry` (the peer's own
  `local` entry out of its `machine.meter` frame, renamed to the peer's daemon id), and `MeterFeed`
  (`entries()`: the local entry first, then each peer in store order; `changed()`).
- `crates/ralphy-daemon/src/machine.rs` — `mod fleet`; `Machine.fleet: Option<Fleet>`;
  `start_native(peers_dir: PathBuf, me: SelfRef<'_>)`; `Machine::feed(own: bool) -> MeterFeed`. `start(read)`
  (the tests' constructor) has no fleet.
- `crates/ralphy-daemon/src/machine/wire.rs` — `State` gains `Disconnected` and `Unsupported`; `Entry`,
  `Used`, `Commit`, `State` also derive `Deserialize` (a peer's entry is read back typed); `Entry.at` is
  `Option<u64>`; `Entry.unknown` is `BTreeMap<String, String>`; `Entry::without_numbers(daemon, state)`.
- `crates/ralphy-daemon/src/mux/kinds/machine.rs` — `own_only(payload)`; `open` serves a `MeterFeed`; `serve`
  sends a frame when the entry list is not empty and differs from the last one sent; `meter_payload(&[Entry])`.
  Tests: `the_meter_frame_keeps_its_shape` (unchanged golden) and the new `the_fleet_meter_frame_keeps_its_shape`.
- `crates/ralphy-daemon/src/routes.rs` — `start_machine(peers_dir, bound_port, &identity)` builds the `SelfRef`;
  the `RouterShared` literal calls it first (499 lines; `build_router` stays at 100 lines).
- `crates/ralphy-daemon/tests/mux/machine_fleet.rs` (new) — C2.1–C2.4: a peer daemon (bearer token, graceful
  stop on its shutdown signal), a stand-in peer that refuses every open, a main daemon whose store holds the
  peer's descriptor (`peer::write_descriptor`).
- `crates/ralphy-daemon/tests/mux/main.rs` — `mod machine_fleet;`.
- `crates/ralphy-daemon/ui-tests/fixtures/machine-meter--fleet.json` (new) — golden: local live, a live peer, a
  disconnected peer, an unsupported peer. Named as a variant of `machine-meter` (parent ruling, second commit).
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs` — one test reads `fixture("machine-meter--fleet")`:
  every state word is there; live entries have numbers, the others `cpu` and `memory` null.

## Gate results
- `cargo clippy -p ralphy-daemon --locked --all-targets -- -D warnings`: exit 0.
- `cargo run -q -p xtask -- complexity --check --base main`: exit 0; `mux/kinds/machine.rs` `serve` scores 9.
- `python docs/lint/gate.py added --base main`: 0 sites (one `indexing_slicing` in the stand-in peer fixed with
  `.get("channel")`).
- `cargo nextest run -p ralphy-daemon --locked --retries 2 --test-threads 6`: 2164 run, 2164 passed (5 leaky,
  not this stage's), 2 skipped; no test needed a retry. Stage 1 ended at 2159: +5.
- File sizes: every changed file under 500 lines (`routes.rs` 499); no line over 100 characters; LF.

## Acceptance criteria audit
- C2.1 `the_meter_carries_the_local_daemon_and_its_peer`: pass. red: `fleet.rs` `MeterFeed::entries` puts the
  peers before the local entry, fails only this test.
- C2.2 `an_own_meter_open_answers_the_local_entry_only`: pass. red: `kinds/machine.rs` `own_only` compares with
  `Some(false)`, fails only this test. (It passed before the stage: the old kind answered the local entry only.)
- C2.3 `a_stopped_peer_turns_disconnected_with_no_numbers`: pass (about 2 s). red: `FleetWatch::entries` drops
  disconnected entries, fails only this test.
- C2.4 `a_peer_that_refuses_machine_is_unsupported`: pass. red: `FleetWatch::entries` drops unsupported entries,
  fails only this test.
- C2.5 `the_fleet_meter_frame_keeps_its_shape`: pass. red: `wire.rs` `without_numbers` sets `at: Some(0)`, fails
  only this test.
- C2.1, C2.3, C2.4 were first seen red with no implementation (no peer entry within 15 s).

## Deviations from plan
Consequences outside the file list:
- `crates/ralphy-daemon/src/peer.rs` — the `#[cfg_attr(not(test), expect(dead_code, ...))]` on
  `mod subscription` removed: the module now has a reader.
- `crates/ralphy-daemon/src/peer/subscription.rs` — the `#[cfg_attr(test, expect(dead_code, ...))]` on
  `Timing::PRODUCTION` removed: `Fleet::new` reads it in every build, so the `expect` was unfulfilled.
- `crates/ralphy-daemon/src/mux/socket/tests.rs` — a test call site of `Machine::start_native()`: it passes a
  peers folder that does not exist and a `SelfRef` of port 0.
- `crates/ralphy-daemon/src/mux/socket/read/tests.rs` — the same test call site, same arguments.
`routes/shared.rs` did not change.

Consequences of the parent ruling (second commit):
- `crates/ralphy-daemon/ui-tests/fixtures/machine-meter-fleet.json` — removed: renamed to the listed
  `machine-meter--fleet.json`.
- `crates/ralphy-daemon/src/mux/kinds/machine.rs` — (a listed file) the golden name in
  `the_fleet_meter_frame_keeps_its_shape` follows the renamed fixture.

## The fixture name and the shared-reply ratchet (resolved)
The first commit named the golden `machine-meter-fleet.json`; `gate --fast` failed the `ratchets` row
(`shared_replies::message_types_without_a_shared_reply_match_the_baseline`: a fixture name is a message type or
`type--variant`, and a UI test must read it). The second commit, with the same subject, applies the parent's
ruling: the fixture is renamed, the golden name in `the_fleet_meter_frame_keeps_its_shape` follows, and
`shared-replies.test.mjs` reads it. After it, `cargo nextest run -p xtask --locked -E 'test(shared_replies)'`:
2 passed; the UI suite: 2185 passed, 0 failed.
red: `machine/wire.rs` `State::Unsupported` serialized as "refused" (golden rewritten with `UPDATE_GOLDEN=1`)
fails `machine-meter, fleet: every state word is there, numbers only on a live entry`.

## Decisions
- **The fleet golden is `machine-meter--fleet.json`** (parent ruling 2026-12-22): a variant of the
  `machine-meter` message type, read by `ui-tests/shared-replies.test.mjs`. Rejected: `machine-meter-fleet.json` —
  the shared-reply ratchet reads a fixture name as a message type the daemon serves, and none has that name.
- **A peer whose subscription has no state yet (`None`) has no entry.** Rejected: a fourth state word such as
  "reading" — the plan fixes the wire words at three. An absent entry means "not read yet"; an unsupported peer
  has its own word, so the page can still tell the two apart (the third door).
- **An entry that is not live has `at: null`** and `null` numbers, `unknown: {}`. `Entry.at` became
  `Option<u64>`. Rejected: the time the state was read — it would look like a reading time, and D1 says a
  disconnected peer shows no numbers.
- **A peer's entry is read back typed** (`Entry: Deserialize`, `unknown` as owned strings), then renamed to the
  peer's daemon id and marked live. A `machine.meter` frame that does not parse, or any other verb, gives
  "unsupported" (with one `debug!`). Rejected: passing the peer's JSON through — the page would read a peer's
  frame as the peer wrote it.
- **Each page meter channel holds its own `FleetWatch`**; the shared `PeerSubscriptions` keeps one upstream per
  peer for all of them. Rejected: one daemon-wide join task with a reader count — more shared state, and the
  subscription already shares the upstream.

## Surprises / notes
- `SelfRef` is taken when the router is built: a daemon baptized later dials its peers with an empty id until
  restart, as the other peer routes do (`RouterShared.daemon_id`).
- A store re-read runs inside `MeterFeed::changed`; if the page sends a frame on the machine channel during that
  read, the read is dropped and comes back at the next 30 s tick. A page sends nothing on this channel.
