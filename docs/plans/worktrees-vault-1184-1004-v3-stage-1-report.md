# Stage 1 — Read and restore an entry — Post-stage report

**Backlog items:** #1000
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v3.md

## Files changed
- `crates/ralphy-daemon/src/vault/restore.rs` (new): `restore()` with `Confirmed { restore, overwrite }` and
  `Restored::{AskFirst, AskOverwrite(Existing), Written}`; `make_folders` makes missing folders only below the deepest
  folder that `confine` puts inside the checkout; the target goes through `confine_write`; a folder at the target is
  `RestoreError::BadTarget`; the write is `write_owner_only` or `write_owner_only_executable`.
- `crates/ralphy-daemon/src/vault/verbs/restore.rs` (new): `vault.read` (versions `{hash, time, size}`, the picked
  version's `hash`/`time`/`size`, `kind: text` with `text`, or `kind: binary` with `base64`) and `vault.restore`
  (`ask: confirm`, `ask: overwrite` with `difference`, or `restored: true`). A version is picked by the payload's
  `hash` (stable while captures add versions), else the current one.
- `crates/ralphy-daemon/src/vault/verbs.rs`: `VaultVerb::Read`, `VaultVerb::Restore`, their registry rows and arms.
- `crates/ralphy-daemon/src/vault.rs`: `mod restore;`.
- `crates/ralphy-daemon/src/owner_only.rs`: `write_owner_only_executable` (mode `0o700` on unix; the same DACL on
  Windows); `write_with_mode` holds the old body; `create_owner_only_file` takes the mode.
- `crates/ralphy-daemon/src/dispatch/verb.rs`: `Verb::VaultRead` (Observe) and `Verb::VaultRestore` (Native).
- `crates/ralphy-daemon/src/dispatch/tests.rs`: rows of the two verbs; the registry count 64 → 66 (two places).
- `crates/ralphy-daemon/src/vault/tests/restore.rs` (new): the seven proofs C1.1–C1.7.
- `crates/ralphy-daemon/src/vault/tests.rs`: `mod restore;`.

## Gate results
- Stage proofs (Windows, `cargo nextest run -p ralphy-daemon`): C1.1–C1.7 pass.
- `node --test crates/ralphy-daemon/ui-tests`: 1815 pass, 0 fail.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297 passed.
- `cargo run -q -p xtask -- complexity --check --base main`: pass (`write_with_mode` scores 7).
- WSL Ubuntu-22.04: the seven restore tests and the owner-only tests, 16 passed.
- `gate --fast`: green (the first verify run found `clippy::map_err_ignore` and `clippy::some_filter` on new lines;
  fixed: a `ConfineError` is kept in `RestoreError::Confined` and logged at debug, and `then_some` replaces
  `Some(..).filter`). The whole daemon suite runs in the verify script.

## Acceptance criteria audit
- [x] C1.1 `read_gives_text_or_size_hash_and_dates`: red with `versions` emptied in `read`.
- [x] C1.2 `restore_without_confirmation_writes_nothing`: red without the `said.restore` check.
- [x] C1.3 `restore_over_an_existing_file_needs_the_second_confirmation`: red without the `said.overwrite` check.
- [x] C1.4 `a_restored_file_is_owner_only`: red when an existing file is overwritten with `std::fs::write`.
- [x] C1.5 `a_restored_file_is_executable_only_when_the_captured_one_was`: red (Windows body) when the executable
  branch writes with `std::fs::write`. The `cfg(unix)` body (0700 / 0600) passed in WSL Ubuntu-22.04
  (`cargo test -p ralphy-daemon --lib -- vault::tests::restore owner_only`, 16 passed; not seen red there).
- [x] C1.6 `restore_is_refused_to_a_bearer_caller`: red when `bearer_reaches` gives `Read`/`Restore` to a bearer;
  the same mutation also fails `a_bearer_caller_is_refused_every_vault_verb`, which covers every vault verb by design
  (`every_vault_verb()`), so no mutation can fail C1.6 alone.
- [x] C1.7 `restore_to_another_path_writes_there`: red when the payload's `target` is ignored.

## Deviations from plan
Consequences outside the file list, one per line:
- `crates/ralphy-daemon/src/vault/access.rs` — the two verbs' arms in `bearer_reaches` and `carries_password`
  (operator-only, no password).
- `crates/ralphy-daemon/src/vault/verbs/entries.rs` — the entry-path rule split into `checkout_path(raw)` so the restore
  target reuses it; `entry_path` and `body_refusal` became `pub(super)`.
- `crates/ralphy-daemon/src/vault/entries.rs` — `hash_of` became `pub(crate)`, so the existing file's hash in the
  overwrite difference uses the one hash rule.
- `crates/ralphy-daemon/src/dispatch/argv.rs` — the exhaustive match gets the two verbs.
- `crates/ralphy-daemon/src/tests/vault_access.rs` — `every_vault_verb()` names the two verbs.
- `crates/ralphy-daemon/src/wording.rs` — `VaultNoVersion` and `VaultBadTarget`.
- `assets/wording/daemon.json` — the entries `vault-no-version` and `vault-bad-target`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.read.json` — the shared reply of `vault.read` (text).
- `crates/ralphy-daemon/ui-tests/fixtures/vault.read--binary.json` — the shared reply of `vault.read` (binary).
- `crates/ralphy-daemon/ui-tests/fixtures/vault.restore.json` — the shared reply of a written restore.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.restore--confirm.json` — the reply that asks the first confirmation.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.restore--overwrite.json` — the reply that asks to overwrite.
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` — five tests that read the new fixtures.
- `crates/xtask/tests/ui_contract/reply_fields.rs` — `FLAT_REPLIES` rows of `vault.read` and `vault.restore`.

## Decisions
- Payload and reply shapes (consumed by Stage 3): `vault.read {path, hash?}` →
  `{status, path, executable, versions:[{hash,time,size}], hash, time, size, kind, text | base64}`;
  `vault.restore {path, hash?, target?, confirm, overwrite}` → `{status, restored:false, ask:"confirm", target}`, or
  `{…, ask:"overwrite", target, difference:{kind:"text", file, version} | {kind:"binary", file:{size,hash},
  version:{size,hash}}}`, or `{status, restored:true, target}`. Only a JSON `true` confirms. Rejected: picking a version
  by index, because a capture between the read and the restore shifts the index to another version.
- A restore makes the missing folders of its target, below a folder that resolves inside the checkout. Rejected:
  refusing a target whose folder is gone, because a restore of a file deleted with its folder is the main use.
- An existing file over 2 MB is not read whole: the binary difference gives its size and `hash: null`.

## Surprises / notes
- `dispatch/verb.rs` is at 449 lines; Stage 2 adds five verbs (~25 lines) and stays under 500.
- The overwrite difference of a text file sends the file's current text; the reply goes only to the operator (D10).
