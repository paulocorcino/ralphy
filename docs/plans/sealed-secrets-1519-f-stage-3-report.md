# Stage 3 — The vault identity is replaced once per vault — Post-stage report

**Backlog items:** #1525
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-f.md

## Files changed
- `crates/ralphy-daemon/src/vault/format.rs` - `HEADER_V3`, the closed set `Header`, `replace_identity`,
  `identity_was_replaced`.
- `crates/ralphy-daemon/src/vault/verbs/password.rs` - `replace_once` and `may_replace`; the password check and the
  password change call it; `typed`, one typed password at a time.
- `crates/ralphy-daemon/src/vault/verbs/open.rs` - opening calls `replace_once`; `state` reads the body under the lock
  of the vault writes (`capture::read_open`), so it never sees a replacement half done.
- `crates/ralphy-daemon/src/vault/keystore.rs` - `replace` (the old identity set aside, then the new one), `seals`.
- `crates/ralphy-daemon/src/vault/tests/replace_identity.rs` (new), `tests/header.rs`, `tests/conflict.rs`, `tests.rs`.
- `docs/adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md` - the amendment of header version 3.
- `changelog.d/1525.md` - one sentence set for both replacements of the phase.

## Gate results
See the verify stamp: the script runs the gates once, after the commit.

## Acceptance criteria audit
C3.1 to C3.5 have the named tests. The mutations that turn them red are in the commit body.

## Decisions
- **A new vault keeps header version 2.** Rejected: version 3 from the start; the version would not say any more that the
  identity was replaced, and an older Ralphy could not open a new vault. So a new vault is replaced once too, as a new
  install replaces its token (stage 1).
- **The password check of every 14 days replaces the identity too.** The stage names the change and the opening. A vault
  that is open on its only host is never opened again, so without the check its old identity would stay for good. ADR-0109
  D6 says "the next time the operator types the vault password for another reason".
- **A version 3 vault keeps its identity in a password change:** "once per vault".
- **No replacement in a store with no store key:** the new identity would lie in clear, and version 3 would stop the
  replacement that matters.
- **A stop between the store and the vault file needs no password.** The read of the vault finds that the identity set
  aside opens the file, and keeps it again.
- **The relay grants end before the write.** When they cannot be ended, nothing is replaced, and the next typed password
  tries again. After the write, version 3 would allow no second try.
- **When git cannot say whether the vault is in a merge conflict,** the vault keeps its identity.

## Deviations from plan
Consequences, with the cause of each:
- `crates/ralphy-daemon/src/vault/capture/vault_file.rs` - the lock of every vault write is private to this file, so the
  sequence (store, vault file, open again) and its undo run there, as each other write does.
- `crates/ralphy-daemon/src/vault/capture.rs` - re-exports the new function.
- `crates/ralphy-daemon/src/vault/conflict.rs` - `in_conflict` is visible to the verbs; `opened`, which seals the kept
  other side to the new identity and deletes the old one, has a wider comment and log text.
- `crates/ralphy-daemon/src/vault/verbs.rs` - the call of `conflict::opened` moved into `open::open`: it must end before
  the replacement sets another identity aside.

## Surprises / notes
- `a_vault_that_cannot_be_written_keeps_its_identity` runs on Windows only: it needs a handle that refuses a rename.
- Opening again costs one more scrypt run, about 1 s, once per vault.

## Noticed, not touched
- `crates/ralphy-daemon/src/routes/ws_command/vault_from_peer.rs`, `Relayed::reply`: a relay that already has a grant gets
  no new one from a typed password (`granted || self.grant_made(..)`). When that password replaces the identity, the
  grant ends, the reply still says `granted: true`, and the peer asks for the password one more time. It happens once per
  vault. `self.grant_made(..) || granted` would end it.
- `docs/vault.md` does not say that an older Ralphy cannot open a vault with a replaced identity.
- `CONTEXT.md`, **Vault**: "the operator commits it" is out of date since the amendment of 2026-12-15 of ADR-0092.
