# Stage 2 — Engine verbs, logs and shells on a peer — Post-stage report

**Backlog items:** #1436
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-d.md

## Files changed

- `docs/adr/0105-the-ade-shows-the-containers-of-each-host.md`: D11 says the 55 s, the unknown result, the two headers, and
  the line of an operation that was not sent.
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs`: the relay of an Engine verb, and the answer of the peer.
- `crates/ralphy-daemon/src/routes/ws_command.rs`: the export of that answer, one line.
- `crates/ralphy-daemon/src/routes/api_peer.rs`: a peer serves an Engine verb itself.
- `crates/ralphy-daemon/src/routes/audit_layer.rs`, `audit_layer/relayed.rs` (new): who asked, read from the two headers.
- `crates/ralphy-daemon/src/audit/event.rs`: `relayed_by`.
- `crates/ralphy-daemon/src/mux/kinds/containers/logs.rs`, `logs/relay.rs` (new): the log of a peer, on a channel of its own.
- `crates/ralphy-daemon/src/peer/client/containers.rs`: `ForPage` (the headers) and `operate` (one POST, 55 s).
- `crates/ralphy-daemon/src/peer/client/channel.rs`: `open_channel_with` (headers), and `SILENCE`.
- `crates/ralphy-daemon/src/routes/ws_session/relay.rs`, `peer_console.rs`: a container shell is relayed to any peer.
- `crates/ralphy-daemon/tests/containers/relayed.rs`, `relayed/shell_on_peer.rs` (new): two daemons, and a link that drops.
- `crates/ralphy-daemon/src/tests/peer_session_query.rs`: the fields of a relayed shell.

## Gate results

The verify script runs after the commit; its result is in the return to the parent. Before the commit these were green: clippy
and rustdoc of the daemon, `oversized`, `complexity`, `ui-copy`, `lint-added`, the format, `typos`, markdownlint and `jscpd`.
Each new test was seen red.

## Acceptance criteria audit

- [x] C2.1 `a_relayed_operation_is_audited_once_on_the_peer`
- [x] C2.2 `a_peer_serves_an_engine_verb_and_routes_it_nowhere`
- [x] C2.3 `a_log_follow_of_a_peer_loses_no_line`
- [x] C2.4 `closing_the_page_ends_the_follow_on_the_peer`
- [x] C2.5 `a_relay_that_times_out_is_sent_once`
- [x] C2.6 `a_container_shell_on_a_wsl_peer_is_relayed`
- [x] C2.7 `the_words_of_a_peers_engine_reach_no_bearer`

## Decisions

- **A verb that was not sent has its one line on the daemon of the page**, with `peer`: the peer has no line of it. Rejected: no
  line at all, which loses what a device asked for.
- **A relayed verb or shell that names another daemon is refused** (`containers-bad-target`). Rejected: ignore the name, as the
  registry verbs do. That would run the operation on an engine that the request did not name.
- **The headers count on `/api/peer/command` and `/ws` only**, and only with a bearer. A value without the shape of an ID is no
  device, or the daemon `unknown`.
- **Each relayed console of a page carries the headers**, also a reattach by ID: the daemon of the page does not know that a
  session is a shell. The peer reads them for a shell only. Without them the page would lose the words of a failed cleanup.
- **A peer that is lost ends a log with `engine-lost`**, one of the five reasons of phase C. The daemon of the page does not
  open the log again.

## Deviations from plan

- `relayed_by` is `unknown` when the daemon that relays has no identity.
- An old peer that shows its list but has no relay answers "unknown repo" to an operation. No released version is like that.

Consequences, files outside the list:

- `assets/wording/daemon.json`: the words of the two new failures, `containers-not-sent` and `containers-result-unknown`.
- `crates/ralphy-daemon/src/wording.rs`: the codes of the two failures.
- `crates/ralphy-daemon/src/audit/tests.rs`: the new field of `SocketAudit`.
- `crates/ralphy-daemon/src/device.rs`: `DeviceId::parse` is now visible in the crate.
- `crates/ralphy-daemon/src/mux/kinds.rs`: the `containers` kind gets the whole `Ctx`, for the peer store and the caller.
- `crates/ralphy-daemon/src/mux/kinds/containers.rs`: the same.
- `crates/ralphy-daemon/src/peer/client.rs`: the headers on the request of a page socket.
- `crates/ralphy-daemon/src/peer/subscription.rs`: uses `SILENCE`, now one constant.
- `crates/ralphy-daemon/src/routes/ws_session/bridge/channel.rs`: who gets the words of an engine is `is_operator` now.
- `crates/ralphy-daemon/src/routes/ws_session/outbound.rs`: the same.
- `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs`: the same, and the audit line of a shell names the relay.
- `crates/ralphy-daemon/src/routes/ws_session/console_launch.rs`: a shell for another daemon goes to the relay.

## Surprises / notes

- The first run of the verify script failed two ratchets of `xtask`. The scan of message types needs the name of the last log
  frame at the call that sends it, so the name is a literal there again. The count of free error texts finds each call of a
  function named `refused`: the 5 new ones gave a catalog failure, not free text, and the function is `not_served` now. No
  baseline changed.
- For Stage 3: the log open and the shell open need `daemon`. The page does not send it for a log yet
  (`subscribeContainerLogs`), and without it the daemon of the page answers with `no-engine`. An operation already sends it.
- For Stage 3: the reply can have two new failure codes. After `containers-result-unknown` the page reads the container again.
- A shell on a peer closes with `/api/sessions/close?id=&daemon=`, as each console of a peer.
