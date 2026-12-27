# Stage 1 — The joined read and the shared peer subscription — Post-stage report

**Backlog items:** #1436
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-d.md

## Files changed

- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`: the last bullet of the D17 amendment says how a relay gives the
  engine text.
- `crates/ralphy-containers/src/shown.rs`, `answer.rs`: `runs_here`, false when the engine says "Docker Desktop" and this
  process runs on Linux.
- `crates/ralphy-daemon/src/peer/subscription.rs`, `subscription/kind.rs`: the kinds are in a module of their own.
- `crates/ralphy-daemon/src/peer/subscription/kind/containers.rs`: the payload of `SharedKind::Containers`, and the sum of its
  frames.
- `crates/ralphy-daemon/src/peer/subscription/store.rs`: `StorePeers` and `PeersWatch`, moved out of `machine/fleet.rs`.
- `crates/ralphy-daemon/src/machine.rs`, `machine/fleet.rs`: take the shared subscriptions.
- `crates/ralphy-daemon/src/routes.rs`: makes the one `StorePeers`, for the machine and the containers.
- `crates/ralphy-daemon/src/peer/client.rs`, `client/containers.rs`: a GET can carry headers; `get_containers` waits 15 s and
  sends `x-ralphy-relayed-device`.
- `crates/ralphy-daemon/src/routes/api_containers.rs`, `api_containers/on_peer.rs`, `api_containers/hosts.rs`: the join, the
  forward of a detail read, the rows and the owner rule.
- `crates/ralphy-daemon/src/containers.rs`, `containers/fleet.rs`, `containers/feed.rs`, `containers/said.rs`: a page's feed
  joins the news of the peers.
- `crates/ralphy-daemon/src/mux/kinds/containers.rs`: `own: true`, and the frames of the peers under their daemon ID.
- `crates/ralphy-daemon/tests/containers/peers.rs` (new), `main.rs`: two daemons, and stand-in peers.
- `crates/ralphy-daemon/ui-tests/fixtures/`: `api-containers--fleet.json` (new), `api-containers.json` (`runs_here`).

## Gate results

The verify script runs after the commit; its result is in the return to the parent. Before the commit these were green: clippy
and rustdoc of the two crates, `oversized`, `complexity`, `ui-copy`, `lint-added`, the format, `typos`, markdownlint, `jscpd`,
the UI tests and the xtask ratchets. Each new test was seen red alone.

## Acceptance criteria audit

- [x] C1.1 `a_silent_peer_is_named_and_the_rest_is_listed`
- [x] C1.2 `an_engine_two_daemons_reach_is_listed_under_its_owner`
- [x] C1.3 `a_detail_read_is_answered_by_its_peer`
- [x] C1.4 `a_peer_is_read_only_while_a_page_holds_it`
- [x] C1.5 `a_peer_without_the_route_says_so`
- [x] C1.6 `two_kinds_have_their_own_channel_to_a_peer`

## Decisions

- **The states of a row**: `on`, `off`, `no-answer`, `needs-update` (HTTP 404). `x-ralphy-unanswered` names only the
  `no-answer` peers. Rejected: a missing row, which cannot say why.
- **The value of `x-ralphy-relayed-device`**: the device ID of the page, or `unknown` for a page with no device cookie.
  Rejected: no header without a device, because the local page of a daemon with no login must get the text.
- **`also_here`** is left out when it is empty.
- **An open with `own: true` gets a first `containers.dirty` with `engine: null`.** A peer with no engine sends no other frame,
  so the main daemon could not tell "connected again" from "still lost". `engine: null` means "any list of this daemon".

## Deviations from plan

- **`PeerJoin::ask` is not used** for the list. It keeps an answer for 1 s, so a read made because of a `containers.dirty` could
  get the list from before the change, and nothing would read it again. It also has no longer limit and no header. The list
  asks each peer itself; `name_unanswered` is used.
- **A probe (2 s) comes before each read of a peer.** A tunnel that accepts and does not answer would else hold the whole list
  for 15 s. The probe also checks the daemon ID.
- **No field in `routes/shared.rs`.** `build_router` gives the one `StorePeers` to the machine and to the containers. A field
  that no route reads fails the lint.
- `only=state` still answers for this daemon only: it is the switch of the settings of this daemon.

Consequences, files outside the list:

- `crates/ralphy-daemon/src/mux/kinds.rs`: `own_only` is now read by two kinds, so it moved here.
- `crates/ralphy-daemon/src/mux/kinds/machine.rs`: `own_only` moved out.
- `crates/ralphy-daemon/src/mux/socket/tests.rs`: the new argument of `Machine::start_native` (in the refactor commit).
- `crates/ralphy-daemon/src/mux/socket/read/tests.rs`: the same.
- `crates/ralphy-daemon/ui-tests/shared-replies.test.mjs`: the ratchet of the shared replies wants a UI test that reads each new fixture.

## Surprises / notes

- The shared subscription keeps the last frame only, so a `containers.dirty` that a load follows would be lost. The kind sums
  its frames: a count of changes for each engine, and the last load.
- For Stage 2: `RELAYED_DEVICE` is in `peer/client/containers.rs`, `gets_engine_text` and `device_of` in
  `routes/api_containers.rs`. `Content` in `peer/client.rs` carries the headers.
- For Stage 3: the ADE still reads `?local=1`; it must drop `local=1` to get the join. A peer with no channel makes a
  `containers.dirty` with `engine: null` every 30 s, and a peer that is lost or comes back makes one too. The route has no
  `?daemon=` filter: the owner rule needs every row. The wire types need `runs_here`, `also_here` and the two new states.
- Docker Desktop for Linux also says "Docker Desktop", so its engine has `runs_here: false`. It stays in its row, because no
  other daemon owns that ID.
