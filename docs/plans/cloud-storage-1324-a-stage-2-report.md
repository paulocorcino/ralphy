# Stage 2 — The vault header version 2 with a vault id — Post-stage report

**Backlog items:** #1326
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-a.md

## Files changed
- `crates/ralphy-daemon/src/vault/format.rs` - `HEADER_V1`, `HEADER_V2` (`RALPHY-VAULT 2 `), the
  `VaultId` newtype (UUID v4, exact lowercase hyphenated form only), `header()` reads the first line,
  `split` returns `Parts { id, lock, sealed }`, `assemble` writes version 2, `write_body` and
  `change_password` keep the id read (a version 1 file gets a new one), `create` makes a new id,
  `pub(crate) fn vault_id(bytes)` and `pub(crate) fn has_header(bytes)`.
- `crates/ralphy-daemon/src/vault/tests/header.rs` - new: C2.1–C2.5.
- `crates/ralphy-daemon/src/vault/tests.rs` - `mod header;`; the header pin now checks a new
  vault's first line is the version 2 prefix and a 36-byte id, and still holds no secret word.
- `crates/ralphy-daemon/src/vault/tests/keystore.rs` - the header pin moves to version 2.
- `crates/ralphy-daemon/Cargo.toml`, `Cargo.lock` - `uuid.workspace = true` (no new package).

## Gate results
Stage proofs C2.1–C2.5 pass; the whole `vault::` test set (117 tests) passes. Gate: see the verify
script's stamp.

## Acceptance criteria audit
- C2.1 a_version_1_vault_opens - pass
- C2.2 the_next_write_gives_version_2_and_keeps_its_id - pass
- C2.3 a_header_with_a_bad_vault_id_is_not_a_vault - pass
- C2.4 the_vault_id_is_read_without_the_password - pass
- C2.5 a_password_change_keeps_the_vault_id - pass

## Deviations from plan
- No new `tests/fixtures/vault-v1.vault`: the repo already holds a version 1 fixture made by the
  code before this change, `crates/ralphy-daemon/tests/fixtures/vault/v1.ralphy.vault`, with its
  password and one entry and one secret (`FIXTURE_PASSWORD` in `vault/tests.rs`). A second copy
  would be the same rule twice. The header tests use it.
- `crates/ralphy-daemon/src/vault/conflict.rs` (consequence): it checked `starts_with(HEADER)`;
  it now calls `format::has_header`, so a version 1 and a version 2 side both count as a vault.
- `vault_id` carries `#[cfg_attr(not(test), expect(dead_code, ...))]` until Stage 3 calls it;
  Stage 3 removes the attribute (the `expect` fails the build once it is used).

## Surprises / notes
- `keystore::vault_id(canonical path)` already exists and means a different id (the key store
  record of a checkout path). `format::vault_id(bytes)` is the header id; Stage 3 should keep
  the two apart by module path.
- The test name `the_header_holds_only_the_format_version` is kept, because the verify script of
  an older plan (`worktrees-vault-1184-1004-v1`) matches it.
