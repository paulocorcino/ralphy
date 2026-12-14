# Stage 1 — The Google Drive adapter: device flow and token file — Post-stage report

**Backlog items:** #1327
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-b.md

## Files changed
- `Cargo.toml` — `crates/ralphy-storage-gdrive` in `members`.
- `Cargo.lock` — the new package.
- `crates/ralphy-storage-gdrive/Cargo.toml` — new crate: `ralphy-cloud-storage` (path), `anyhow`, `serde`,
  `serde_json`, `jiff`, `ureq`; dev: `tempfile`. `thiserror` is not listed: nothing in this stage needs it.
- `src/lib.rs` — `WriteSecret`, `Endpoints` (`google()`, `new(oauth, api)`), `Client` (`new`, `embedded()` from
  `option_env!`), `GoogleDrive::new(endpoints, client, token_path, write_secret)` and its `CloudStorage` impl:
  `connect`, `status`, `disconnect`; the file verbs return `Refused("not built yet")`.
- `src/device.rs` — `request_code` and one `poll`; `authorization_pending`, `slow_down` (+5 s), `expired_token`,
  `access_denied`; a network error on a poll is `Wait`.
- `src/token.rs` — `TokenFile` (version 1, `refreshed_at` as an RFC 3339 string), read fail-closed, `save` through
  the writer (makes the folder first), `refresh` (after 25 days), `account` (`drive/v3/about`), `revoke`.
- `src/http.rs` — one `ureq` agent (30 s global timeout, no proxy, status not an error), the 64 MiB body cap, the
  https-or-loopback rule, `Reply::failure` built from the status and the `error` field only.
- `src/tests.rs`, `src/tests/fake.rs` — the eight proofs and a fake of the OAuth endpoints and `about` on
  `127.0.0.1:0`.

## Gate results
- `cargo clippy -p ralphy-storage-gdrive --all-targets`: pass.
- `cargo nextest run -p ralphy-storage-gdrive --locked`: 8/8 pass. `cargo nextest run -p xtask --locked`: 298 pass.
- `xtask oversized --check`, `xtask complexity --check --base main`: pass.
- `gate --fast`: run by the verify script after the commit.

## Acceptance criteria audit
- [x] C1.1 `connect_returns_the_code_and_the_page`
- [x] C1.2 `a_poll_that_fails_on_the_network_keeps_waiting`
- [x] C1.3 `an_expired_code_asks_for_a_new_one`
- [x] C1.4 `a_granted_code_connects_and_writes_the_token`
- [x] C1.5 `disconnect_revokes_and_forgets_the_token`
- [x] C1.6 `only_a_loopback_endpoint_may_be_plain_http`
- [x] C1.7 `the_refresh_token_is_never_shown`
- [x] C1.8 `the_token_is_refreshed_once_a_month`
Each one was seen red alone under one mutation (the `red:` lines of the commit body).

## Deviations from plan
- None in files. `thiserror` is left out of the crate's dependencies until a stage uses it (cargo-machete fails an
  unused one).

## Decisions
- `Endpoints::new(oauth, api)` takes two bases: the OAuth server (`/device/code`, `/token`, `/revoke`) and the API
  (`/drive/v3/...`). Rejected: one base — Google serves them from two hosts.
- `disconnect` with a revoke that fails on the network returns the error and keeps the token file, so the operator
  can try again; a revoke answered `invalid_token` counts as done. A disconnect clears a waiting code.
- `connect` always asks for a new code, also when a code waits.
- A failed refresh is an `Err` from `status`; the token file stays as it was.
- `access_denied` returns `Disconnected`.

## Surprises / notes
- Stage 2 needs the access token: `token::refresh` returns it, and the granted flow has one; neither is kept yet.
- `jiff` in the workspace has no `serde` feature, so `refreshed_at` is a string parsed on read; an unreadable time
  makes the file unreadable (fail-closed).
