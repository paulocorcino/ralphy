# Stage 4 — Vault profiles, run with no --secret, --dry-run and --in — Post-stage report

**Backlog items:** #1410 (daemon, CLI), #1411 (`--dry-run`), #1413
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** vault-1405.md

## Files changed
- `crates/ralphy-daemon/src/vault/tests/cli.rs`, `tests/cli_env.rs` — split first (commit
  `49b2e2051`): the `vault.env` tests moved to `cli_env.rs`; the scene is `pub(super)`.
- `crates/ralphy-cli/tests/verbs/vault_cli.rs`, `vault_cli_run.rs`, `main.rs` — split first
  (commit `428942f3d`): the `run` tests moved to `vault_cli_run.rs`. Then
  `run_with_no_secret_is_refused` was removed (D11 drops the rule) and C4.13–C4.15 added.
- `crates/ralphy-daemon/src/vault/body.rs` — `Secret.profiles: Vec<String>`, serde default,
  skipped when empty.
- `crates/ralphy-daemon/src/vault/secrets.rs` — `DEV_PROFILE`, `is_profile`
  (`^[a-z0-9][a-z0-9_-]{0,31}$`), `check_profiles`, `set_profiles`,
  `SecretError::BadProfile`; `new_secret` has no profile.
- `crates/ralphy-daemon/src/vault/verbs/secrets.rs` — `vault.secret.save` takes optional
  `profiles` (checked before the body changes; absent keeps the secret's own); every listing
  replies `profiles`.
- `crates/ralphy-daemon/src/vault/verbs/cli.rs` — `vault.env`: `Choice` (profile, named
  secrets, `dry_run`; no flag = `dev`), the union in vault order with each secret once, the
  collision check before any record, the dry-run view `{name, secret}`; `use_of` records
  `profile`, and `in` + `cwd` when the payload has `in`.
- `crates/ralphy-daemon/src/vault/uses.rs` — `Use.profile`, `Use.in_folder` (JSON `in`),
  `Use.cwd`; all optional, serde default, skipped when absent.
- `crates/ralphy-daemon/src/vault/locate.rs` — `in_agent_worktree`.
- `crates/ralphy-daemon/src/vault/verbs.rs` — `cli_folder` (the `in` folder, else `cwd`; `in`
  from an agent worktree refused) and `locate_refusal`.
- `crates/ralphy-daemon/src/wording.rs`, `assets/wording/daemon.json` —
  `vault-bad-profile` (detail `profile`), `vault-in-from-worktree`; the note of
  `vault-folder-outside-projects` names `--in`.
- `crates/ralphy-daemon/src/vault/tests.rs` — `mod cli_env; mod cli_profiles;`, the fixture
  `Secret` literal gets `profiles`.
- `crates/ralphy-daemon/src/vault/tests/cli_profiles.rs` — new: C4.1, C4.3–C4.12.
- `crates/ralphy-daemon/src/vault/tests/conflict.rs` — the `Secret` literal gets `profiles`.
- `crates/ralphy-daemon/src/tests/vault_profiles_access.rs`, `src/tests.rs` — new: C4.2.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secrets.json` — `profiles: []`.
- `crates/ralphy-cli/src/vault.rs` — `--in` on `list`, `show`, `set`, `add` (and `run`);
  `VaultCommand::in_folder`.
- `crates/ralphy-cli/src/vault/run.rs` — `--profile`, optional `--secret`, `--dry-run`, `--in`;
  a warning when the vault gives no variable; the dry-run lines.
- `crates/ralphy-cli/src/vault/client.rs` — `Daemon::on_this_computer(in_folder)`; `in` (made
  absolute from the current folder) in each payload.
- `docs/vault.md` — profiles, the `run` forms, `--dry-run`, `--in`.
- `changelog.d/1410.md`, `changelog.d/1413.md` — new, `kind: internal`.

## Gate results
- Before the commit: `cargo nextest run -p ralphy-daemon --locked --retries 2` 2032 passed;
  `cargo nextest run -p ralphy-cli --locked --retries 2` 1014 passed; no test needed a retry.
- `node --test crates/ralphy-daemon/ui-tests` passed; `cargo fmt --check`, clippy on both
  crates, `xtask oversized --check`, `xtask complexity --check --base main` and
  `xtask changelog --check` passed.
- After the commit: the verify script runs `gate --fast` and the crate suites (its stamp).

## Acceptance criteria audit
Each proof passed by name in the crate suite runs. Red, one production mutation each:
- [x] C4.1 `body.rs` drop `skip_serializing_if` — fails only C4.1.
- [x] C4.2 `access.rs` bearer reaches `SecretSave` — fails C4.2 and the two existing access
  tests (`a_bearer_caller_is_refused_every_vault_verb_but_those_of_the_cli`,
  `a_bearer_caller_reaches_the_cli_verbs_only`): C4.2 pins existing behavior, as the plan says.
- [x] C4.3 `secrets.rs` `set_profiles` keeps the old profiles — fails only C4.3.
- [x] C4.4 `secrets.rs` profile rule takes upper case — fails only C4.4.
- [x] C4.5 `verbs/cli.rs` no flag gives every secret — fails only C4.5.
- [x] C4.6 `verbs/cli.rs` a named secret is pushed twice — fails only C4.6.
- [x] C4.7 `verbs/cli.rs` collision checked only on secrets in no profile — fails only C4.7.
- [x] C4.8 `verbs/cli.rs` `dry_run` ignored — fails only C4.8.
- [x] C4.9 `verbs/cli.rs` the use records no profile — fails only C4.9.
- [x] C4.10 `verbs.rs` `in` ignored — fails C4.10, and C4.9, C4.11, C4.12 (each uses `in`;
  no narrower mutation removes the reach and keeps them).
- [x] C4.11 `verbs.rs` the worktree refusal skipped — fails only C4.11.
- [x] C4.12 `verbs.rs` an `in` outside every project falls back to `cwd` — fails only C4.12.
- [x] C4.13 `run.rs` `--secret` required again — fails C4.13 and C4.15 (clap refuses both).
- [x] C4.14 `verbs/cli.rs` collision check off — fails only C4.14 in the CLI suite.
- [x] C4.15 `run.rs` `--dry-run` ignored — fails only C4.15.
- [x] `run_with_no_secret_is_refused` removed: D11 drops the rule.

## Deviations from plan
- Consequences outside the file list (no design choice): every secret listing replies
  `profiles` now, so the shared fixtures of the same listing get `"profiles": []`:
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secrets--uses.json` — `profiles: []`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secret.save.json` — `profiles: []`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.field.remove.json` — `profiles: []`.
- `crates/ralphy-daemon/src/vault/tests/password.rs` is in the file list but needed no
  change: its `Secret` literal already ends with `..Default::default()`.
- `replaces` is computed by the CLI, not replied by the daemon: the daemon runs in another
  process with another environment, so only the CLI knows whether a variable is already set.
  The dry-run reply of `vault.env` is `{name, secret}` per variable.

## Decisions
- **The record of use keeps `cwd` too.** The one-way door lists `profile` and `in`; C4.9 asks
  the record to carry both folders, so `Use` also gains `cwd: Option<String>` (serde default,
  skipped when absent). `in` and `cwd` are written only for a use with `--in`; a use without
  it writes neither, so earlier lines and the existing fixtures keep their shape. Rejected:
  writing `cwd` on every use — it adds a folder to every line with no question it answers.
- **A valid profile that no secret is in gives no variable**, it is not refused: a profile
  exists while a secret is in it, and `dev` always exists. `run` warns on stderr when the vault
  gives no variable, and `--dry-run` prints "The vault gives no variable."
- **`vault-bad-profile`** covers both a save and a `vault.env` with a name outside the rule.

## Surprises / notes
- Stage 6 (`vault shell`): `RunArgs` holds `--profile`, `--secret`, `--in` and `--dry-run`;
  the plan's shared choice struct can be cut from it. `vault.env` reads `profile`, `secrets`,
  `dry_run` and `in` from the payload; `shell` is not read yet.
- Stage 7 (ADE): every secret listing now carries `profiles` (an empty list for none); the
  dry-run reply of `vault.env` is `{name, secret}` with no `replaces`.
- `vault list` of the CLI does not print profiles yet; nothing asked for it.
