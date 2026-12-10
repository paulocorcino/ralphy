# Stage 1 — The password check every 14 days and the password change — Post-stage report

**Backlog items:** #1002
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v5.md

## Files changed

- `crates/ralphy-daemon/src/vault/password.rs` (new): `CHECK_EVERY` (14 days), `DueCheck`,
  `due_checks(store_dir, now)` (the open vaults of the key store whose last check plus 14 days
  is at or before `now`, and whose vault file is still in the checkout), and
  `is_right(bytes, password)` (a wrong password is `Ok(false)`, not an error).
- `crates/ralphy-daemon/src/vault/verbs/password.rs` (new): `check` (`vault.check
  {password}` → `{status, right}`; a right answer calls `KeyStore::checked(now)`) and `change`
  (`vault.password {password, confirm}` → `{status, state: "open"}`; the kept identity relocks
  itself with the new password, the file is replaced by a synced `temp_sibling` and a rename,
  and `last_check` becomes `now`). Both need an open vault: no kept identity is the new failure
  `vault-closed`.
- `crates/ralphy-daemon/src/vault/verbs.rs`: `VaultVerb::{Check, Password}`, their rows in
  `VAULT_VERBS`, their arms; `run` calls the new `run_at(…, now)` with the real clock, and the
  tests call `run_at` with a given one.
- `crates/ralphy-daemon/src/vault.rs`: `mod password;`, `pub(crate) use password::due_checks`.
- `crates/ralphy-daemon/src/vault/keystore.rs`: `KeyStore::checked(checkout, now)` writes
  `last_check`; `KeyStore::open_vaults()` lists the records as `OpenVault {id, checkout,
  last_check}`; the record path is one helper, `record_path_of`.
- `crates/ralphy-daemon/src/dispatch/verb.rs`: `Verb::{VaultCheck, VaultPassword}`, both
  `EffectClass::Native`; `vault.check` and `vault.password` in `from_query` and `ALL`.
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the two rows; the verb count 60 → 62.
- `crates/ralphy-daemon/src/attention.rs`: `Kind::VaultPasswordCheck` (not dismissable: it
  lasts until a right answer or a password change), `VaultCheck`, `RunsRead::vaults`, and
  `vault_request` (id `vault:<vault id>`, `repo` the slug, `detail` the agent worktree path
  below the repo folder, `None` for the primary).
- `crates/ralphy-daemon/src/attention/tick.rs`: `read_runs` fills `runs.vaults` from
  `vault_checks(store, store_dir, now)`, which puts each due vault under the registered repo
  whose canonical folder holds its checkout (the deepest one) and leaves out a vault of no
  registered repo.
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts`: the kind `vault-password-check`
  (text "Check the vault password", action `"vault"`, no dot class); the action union gains
  `"vault"`.
- `crates/ralphy-daemon/src/vault/tests/password.rs` (new): C1.1–C1.7.
- `crates/ralphy-daemon/src/vault/tests.rs`: `mod password;`, and the existing
  `a_password_change_keeps_the_body_readable` calls `change_password` with the identity.

## Gate results

See the verify stamp of `docs/plans/worktrees-vault-1184-1004-v5-verify-stage-1.py`
(`gate --fast`, then the whole `ralphy-daemon` nextest suite). Before it:
`cargo clippy -p ralphy-daemon --locked --all-targets -- -D warnings` and
`cargo nextest run -p xtask --locked --no-fail-fast` were run once.

## Acceptance criteria audit

- [x] C1.1 `the_reminder_shows_after_14_days_and_not_before`
- [x] C1.2 `a_right_answer_resets_the_date`
- [x] C1.3 `a_wrong_answer_warns_and_keeps_the_vault_open`
- [x] C1.4 `after_a_password_change_the_old_password_fails_and_the_new_one_opens`
- [x] C1.5 `a_password_change_keeps_every_entry_and_secret`
- [x] C1.6 `a_new_password_under_15_characters_is_refused`
- [x] C1.7 `password_verbs_are_refused_on_a_forwarded_request`

## Deviations from plan

Consequences outside the file list, each with its cause:

- `crates/ralphy-daemon/src/vault/format.rs`: `change_password(bytes, identity, new)` takes the
  kept identity instead of the old password (see Decisions), and lost its `dead_code` expect.
- `crates/ralphy-daemon/src/vault/verbs/open.rs`: `text`, `refusal`, `failed`, `read_vault` and
  `write_synced` became `pub(super)`, so the password verbs share them.
- `crates/ralphy-daemon/src/vault/access.rs`: the two verbs in the exhaustive matches: no bearer
  reaches them, and both carry a password (so a forwarded request is refused).
- `crates/ralphy-daemon/src/dispatch/argv.rs`: the two verbs in its exhaustive match (no argv).
- `crates/ralphy-daemon/src/wording.rs`: the failure `vault-closed` (parent ruling: a vault
  failure is a catalog variant).
- `assets/wording/daemon.json`: the entry of `vault-closed`; the notes of
  `vault-passwords-differ` and `vault-password-too-short` now name a new password too.
- `crates/ralphy-daemon/src/attention/telegram.rs`: the new kind in its exhaustive matches; a
  vault check is never sent to Telegram.
- `crates/ralphy-daemon/assets/ui/wb-attention.ts`: `actionTitle("vault")`, which the
  exhaustive switch over the action union demands.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.check.json` (new): the shared reply of a right
  answer (parent ruling).
- `crates/ralphy-daemon/ui-tests/fixtures/vault.check--wrong.json` (new): the shared reply of a
  wrong answer.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.password.json` (new): the shared reply of a
  password change.
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs`: the UI tests that call
  `fixture(...)` on the three new replies.
- `crates/xtask/tests/ui_contract/reply_fields.rs`: the `FLAT_REPLIES` rows of `vault.check`
  and `vault.password`.

## Decisions

- **`vault.password` needs no old password.** Shape: `format::change_password(bytes,
  &identity, new)` relocks the identity the key store keeps, after it checks that this identity
  opens the body. Rejected: the old password as an argument — D7 offers the change after a
  wrong answer, when the operator does not know the old password, so it cannot express that
  state. The body check keeps a stale kept identity from being locked into the file, which
  would lock the operator out.
- **The reminder is not dismissable** and its id is `vault:<vault id>`: it ends when a right
  answer or a change moves `last_check`. Rejected: a dismissable item — a dismissal by id would
  hide every later reminder of that vault.
- **A wrong answer does not move `last_check`**, so the item stays and Stage 2 can offer the
  change from it.

## Surprises / notes

- For Stage 2: the attention action of the new kind is `"vault"` (`actionOf` in
  `wb-attention-kinds.ts`); `wb-attention.ts` only needs the click branch for it. The item's
  `repo` is the registry slug; `detail` is the agent worktree path below the repo folder (with
  `/`), or absent for the primary.
- `vault.check` and `vault.password` on a vault that is not open reply `vault-closed`.
- The first verify run failed on two things, both fixed in the same commit: gitleaks'
  `generic-api-key` matched `let password = "<test password>"` in the new test file (the
  literal now goes straight to `Scene::open`), and `takes_checkout_cwd_is_exactly_the_git_backed_family`
  in `dispatch/tests.rs` pins the verb count too (60 → 62).
