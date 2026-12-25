# Stage 2 — The Drive refresh token — Post-stage report

**Backlog items:** #1522
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-c.md

## Files changed
A split commit comes before the stage commit: `refactor(storage-gdrive): split tests.rs by the token file`
(new `tests/token.rs`; no behavior change).

- `crates/ralphy-storage-gdrive/src/lib.rs`: `ReadSecret` and `WriteSecret` (boxed functions); `GoogleDrive::new`
  takes them in place of a path and a writer; `forget_token` is `write(None)`.
- `crates/ralphy-storage-gdrive/src/token.rs`: `TokenFile::read(&ReadSecret)` gives `Result<Option<_>>`: a secret that
  does not open, or does not read, is `Refused` with its reason and none of its bytes. `save(&WriteSecret)`.
- `crates/ralphy-storage-gdrive/src/tests.rs`, `tests/token.rs`: `file_secret` builds the pair over a plain file; the
  three new tests (C2.1, C2.2, C2.3).
- `crates/ralphy-daemon/src/sealed/secret.rs`: `Secret::DriveToken` (`cloud-storage/google-drive.json`, kind
  `drive-token`), its words and `again()`; in `ONE_PER_STORE`.
- `crates/ralphy-daemon/src/sealed/leftover.rs`: the sweep also lists `cloud-storage`.
- `crates/ralphy-daemon/src/sealed/remove.rs` (new), `remove/tests.rs`: `remove_sealed(store, secret)` deletes the
  file under the store lock.
- `crates/ralphy-cli/src/daemon/cloud.rs`: the pair over `open_sealed`, `seal_owner_only` and `remove_sealed`; an
  error carries `advice()`.

## Gate results
See the stamp of `docs/plans/sealed-secrets-1519-c-verify-stage-2.py`; it runs after this commit.

## Acceptance criteria audit
- C2.1: `tests::token::the_token_comes_from_the_given_read`
- C2.2: `tests::token::a_token_that_does_not_open_is_refused` (status and disconnect; a damaged file too)
- C2.3: `tests::token::a_disconnect_removes_the_token`

## Deviations from plan
Files outside the list, each a consequence:
- `crates/ralphy-daemon/src/sealed.rs`: `mod remove` and its re-export; the removal needs the store lock, which only
  `sealed` can take.
- `crates/ralphy-daemon/src/sealed/leftover/tests.rs`, `first/tests.rs`: counts of kinds and writes follow the new
  kind (10 kinds, 14 secrets).

## Surprises / notes
- A token that does not open also stops `disconnect`: nothing is removed when the grant cannot be revoked. The advice
  (delete the file, connect again) is the way out.
- A file that opens but does not parse was `Disconnected`; it is now `Refused`.
- The bytes of the token pass through a plain `Vec<u8>` in the adapter (no `zeroize` in that crate).

### Noticed, not touched
- `crates/ralphy-storage-gdrive/src/token.rs`: the refresh token is a `String` that is never zeroed.
