# Stage 2 — A main daemon reads the new token of a peer over ssh — Post-stage report

**Backlog items:** #1525
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-f.md

## Files changed

- `crates/ralphy-daemon/src/peer/renew.rs` (new, with `renew/tests.rs`) - `token_refused`, `token_accepted`, `start`: when
  the flow runs, one turn per host, the wait, and the end of the readings. `as_stored` gives a long task the peer of now.
- `crates/ralphy-daemon/src/peer/client/handshake.rs` - a 401 through a tunnel calls `token_refused`; an answer of the known
  daemon calls `token_accepted`.
- `crates/ralphy-daemon/src/peer/token.rs` - `replace` (public as `peer::replace_token`): only the token changes, and only
  when the store has the descriptor and the token that were read.
- `crates/ralphy-daemon/src/peer/tunnel/backoff.rs`, `tunnel.rs` - `wait_after`, the one table of waits, now shared.
- `crates/ralphy-daemon/src/peer/key_replacement.rs` - `end_within` is visible to `renew.rs`.
- `crates/ralphy-daemon/src/peer.rs` - `mod renew`, two re-exports.
- `crates/ralphy-daemon/src/dispatch/host.rs` - `refresh_token_argv`, which is no `Verb`.
- `crates/ralphy-cli/src/host/pair/refresh.rs` (new, with `refresh/tests.rs`) - the flow.
- `crates/ralphy-cli/src/host/pair/replace_key.rs` - `on_host` is visible to `refresh.rs`.
- `crates/ralphy-cli/src/host.rs`, `host/pair.rs` - `ralphy host refresh-token <host>`, hidden. No split: 445 and 393 lines.
- `crates/ralphy-cli/src/daemon/describe.rs` - `rotate-token` records the replacement.
- `crates/ralphy-daemon/tests/peer_tunnel/renew.rs` (new) - a real daemon, a peer that refuses, and the dial with the new
  token.

## Gate results

The verify script holds the result; its stamp is the one of the stage commit.

## Acceptance criteria audit

- C2.1 `a_refused_token_is_read_again_over_ssh`
- C2.2 `another_daemon_id_gives_no_token`
- C2.3 `a_refusing_peer_is_asked_with_a_backoff`

The mutations that turn each new test red are in the commit body. They ran in two batches, 7 in the CLI and 12 in the
daemon: each batch failed exactly as many tests as it had mutations, one for each.

## Decisions

- **What ends the readings.** The host answered, and asking again cannot help: `describe` fails there (ruling 4), another
  daemon id, the same token as the refused one, or a new token that is refused too. A host that does not answer, or whose
  Ralphy is missing or has another protocol version, can be over later, so it waits with the backoff.
- **A token that the host accepts starts them again,** not only a new start of the daemon. Else a host that the operator
  added again would not be read at its next rotation. The wait does not begin again at once: a host that accepts and
  refuses in turns costs at most the `ssh` of the backoff.
- **How the flow tells the daemon.** The `failed` line of `--json` has the kind `host_keeps_token`
  (`peer::HOST_KEEPS_TOKEN`). Rejected: the text of the error, which changes, and an exit code, which no host flow has.
- **The save compares under the lock of the store.** The descriptor and the token must be the ones the flow read, so a host
  that was removed, edited or added again meanwhile keeps what the store has. The flow then fails, and nothing is saved.
- **A saved token that does not open here is not replaced.** The flow says to add the host again.
- **Only the handshake starts it,** not a 401 of another route.
- **The limit of one flow is 2 minutes.**

## Deviations from plan

Files outside the list, each a consequence:

- `crates/ralphy-daemon/src/sealed/settings.rs` - the lock of a descriptor and its token is taken inside `sealed`, so the
  compare and the save run there
- `crates/ralphy-daemon/src/sealed/settings/tests.rs` - the test of that
- `crates/ralphy-daemon/src/auth/token.rs` - `rotate_token_in` gives the CLI the rule of `replace_token_at`, which is
  private to the daemon
- `crates/ralphy-daemon/src/auth.rs` - re-exports it
- `crates/ralphy-daemon/src/dispatch.rs` - the parent module names the new function of `dispatch/host.rs`
- `crates/ralphy-daemon/src/serve/peers.rs` - `spawn_peer_tasks` starts it, beside the key replacement
- `crates/ralphy-daemon/src/routes/ws_tree/peer_poll/poll_loop.rs` - the tree poller kept the descriptor of its start, so an
  open page would poll with the refused token for good; it reads the peer again after a failed poll
- `crates/ralphy-cli/src/host/report.rs` - the kind of the failure
- `docs/adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md` - the amendment of D6

## Surprises / notes

- To measure by hand on a real Windows host before the release: `describe --with-token` in an `ssh` session signed in with a
  key (ruling 4). When DPAPI does not open there, the daemon logs the reason and asks no more.
- The reason is in the daemon log and in what the flow prints. The host list still says "refused the token … Add the host
  again", also in the seconds when the new token is being read.
- Nothing reads a token while nothing probes the peer. With no page open, a cloud copy or a Telegram claim that gets a 401
  does not start the flow; the next probe does.

## Noticed, not touched

- `crates/ralphy-daemon/src/peer/key_replacement.rs`, `end_within`: its two log texts name the peer key, and it now serves
  the token too. Phase H changes this file, so the function stayed there.
