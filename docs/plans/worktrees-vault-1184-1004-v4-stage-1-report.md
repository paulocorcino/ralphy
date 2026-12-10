# Stage 1 — Vault secrets in the model and their verbs — Post-stage report

**Backlog items:** #1001
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v4.md

## Files changed

- `crates/ralphy-daemon/src/vault/secrets.rs` (new): the rules of secrets and fields, no I/O.
  `new_secret` (one hidden field `value`), `save` (makes the secret, sets kind and variable
  name, keeps the current value and 10 earlier ones, refuses two equal variable names without
  regard to case, refuses a save past 20 MB, drops the oldest earlier values to make room),
  `reveal`, `remove_secret`, `remove_field` (the last field stays). `SecretError` names a
  secret or a field, never a value.
- `crates/ralphy-daemon/src/vault/verbs/secrets.rs` (new): `vault.secrets`, `vault.reveal`,
  `vault.secret.save`, `vault.secret.remove`, `vault.field.remove`. Every write goes through
  `capture::change`. The list gives each field `name`, `kind`, `env`, `set`, `time` and
  `value`; `value` is `null` for a hidden field. Only `vault.reveal` replies a hidden value.
  Log lines name the secret and count fields.
- `crates/ralphy-daemon/src/vault/verbs.rs`: five `VaultVerb` variants, their registry rows
  and their arms in `run`.
- `crates/ralphy-daemon/src/vault.rs`: `mod secrets;`.
- `crates/ralphy-daemon/src/dispatch/verb.rs`: five `Verb` variants, `from_query` keys,
  `ALL` rows; `vault.secrets` and `vault.reveal` are Observe, the three writes are Native.
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the five rows in `vault_verb_effect_classes`;
  the two verb-count pins go from 64 to 69.
- `crates/ralphy-daemon/src/vault/tests/secrets.rs` (new): C1.1–C1.5, the last-field rule,
  and the shared reply fixtures of the five verbs.
- `crates/ralphy-daemon/src/vault/tests.rs`: `mod secrets;`.

## Gate results

- Stage proofs C1.1–C1.7: pass (nextest, each named test run and passed).
- `node --test crates/ralphy-daemon/ui-tests`: 1815 pass, 0 fail.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297 passed.
- `gate --fast` before the commit: fmt, clippy and lint-added failed on the first run (five
  clippy sites on new lines: `single_match_else`, `map_err_ignore`, `assert_is_empty`, and
  format); fixed, then fmt, clippy and lint-added pass alone. The verify script runs the
  full `gate --fast` and the daemon suite after the commit.

## Acceptance criteria audit

- [x] C1.1 `a_new_secret_starts_with_one_hidden_field_named_value`
- [x] C1.2 `a_field_keeps_ten_earlier_values` (12 saves keep 11 values; an equal value adds none)
- [x] C1.3 `two_fields_of_one_secret_cannot_share_a_variable_name` (the error names both fields)
- [x] C1.4 `secrets_survive_a_daemon_restart` (a new key store rereads the same secrets)
- [x] C1.5 `the_list_of_secrets_carries_no_hidden_value`
- [x] C1.6 `reveal_is_refused_to_a_bearer_caller` (in `src/tests/vault_access.rs`)
- [x] C1.7 `no_log_line_or_audit_record_carries_a_secret_value` (in `src/tests/vault_access.rs`)

Red runs, one mutation each, with the vault, dispatch and wording tests run:

- `secrets.rs` new secret kind Text: fails only C1.1.
- `secrets.rs` keeps `EARLIER_VERSIONS + 2`: fails C1.2 (C1.4 failed in the same run once;
  three runs of C1.4 alone pass).
- `secrets.rs` ignores `check_variables`: fails only C1.3.
- `body.rs` `Field.values` not serialized: fails C1.4, and also C1.5, C1.7, the fixtures
  test and three format round-trip tests. No mutation of the secret code alone breaks only
  the reread; the persistence is the shared `capture::change` path.
- `verbs/secrets.rs` lists the hidden value: fails C1.5 and the fixtures test (both read the
  same list).
- `access.rs` lets a bearer reach `vault.reveal`: fails C1.6 and
  `a_bearer_caller_is_refused_every_vault_verb`, which covers every vault verb by design.
- `verbs/secrets.rs` logs the first field's value on save: fails only C1.7.
- `verbs/secrets.rs` `vault.field.remove` replies no list: fails only the fixtures test.
- `secrets.rs` lets the last field go: fails only `the_last_field_of_a_secret_is_not_removed`.

## Deviations from plan

Each path below is a consequence, with its cause:

- `crates/ralphy-daemon/src/vault/access.rs` — the five new verbs need their arms in
  `bearer_reaches` and `carries_password` (all operator-only; none carries a password).
- `crates/ralphy-daemon/src/vault/entries.rs` — `current_total` and `make_room` become
  `pub(crate)`, so the 20 MB rule and the dropping of the oldest earlier values stay one
  function each for entries and fields.
- `crates/ralphy-daemon/src/vault/verbs/entries.rs` — `body_refusal` becomes `pub(super)`,
  so the secret verbs refuse a missing or closed vault with the same failures.
- `crates/ralphy-daemon/src/dispatch/argv.rs` — the exhaustive match on `Verb` gets the five
  variants (no argv).
- `crates/ralphy-daemon/src/tests/vault_access.rs` — `every_vault_verb()` names the five
  verbs; C1.6 and C1.7 live here because they need its router, store and bearer helpers.
- `crates/ralphy-daemon/src/wording.rs` — six `DaemonFailure` variants: `VaultBadName`,
  `VaultBadVariable`, `VaultSameVariable`, `VaultNoSecret`, `VaultNoField`, `VaultLastField`.
- `assets/wording/daemon.json` — their entries; the note of `vault-is-full` also names values.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secrets.json` — shared reply.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.reveal.json` — shared reply.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secret.save.json` — shared reply.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secret.remove.json` — shared reply.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.field.remove.json` — shared reply.
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` — one test per fixture, for the
  ratchet `message_types_without_a_shared_reply_match_the_baseline` (stays at 78).
- `crates/xtask/tests/ui_contract/reply_fields.rs` — five `FLAT_REPLIES` rows that point at
  `vault/verbs/secrets.rs`.

## Decisions

- **The payload of `vault.secret.save`** is `{repo, checkout?, secret, fields: [{name, kind,
  env?, value?}]}`. A save adds or changes the named fields and keeps the others; a field
  without `value` keeps its current value, because the list never gives the ADE a hidden
  value to send back. Rejected: a save that replaces the whole field list — it cannot keep a
  hidden value the ADE does not have, and it makes `vault.field.remove` redundant.
- **A new secret** saved with no field gets the one hidden field `value`; saved with fields,
  it gets exactly those fields.
- **Variable names** compare without regard to case (Windows reads them that way), must be a
  letter or `_` then letters, digits or `_`, and an empty one means none.
- **`vault.reveal` is Observe** (a read) and so writes no audit record, by the parent ruling
  that reads are Observe.

## Surprises / notes

- `dispatch/verb.rs` is at 464 lines after this stage. The parent's split at `beda6a87`
  planned for the vault verbs; the four verbs of later phases still fit under 500.
- C1.7 sets the global logger: the vault verbs run on the blocking pool, where a
  thread-local logger sees nothing. Nextest runs each test in its own process; no other
  test of the crate sets the global logger.
- Noticed, not touched: `vault.reveal` and `vault.secret.save` carry a hidden value but are
  not held to the `secret_ok` rule that `vault.open` and `vault.create` follow
  (`vault/access.rs` `carries_password`). The failure text of that rule speaks of a
  password, so extending it is a wording and design choice for a later stage.
