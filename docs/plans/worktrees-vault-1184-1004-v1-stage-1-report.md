# Stage 1 — The vault file format, on the age library — Post-stage report

**Backlog items:** #998
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v1.md

## Files changed

- `crates/ralphy-daemon/Cargo.toml`: `age = { version = "0.13", default-features = false }`, with a
  comment that names ADR-0092 and the ADR-0072 amendment.
- `Cargo.lock`: 81 new crates and a second version of ten crates; `futures-channel` 0.3.32 → 0.3.34.
- `deny.toml`: ten new `skip` entries (29 crate entries in all).
- `docs/adr/0072-the-security-model.md`: "Amended 2026-12-10" line at the top, and the section
  "Amendment 2026-12-10 — D12: a dated exception for the `age` library".
- `docs/adr/0092-the-vault-keeps-files-out-of-git-in-one-age-file.md`: "Amended 2026-12-10" line,
  and the section "Amendment 2026-12-10 — the first slice": the review of `age`, D5 on
  `age::pq::Identity`, the file layout, the module location, D10 as the daemon can check it.
- `crates/ralphy-daemon/src/lib.rs`: `mod vault;` with
  `#[cfg_attr(not(test), expect(dead_code, ...))]` (no caller until Stage 2).
- `crates/ralphy-daemon/src/vault.rs`: the module root (`mod body; mod format;`, tests).
- `crates/ralphy-daemon/src/vault/format.rs`: `HEADER`, `VaultError`, `check_password`, `create`,
  `open`, `read_body`, `write_body`, `change_password`.
- `crates/ralphy-daemon/src/vault/body.rs`: the body document, version 1 (`Body`, `Entry`,
  `Anchor`, `EntryState`, `Version`, `Secret`, `Field`, `FieldKind`, `Value`).
- `crates/ralphy-daemon/src/vault/tests.rs`: nine format tests.
- `crates/ralphy-daemon/tests/fixtures/vault/v1.ralphy.vault`: the fixture vault (2564 bytes),
  made once by the new code with the password `correct-horse-vault-fixture-v1`.
- `.gitattributes`: `*.ralphy.vault binary`.
- `docs/design-system/icon.md`: a table "Icons with one meaning" with Lucide `vault` in the FILES bar.
- `docs/design-system/modal.md`: the vault modal as a variant of the modal.

## Gate results

See the verify script stamp (`gate --fast`, then the `ralphy-daemon` suite).

## Acceptance criteria audit

- C1.1 `cargo deny --locked check bans licenses sources`: bans ok, licenses ok, sources ok.
- C1.2 29 crate entries in `deny.toml`.
- C1.3–C1.8: the six named tests pass.
- C1.9 ADR-0092 has `## Amendment 2026-12-10`.
- C1.10 `modal.md` names the vault modal.

## Deviations from plan

None in the file list. Three tests beyond the named ones:
`a_body_written_with_the_identity_reads_back`, `a_file_without_the_header_is_not_a_vault`,
`a_body_of_a_newer_version_is_refused`.

## Surprises / notes

- For Stage 2: `format::create` returns the identity (`Created { bytes, identity }`); the key store
  keeps `identity.to_string()` (an `age::secrecy::SecretString`) and reads it back with
  `age::pq::Identity::from_str`. `read_body` and `write_body` need only the identity.
- A wrong password is age's `DecryptError::DecryptionFailed` from the scrypt stanza; it maps to
  `VaultError::WrongPassword` ("wrong password").
- A body JSON error keeps only its line and column: a serde message can quote a value.
- Body times are RFC 3339 `String`s and the version hash is a hex `String`: the workspace `jiff`
  has no `serde` feature, and turning it on was not in the file list.
- scrypt runs at age's default work factor (about one second per encrypt or decrypt), so the
  format tests take 1 to 9 seconds each; dependencies build with `opt-level = 3` in dev.
- The `mod vault` dead-code `expect` must go in Stage 2, when the verbs call the format (the
  `expect` then fails as unfulfilled).
- The C1.7 test reads the committed fixture, so a change of `HEADER` also fails C1.6.
