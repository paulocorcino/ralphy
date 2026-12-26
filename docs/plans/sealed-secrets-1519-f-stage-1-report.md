# Stage 1 — The daemon token is replaced on the first signed-in request — Post-stage report

**Backlog items:** #1525
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-f.md

## Files changed
- `crates/ralphy-daemon/src/routes/guard/replace_token.rs` (new, with `tests.rs`) - `starts_with` (which request starts
  it), `run` (off the reactor; it goes on when the browser leaves), `replace` (one turn).
- `crates/ralphy-daemon/src/routes/guard.rs` - calls it after a valid session cookie; `run_with_renewed_cookie` reads the
  cookie of the reply after the handler.
- `crates/ralphy-daemon/src/auth.rs` - `LiveToken`: the store, the fallback token, the mark, the old cookie, the change
  signal.
- `crates/ralphy-daemon/src/auth/session.rs` - `OldCookie`, `OLD_COOKIE_SECS`, `AuthState::cookie_login` and
  `renewed_cookie`: the live token first, then the old cookie of that one login.
- `crates/ralphy-daemon/src/auth/boot.rs` - `boot_in`, `TokenTurn` (the right to replace, one caller at a time, also
  against a rebuild), `token_now`, `token_changes`, `set_token_from_env`.
- `crates/ralphy-daemon/src/routes/api_security/store.rs` - `replace_token_at`, used here and by the dialog.
- `crates/ralphy-daemon/src/sealed.rs`, `sealed/record.rs`, `sealed/first.rs` - the pending mark.
- `crates/ralphy-daemon/src/serve/peers.rs` - `spawn_reannounce` wakes on a new token and reads the one of now.
- `crates/ralphy-daemon/tests/token_replacement.rs` (new) - C1.1 to C1.4 over HTTP, and the bearer.
- `docs/adr/0109-the-secrets-of-the-store-are-sealed-to-this-account-on-this-host.md` - the amendment of D6.

## Gate results
See the verify stamp: the script runs the gates once, after the commit.

## Acceptance criteria audit
C1.1 to C1.5 have the named tests. The mutations that turn them red are in the commit body.

## Decisions
- **Shape of the mark in `sealing.json`.** `"pending": ["daemon-token"]` waits, `"done": [..., "daemon-token"]` was
  replaced, neither waits too. The door says that a store with no entry counts as pending, so removing the mark alone
  could not say "replaced": the entry in `done` says it. A later step (D4a) adds `daemon-token` to `pending` again, and
  `pending` wins over `done`.
- **The swap in memory cannot fail.** The live session is copied with the new token. Rejected: a rebuild from the store
  after the save; it can fail on another secret, and then the disk has the new token and the memory the old one.
- **The session epoch does not move.** A new epoch would end the open sockets, and the plan keeps them.
- **The cookie of a reply is made after the handler.** Before, a request that ran during the replacement could put a
  cookie of the old token over the new one.
- **One try per start (or per change in the security dialog).** With a store that cannot be written, each request would
  wait for a write that fails.
- **The token to fall back to is replaced too.** `boot_token` kept the token of the start: with the file gone, a rebuild
  would have accepted the old token again.
- **A token that is not the one of the store is not replaced:** another process changed the file, or it is the
  operator's.

## Deviations from plan
Consequences, with the cause of each:
- `crates/ralphy-daemon/src/sealed.rs` - the root of the listed folder `sealed/`: `record` is private to it, so the two
  functions of the mark (`token_waits`, `token_replaced`) must be named there.
- `crates/ralphy-daemon/src/serve.rs` - call site of `spawn_reannounce`, which needs the auth state, so the announcement
  comes after `AuthState::boot`; and it says that the token came from the environment.
  `boot_auth` is split from `serve`, which passed the limit of 100 lines.
- `crates/ralphy-daemon/src/routes/api_security/session.rs` - `GET /api/session` accepts the old cookie too; the page
  would show the login card in the 60 seconds.
- `crates/ralphy-daemon/src/auth/tests.rs` - the literal of `AuthState` has another field.
- `crates/ralphy-daemon/tests/first_sealing.rs` - the browser of the test now keeps the cookie that a reply sets, as a
  real one does: the first start replaces the token. New test for the token of the environment.

## Surprises / notes
- A new token of the security dialog now also reaches the peer descriptor at once. Before, a WSL peer announced it only
  at its next start.
- `sealed/first/tests.rs` pins `"pending": ["daemon-token"]` in the record of a new first sealing.
- A person with an old copy of the token can sign a session cookie until the replacement. If that person comes before
  the operator, the replacement keeps that login signed in. ADR-0109 D6 accepts this: the request that comes first wins.
- A new install replaces its token at the first sign-in too, although no plain copy was made: D6 has no exception.

## Noticed, not touched
- `crates/ralphy-daemon/src/serve.rs`, `serve`: with `RALPHY_DAEMON_TOKEN` set and another token in the store, the first
  announcement carries the token of the environment, but the login policy asks for the one of the store
  (`auth/boot.rs`, `credentials_in`). A peer that uses the descriptor is refused.
- `crates/ralphy-cli/src/daemon/describe.rs`, the rotation of the token by the CLI, does not record a replacement, so the
  daemon replaces that token once more.
