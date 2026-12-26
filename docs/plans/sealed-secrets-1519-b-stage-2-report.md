# Stage 2 — The daemon's own secrets go through the sealing pair — Post-stage report

**Backlog items:** #1521
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-b.md

## Files changed
All paths are under `crates/ralphy-daemon/`.
- `src/sealed.rs`: `open_sealed_at`, `seal_owner_only_at` and `open_or_mint_at` for a caller that has
  the path; `open_text` and `parse_text` read a value as text. A value that is only white space is
  `Reason::Empty`.
- `src/sealed/secret.rs`: `Secret::store_of(path)`.
- `src/auth/token.rs`, `src/totp.rs`, `src/device.rs`, `src/password.rs`: each load, save and mint
  names its `Secret` and calls the pair. The three mints are `open_or_mint_at`. The file names come
  from `Secret::path_in`.
- `src/auth/boot.rs`: `login_secret`, `needs_login_secrets`, `token_at_boot`, `rebuild_in(dir)`.
- `src/vault/keystore.rs`: `keep` and `read_identity` use the pair; new `open_identity` reads an
  identity that does not open as a closed vault; `open_vaults` lists only identities that open.
- `src/vault/kept.rs`: the received grants use the pair.
- `src/routes/api_security/store.rs`: a factor that does not open is set, and `unusable` names it.
- Tests: `src/auth/boot/tests.rs` (new), `src/sealed/tests.rs`, `src/auth/token/tests.rs`,
  `src/vault/tests/keystore.rs`, `src/vault/tests/conflict.rs`, `src/tests/security_store.rs`,
  `src/routes/api_security/step_up.rs`.

`src/audit.rs` did not change: `DeviceKey::load_or_create(path)` keeps its signature, and its caller
already logs the error.

## Gate results
See the stamp of `docs/plans/sealed-secrets-1519-b-verify-stage-2.py`.

## Acceptance criteria audit
The tests were written after the code, not before it. Each one was then seen red under one mutation;
the mutations are in the commit body.
- C2.1 `token_seed_and_device_key_are_minted_by_one_function` (`src/sealed/tests.rs`)
- C2.2 `an_empty_token_file_is_refused_and_kept` (`src/auth/token/tests.rs`)
- C2.3 `a_seed_that_does_not_open_keeps_the_login` (`src/auth/boot/tests.rs`): the seed, the token and
  the password hash, each with require-login, require-token and a network bind
- C2.4 `an_identity_set_aside_still_opens` (`src/vault/tests/keystore.rs`)
- C2.5 `a_vault_whose_identity_fails_is_closed` (`src/vault/tests/keystore.rs`)
- Extra: a login secret that no policy needs does not stop the start; a factor that does not open is
  named in the security state and refuses the step-up; a conflict pick with such an identity.

## Decisions
- **Reply field `unusable`** of `GET /api/security/state`: a list of texts, left out when it is empty.
  Such a factor counts as set. Rejected: a 500 for the whole reply, because the same reply also feeds
  the neighbor bar and the HTML viewer; and `false`, because the dialog would offer a first enrolment.
- **A value that does not parse is `Reason::Damaged`**, with no parser text: the old password error
  quoted the start of the file.

## Deviations from plan
Files outside the list, each a consequence:
- `crates/ralphy-daemon/src/auth/boot/tests.rs`: the new sibling that the plan allows; `auth/tests.rs`
  only makes `state_for` visible to it.
- `crates/ralphy-daemon/src/auth.rs`: exports `token_at_boot`.
- `crates/ralphy-daemon/src/serve.rs`: one line. It read the token with `?` before the policy, so a
  token that does not open stopped every start; step 3 wants that only when the policy needs it.
- `crates/ralphy-daemon/src/auth/token/tests.rs`: `ensure_token_mints_over_an_empty_file` asserted the
  behavior that step 2 removes; C2.2 takes its place.
- `crates/ralphy-daemon/tests/serve_pidfile.rs`: its store now requires the token, so that a token
  that does not read still stops the start. Its assertions did not change.
- `crates/ralphy-daemon/src/routes/api_security/step_up.rs`: a reader with `.ok()` (step 4). A factor
  that does not open made each step-up free; it is refused now, with the reason (`500`).
- `crates/ralphy-daemon/src/vault/capture/vault_file.rs`: a call site of `KeyStore::identity` that now
  reads an identity that does not open as a closed vault (ADR-0109 D5, C2.5).
- `crates/ralphy-daemon/src/vault/changed.rs`: the same, for the two sides of a vault changed outside.
- `crates/ralphy-daemon/src/vault/conflict.rs`: the same, for a merge conflict. A pick leaves the file
  of that identity where it is.
- `crates/ralphy-daemon/src/vault/tests/conflict.rs`: the test of that pick.
- `crates/ralphy-daemon/src/tests/security_store.rs`: the test of the security state.

## Surprises / notes
- For stage 3: `token_at_boot` in `serve.rs` is the first read of the token; the first sealing goes
  before it.
- For stage 4: on a loopback bind with no flag, a login secret that does not open is only in the log
  (once for each read) and in `unusable`. The failure of a vault identity in `open_vaults` is logged at
  `debug`, because the attention list asks every 3 seconds.
- `sealed.lock` now appears in the store at the first write of a secret, also when the CLI writes it.
- Noticed, not touched: `vault/verbs/cli.rs` (`require_open`) and `vault/relay.rs` (`held`) ask only
  whether the identity file exists. With an identity that does not open, the verb behind them answers
  that the vault is closed, so nothing opens; the CLI text is the general one.
- Noticed, not touched: `auth/policy.rs` `require_login_enabled_in` uses `exists()`, so an error when
  the marker is read counts as "off"; `require_token_enabled_in` returns the error.
- Noticed, not touched: `POST /api/security/totp/confirm` replaces a live seed with no step-up, as
  before this stage.
- Load-flaky, not in the list of known ones: `a_vault_write_in_a_peer_checkout_nudges_its_root`
  (`peer/cloud_sender/tests.rs`) passed on its second try in the first run of the verify script: no
  nudge came within its 5 s deadline. Alone it passed 12 of 12 times.
