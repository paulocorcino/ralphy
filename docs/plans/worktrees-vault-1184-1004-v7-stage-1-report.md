# Stage 1 — The daemon side of the vault CLI and the record of uses — Post-stage report

**Backlog items:** #1045
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v7.md

## Files changed

- `crates/ralphy-daemon/src/vault/access.rs` — the bearer scope: `list`, `show`, `env`, `set`, `add`
  reach a bearer; `vault.env` and `vault.set` are in `carries_hidden_value` (the parent ruling);
  every match stays exhaustive.
- `crates/ralphy-daemon/src/vault/verbs/cli.rs` — new: `require_open` (the closed vault gives
  `vault-closed-for-the-cli`), the bearer `vault.list` reply (entries with path and state; secrets
  with field names, kinds, variable names, `set`; no value), `vault.show`, `vault.env`, `vault.set`,
  the variable-name rule and the check for two fields with one variable name.
- `crates/ralphy-daemon/src/vault/verbs.rs` — the three `VaultVerb` variants and arms; the new
  `run_for_the_cli` locates the checkout by `cwd` and runs only the five CLI verbs.
- `crates/ralphy-daemon/src/vault/locate.rs` — `checkout_holding`: the deepest registered folder
  that holds the canonical `cwd`, or the agent worktree under `.ralphy/worktrees/<name>` (resolved
  and confined as `checkout_root` does); a new `LocateError::OutsideProjects`.
- `crates/ralphy-daemon/src/vault/uses.rs` — new: `Use`, `UseVerb`, `record` (append owner-only),
  `recent` (the last 50, newest first, read from the last 256 KiB).
- `crates/ralphy-daemon/src/vault.rs` — `mod uses;` and the re-export of `run_for_the_cli`.
- `crates/ralphy-daemon/src/dispatch/verb.rs` — `VaultShow` (Observe), `VaultEnv` and `VaultSet`
  (Native). 464 lines become 479.
- `crates/ralphy-daemon/src/dispatch/tests.rs` — the three rows and the verb count, 69 to 72.
- `crates/ralphy-daemon/src/vault/tests/cli.rs` — new: C1.1 to C1.8 and the fixture test.
- `crates/ralphy-daemon/src/vault/tests.rs` — `mod cli;`.
- `crates/ralphy-daemon/assets/ui/wb-vault-uses.ts` — new: the `wbVaultUses` component.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` — the record section, at the end of
  the body.
- `crates/ralphy-daemon/ui-tests/wb-vault-uses.test.mjs` — new: C1.9, the empty record, and the
  shared replies of `vault.show`, `vault.env`, `vault.set`.
- `crates/ralphy-daemon/ui-tests/index.mjs` — imports the new test file.

## Gate results

- Narrow proofs: `cargo nextest run -p ralphy-daemon --locked -E 'test(/vault/)'`: 73 of 73 pass.
  `node --test crates/ralphy-daemon/ui-tests`: 1835 pass, 0 fail.
  `cargo nextest run -p xtask --locked --no-fail-fast`: 297 of 297 pass.
- `gate --fast` and the full daemon suite: run by the verify script after the commit. Its stamp
  holds the result.

## Acceptance criteria audit

- C1.1 `a_bearer_caller_reaches_the_cli_verbs_only` — pass. See the Deviations section about
  `restore`.
- C1.2 `list_and_show_never_carry_a_hidden_value` — pass.
- C1.3 `env_names_follow_secret_underscore_field_in_upper_case` — pass.
- C1.4 `a_field_s_own_variable_name_wins` — pass.
- C1.5 `two_fields_with_one_variable_name_fail_naming_both` — pass.
- C1.6 `each_env_and_set_is_recorded_without_the_environment` — pass.
- C1.7 `a_folder_outside_every_checkout_is_refused` — pass.
- C1.8 `a_closed_vault_fails_every_cli_verb_with_the_open_it_message` — pass.
- C1.9 `the record of uses shows secret program time and origin` — pass.
- Each new test was seen red under its own mutation. The commit body has the `red:` lines.

## Decisions (doors found mid-stage)

- **The CLI's payloads** (Stage 2 sends these):
  - `vault.list {cwd}`
  - `vault.show {cwd, secret}`
  - `vault.env {cwd, secrets: [..], program, args?, origin?}`
  - `vault.set {cwd, secret, field, value, hidden?, program?, args?, origin?}`
  - `vault.add {cwd, path}`

  The `vault.env` reply is `{status, env: [{name, value, hidden}]}`. The CLI masks every value
  whose `hidden` is true. A field with no value gives no variable. The `vault.show` and
  `vault.set` reply is `{status, secret: {name, fields: [{name, kind, env, set, time, value,
  variable}]}}`, where a hidden field has `value: null`.
  Rejected: a map `{NAME: value}` plus a separate list of the hidden values. It names each value
  twice, and it cannot say which variable holds a hidden value.
- **A bearer is located only by `cwd`.** The `repo` of a bearer's payload is ignored, and a
  bearer payload without `cwd` is `vault-bad-options` (D12: the CLI cannot name another checkout).
  The branch is in `routes/ws_command/vault_verbs.rs`, after the access rule. The operator keeps
  `{repo, checkout?}`.
  Rejected: taking `repo` from a bearer when it is present. It lets a bearer name any checkout.
- **One record line per call.** `secret` holds the names of one `run` joined with `, `. This keeps
  the planned shape (`secret` is a string). The line is written before the reply of `vault.env`,
  so a use that cannot be recorded gets no value. For `vault.set` it is written after the change.
  For `set`, `program` and `args` are what the CLI sends (they may be empty); the modal then shows
  "Set from the command line".
  Rejected: one line per secret. It breaks "one record line per call" (C1.6).
- **The modal reads the record from the `vault.secrets` reply** (`uses`, the last 50, newest
  first), so the stage adds three verbs and not four.
  Rejected: a fourth verb `vault.uses`. It goes past the three verbs the plan names, and it adds
  a verb, a fixture and a scope row for a read that the operator-only `vault.secrets` can carry.
- **The variable-name rule uses ASCII.** A character that is not an ASCII letter or digit becomes
  `_`.
  Rejected: Unicode letters. A name such as `CAFÉ_X` is not a POSIX shell variable.
- **New failures:**
  - `vault-closed-for-the-cli`: cause "the vault of this checkout is not open on this computer",
    remedy "Open the vault in the workbench first."
  - `vault-folder-outside-projects`: cause "this folder is not in a project the daemon knows",
    remedy "Run the command in a folder of the project."

  `vault-same-variable` is reused for a clash across secrets, with the details `<secret>.<field>`.
  Its note now says so.

## Deviations from plan

- C1.1's table names `restore`, but this base has no restore verb: it is in the branch
  `feat/1000-vault-restore`, which is not merged into V4. The test checks the eight verbs that
  exist (5 CLI verbs answer; remove, reveal and open are refused). It also checks every other
  vault verb of the registry, so `restore` is covered when it merges. The test checks more than
  the plan asked for, not less.
- `crates/ralphy-daemon/src/routes/ws_command/vault_verbs.rs` — a call site: a bearer caller goes
  to `vault::run_for_the_cli` (by `cwd`).
- `crates/ralphy-daemon/src/dispatch/argv.rs` — an exhaustive match on `Verb` needs the three new
  variants (they compose no argv). To keep `spawn_argv` under clippy's 100 lines, two `None`
  arms of `planAgent` became one, and two `push` calls became one `extend`. Behavior is the same.
- `crates/ralphy-daemon/src/wording.rs` — the two new `DaemonFailure` variants.
- `assets/wording/daemon.json` — the catalog entries of the two failures and the wider note of
  `vault-same-variable`.
- `crates/ralphy-daemon/src/vault/keystore.rs` — `uses_path`: the record's file sits in the key
  store's layout, which owns the `vaults` folder and the vault id.
- `crates/ralphy-daemon/src/vault/verbs/secrets.rs` — `vault.secrets` carries `uses`;
  `field_view`, `text` and `secret_refusal` become `pub(super)` for `cli.rs`.
- `crates/ralphy-daemon/src/vault/tests/secrets.rs` — `secrets_survive_a_daemon_restart` compares
  the `secrets` of the two replies, because the list reply now has `uses` too.
- `crates/ralphy-daemon/src/tests/vault_access.rs` — `every_vault_verb()` names the new verbs.
  The bearer refusal test loops over the operator-only verbs. A new route test,
  `a_cli_verb_finds_its_checkout_by_its_folder_and_not_by_its_repo`, covers the bearer branch.
- `crates/ralphy-daemon/src/tests/shell_modules.rs` — `SHELL_FAMILY` lists `wb-vault-uses.ts`.
- `crates/ralphy-daemon/assets/ui/main.ts` — registers `wbVaultUses`.
- `crates/ralphy-daemon/ui-tests/harness.mjs` — `MODULE_COMPONENTS` lists `wbVaultUses`.
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` — the style of the record rows.
- `docs/DESIGN-SYSTEM.md` — the entry for the record of uses, `.vault-use-list`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.show.json` — the shared reply of the new verb.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.env.json` — the shared reply of the new verb.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.set.json` — the shared reply of the new verb.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secrets--uses.json` — the `vault.secrets` reply
  with one use. The UI test reads it.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.secrets.json` — now has `"uses": []`.
- `crates/xtask/tests/ui_contract/reply_fields.rs` — the `FLAT_REPLIES` rows of the three verbs.

## Surprises / notes

- `component()` in `wb-alpine.ts` adds a `uses` property to every component. So the component's
  list is named `records`, and its `x-for` variable is `record`.
- During one parallel run, `the_secret_verbs_reply_their_shared_fixtures` failed once with
  `vault-step-failed` ("reading or writing the vault"). It passed when run alone. The write of the
  vault file (`capture::replace`, a temp file and a rename) may be flaky on Windows when many tests
  run at once. This was noticed and not touched.
- For Stage 2: the CLI must send an absolute `cwd`. `origin` is free text: control characters are
  removed and it is cut to 200 characters. Without it, the record says `terminal`.
