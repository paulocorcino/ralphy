# Stage 1 — The sealing module: store key, sealed file, open or mint — Post-stage report

**Backlog items:** #1521
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-b.md

## Files changed
- `crates/ralphy-daemon/src/sealed.rs` (new): `open_sealed`, `seal_owner_only`, `open_or_mint`,
  `ensure_store_key`, `protection_level`, `ProtectionLevel`. Each takes the folder of the store.
- `crates/ralphy-daemon/src/sealed/secret.rs` (new): `Secret`, its kind, id, path and shown name.
- `crates/ralphy-daemon/src/sealed/blob.rs` (new): the sealed file, version 1.
- `crates/ralphy-daemon/src/sealed/store_key.rs` (new): the `store-key` file, `open`, `make`, and the
  opened keys in memory.
- `crates/ralphy-daemon/src/sealed/mechanism.rs`, `mechanism/dpapi.rs` (new): the mechanisms, their
  order on this platform, and the DPAPI calls.
- `crates/ralphy-daemon/src/sealed/record.rs` (new): reads `sealing.json`. It does not write it.
- `crates/ralphy-daemon/src/sealed/lock.rs` (new): `StoreLock`, a lock on `<store>/sealed.lock`.
- `crates/ralphy-daemon/src/sealed/error.rs` (new): `SealedError { secret, reason }`, `Reason`,
  `StoreKeyError`.
- `crates/ralphy-daemon/src/sealed/tests.rs` (new): 14 tests (13 off Windows).
- `crates/ralphy-daemon/src/lib.rs`: `pub mod sealed`.
- `crates/ralphy-daemon/Cargo.toml`, `Cargo.lock`: `chacha20poly1305`, and the
  `Win32_Security_Cryptography` feature. `zeroize` was a direct dependency already. The workspace
  `Cargo.toml` did not change: a crate used by one member is declared in that member.

## Gate results
See the stamp of `docs/plans/sealed-secrets-1519-b-verify-stage-1.py`.

## Acceptance criteria audit
The tests were written with the module, not before it. Each one was then seen red under one
mutation that fails it alone.
- C1.1 `a_sealed_secret_opens_again`; red: `sealed.rs` a sealed file written with `fs::write`.
- C1.2 `a_file_of_another_secret_does_not_open`; red: `secret.rs` the authenticator seed
  has the kind of the daemon token.
- C1.3 `a_changed_byte_does_not_open`; red: `blob.rs` the header is skipped, not compared.
- C1.4 `another_store_key_is_a_named_error`; red: `blob.rs` no check of the key id.
- C1.5 `two_mints_end_with_one_secret`; red: `lock.rs` no `file.lock()`; also `sealed.rs` no second
  read under the lock.
- C1.6 `dpapi_protects_and_opens_the_store_key`; red: `dpapi.rs` returns the key in clear.
- C1.7 `no_mechanism_keeps_the_key_owner_only`; red: `sealed.rs` makes the key again when it is
  owner-only.
- Extra tests: the layout of version 1, the rename of a vault identity, a store with no store key, a
  recorded kind, a lost store key, a record that does not read, no mint over a file that exists.

## Decisions (on disk, hard to reverse)
- **Kinds:** `daemon-token`, `totp-seed`, `totp-pending-seed`, `device-key`, `password-hash`,
  `vault-identity`, `peer-grants`. The pending seed has its own kind: confirming it writes the live
  seed, it does not rename a file. Rejected: one kind for both, because the record and the
  associated data could not tell them apart.
- **Associated data:** each length is 8 bytes, little-endian, and the header field includes its line
  end. A secret with no id has an empty id field. Rejected: separators, because an id could hold one.
- **DPAPI entropy:** the bytes `ralphy store key`. Rejected: the key id in the entropy; a changed
  key id already fails as another store key.
- **Id of a vault identity:** the `<id>` of its file name (the hash of the checkout path). ADR-0109
  D1 says **vault id**, which CONTEXT.md defines as the random id in the vault header. The header id
  cannot build the path of the file, and the vault set aside can have another one, so the rename that
  the plan fixes would not open.
- **An empty file is an error** (`Reason::Empty`), in a plain store too, and an empty value is not
  written. Today `ensure_token_at` mints over an empty file; ADR-0109 D5 mints only when no file exists.
- **A lost store key is not made again** once the record names any kind.

## Deviations from plan
- `Mechanism` has the two values this phase can make, `dpapi` and `owner-only`. The other four words
  of the door join with their code in phase D; until then such a key is `StoreKeyError::Damaged`
  ("damaged, or a newer version of Ralphy wrote it").
- C1.5 starts two copies of the test binary itself, not a helper in `src/bin/`: a helper there needs an
  integration test, and both are outside the file list.

## Surprises / notes
- For stage 2: `record.rs` reads `version` and `secrets` only. `done`, `pending` and the write are
  still to do, and the write must hold `StoreLock`, which is not reentrant. Seal the files of a kind
  before the record names it: `open` reads the record first.
- For stage 2: until the record names a kind, a sealed file whose first 14 bytes are damaged reads as
  a plain value.
- `open` reads the `store-key` file on each call and compares it with the copy in memory; DPAPI runs
  once per file. So a daemon whose store key was deleted reports it at once, and never seals with a
  key that a restart could not open.
- ADR-0072 D13: the new `unsafe` and the new crate are flagged by `xtask capabilities` on the pull
  request; a person approves them.
- Noticed, not touched: docs/ARCHITECTURE.md §6 and §7 do not list DPAPI and the protection level yet
  (ADR-0109, Consequences).
