# Stage 3 — The token of a peer, and a CLI that opens no token it does not need — Post-stage report

**Backlog items:** #1522
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-c.md

## Files changed
A split commit comes before the stage commit: `refactor(daemon): split peer.rs by the store of the descriptors` (new
`peer/store.rs`; no behavior change).

The stage commit:
- `crates/ralphy-daemon/src/sealed/secret.rs`: `Secret::PeerToken { id }` (`peers/<id>.token`, kind `peer-token`), its
  words, `again()`, and its listing `peer_tokens`.
- `crates/ralphy-daemon/src/sealed/first.rs`: `seal_peer_tokens` lists the descriptors under the store lock, moves each
  token out, then seals and records the kind.
- `crates/ralphy-daemon/src/sealed/settings.rs`, `error.rs`: the name of a settings file can be made at run time, and
  the file can be in a folder of the store.
- `crates/ralphy-daemon/src/sealed/leftover.rs`: the sweep also covers `peers/<id>.token` and `peers/<id>.toml`.
- `crates/ralphy-daemon/src/sealed/kept.rs`: `keep_peers`, so a removed peer leaves the list of closed secrets.
- `crates/ralphy-daemon/src/sealed.rs`: `file_names`, for the pin only.
- `crates/ralphy-daemon/src/peer/token.rs` (new): where the token of a descriptor is, and the cut of its text.
- `crates/ralphy-daemon/src/peer/store.rs`: `read_store` joins the token, `write_descriptor` parts it;
  `PeerReject::ClosedToken`, `known_in`, `remove_descriptor`. A parse error quotes no line of the file.
- `crates/ralphy-daemon/src/auth/token.rs`: `loopback_token(store)`; `effective_token` is gone (no caller).
- `crates/ralphy-cli/src/daemon/bearer.rs`: uses `loopback_token`, once.
- `crates/ralphy-cli/src/host.rs`: `nudge` uses the shared bearer.
- `crates/ralphy-cli/src/vault/client.rs`: mints no token.
- `crates/ralphy-cli/src/host/pair/remove.rs`: removes both files through `remove_descriptor`.
- `crates/ralphy-daemon/src/tests/sealed_files.rs` (new): the pin.
- ADR-0109 (D3, an amendment, Compliance), `docs/ARCHITECTURE.md`, `changelog.d/1522.md`.

## Gate results
See the stamp of `docs/plans/sealed-secrets-1519-c-verify-stage-3.py`; it runs after this commit.

## Acceptance criteria audit
- C3.1: `peer::tests::token::a_tunnel_descriptor_holds_no_token`
- C3.2: `auth::token::tests::loopback_asks_for_the_token_in_two_cases`
- C3.3: `peer::tests::token::a_closed_peer_token_keeps_the_other_peers`
- C3.4: `tests::sealed_files::only_sealed_names_the_sealed_files`
- C3.5: `host::pair::tests::remove::a_removed_host_leaves_no_token`

## Decisions
- **A daemon on a network address is a third case.** The plan names two cases, for a daemon on 127.0.0.1. A daemon with
  `--bind 0.0.0.0`, or with a stored network address (a shared host), asks for the token on every address, so the CLI
  would have been locked out. `loopback_token` uses the daemon's own rule (`needs_login_secrets`), with the `--bind` of
  `daemon.pid`, else the address of `daemon.toml`. The ADR amendment says so.
- **`ralphy vault` sends the word `ralphy-cli` as its bearer when the daemon asks for no token.** The daemon reads a
  request with no bearer as one of the operator, so none would give the CLI the rights of the operator. Rejected: mint
  a token (the plan forbids it).
- **The id of a peer token is the name of its descriptor file**, which is the daemon id in each file that Ralphy
  writes. Rejected: the `daemon_id` inside the text; a file written by hand could name a path outside the folder.
- **A descriptor that does not read keeps the kind `peer-token` from being recorded,** as for Telegram: it can hold a
  token in clear. The attention list names the file.

## Deviations from plan
The callers `console.rs`, `daemon/confirm.rs`, `daemon/stop.rs` and `doctor/probe.rs` did not change (ruling of phase B).
Files outside the list, each a consequence:
- `crates/ralphy-cli/src/daemon/bearer.rs`: named by the ruling of phase B.
- `crates/ralphy-daemon/src/auth/boot.rs`: the rule "does the policy need the login secrets" lives there.
- `crates/ralphy-daemon/src/auth.rs`: the re-export.
- `crates/ralphy-daemon/src/listen.rs`: `recorded_bind`, the address of the daemon that runs.
- `crates/ralphy-daemon/src/pidfile.rs`: `flag_value`, the one parser of a recorded flag.
- `crates/ralphy-cli/src/daemon/locate.rs`: uses it for `--port`.
- `crates/ralphy-daemon/src/auth/token/tests.rs`: the tests of a listed file.
- `crates/ralphy-daemon/src/serve.rs`: a comment named the function that is gone.
- `crates/ralphy-daemon/src/sealed.rs`: the names for the pin.
- `crates/ralphy-daemon/src/telegram_state/bot.rs`: the type of the file name.
- `crates/ralphy-cli/src/events/config.rs`: the same type.
- `crates/ralphy-daemon/src/routes/api_fleet/view.rs`: the row of a peer whose token does not open.
- `crates/ralphy-daemon/src/routes/api_fleet/tests.rs`: its test.
- `crates/ralphy-daemon/src/usage.rs`: the new variant; such a peer is named as missing.
- `crates/ralphy-daemon/src/fleet/route.rs`: a project of such a peer gives the reason.
- `crates/ralphy-cli/src/host/pair.rs`: a host whose token does not open can be removed, and added again on its port.
- `crates/ralphy-cli/src/host/pair/tests/remove.rs`: the proof of C3.5.
- `crates/ralphy-cli/tests/verbs/vault_cli.rs`: `ralphy vault` with no token, and with one that does not open.
- `docs/daemon.md`: where the token of a host is.

Existing tests whose expectation changed: the counts of `sealed/first/tests.rs` (15 secrets, 11 kinds) and the pattern
of `LeftInSettings` in `sealed/first/tests/settings.rs` (the file name is no longer a static text).

## Surprises / notes
- `ralphy daemon require-token off` removes the marker, and the running daemon still asks for the token until its
  restart. In between the CLI sends none: `daemon restart` cannot list the open consoles, and it ends the daemon
  instead of asking it to stop. Before, the CLI sent the token in that gap.
- A command that needs no token now sends none, so the audit log of the daemon no longer marks it as a bearer caller.
  Only `ralphy vault` still does.

### Noticed, not touched
- `crates/ralphy-daemon/src/peer.rs`: `PeerDescriptor` and `DaemonDescription` derive `Debug`, which prints the token.
- `crates/ralphy-cli/src/daemon/status.rs`: `ralphy daemon status` opens the token only to say that there is one, and
  fails when it does not open.
