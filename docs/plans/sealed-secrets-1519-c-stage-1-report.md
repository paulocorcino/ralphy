# Stage 1 — The Telegram bot token and the events tokens — Post-stage report

**Backlog items:** #1522
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-c.md

## Files changed
Two commits come before the stage commit; each is a split that changes no behavior:
`refactor(cli): split daemon.rs by the status report` (new `daemon/status.rs`) and
`refactor(daemon): split telegram_state.rs by the bot of the config` (new `telegram_state/bot.rs` and
`telegram_state/tests.rs`). `issues.rs` did not grow (493 to 487 lines), so it is not split.

The stage commit:
- `crates/ralphy-daemon/src/sealed/secret.rs`: `Secret::TelegramToken` (`telegram.token`) and
  `Secret::EventsTokens` (`events.tokens`), with their words and `again()`, how the operator gives each one again.
- `crates/ralphy-daemon/src/sealed/settings.rs` (new): `TokenInSettings`, a secret that an older version kept in a
  settings file: its secret, its file and the function that takes the value out of the text. `open` reads it, `save`
  writes or deletes both files under one store lock.
- `crates/ralphy-daemon/src/sealed/first.rs`: the old Telegram config is copied into the store first, then each value
  leaves its settings file (`move_value`), then its kind is sealed.
- `crates/ralphy-daemon/src/sealed/error.rs`, `advice.rs`, `kept.rs`: `Reason::LeftInSettings`, `Reason::Settings`.
- `crates/ralphy-daemon/src/sealed/leftover.rs`: also sweeps the leftovers of `telegram.toml` and `events.toml`.
- `crates/ralphy-daemon/src/sealed.rs`: `first_sealing(store, in_settings)`; `keep_standing` keeps a failure that the
  first sealing found, because the file of the secret alone does not show it.
- `crates/ralphy-telegram/src/config.rs`, `lib.rs`: `TelegramConfig::parse(text, token)` and `settings_text()`; no
  file is read. A parse error names a line and quotes nothing.
- `crates/ralphy-daemon/src/telegram_state/bot.rs`: `config_at(path, given)` opens the token, then parses.
  `telegram_state/store.rs` and `routes/api_telegram/bot.rs` save and remove through the pair.
- `crates/ralphy-cli/src/events/config.rs`: `load` joins the tokens, `save` writes both files, `sink_of(slug)` gives a
  run its URL and token, `shown(slug)` is what `config get` shows.
- `crates/ralphy-cli/src/run/lifecycle.rs`, `issues.rs`: use `sink_of`. A run warns with the reason; `issues --push`
  fails with it.
- `crates/ralphy-cli/src/telegram/config.rs`, `daemon.rs`: the CLI reader; the events step for the daemon.

## Gate results
See the stamp of `docs/plans/sealed-secrets-1519-c-verify-stage-1.py`. The final runs happen after this commit, so
their results are in the hand-back to the parent, not here.

## Acceptance criteria audit
- C1.1: `crates/ralphy-telegram/src` has no `std::fs` and no `File::open`.
- C1.2: `a_token_in_both_files_leaves_the_settings` (`sealed/first/tests/settings.rs`).
- C1.3: `a_closed_events_token_is_not_an_absent_sink` (`events/config.rs`): also `load`, `config get`, a repo with no
  URL, and the environment variable that wins.
- C1.4: `a_new_kind_is_sealed_in_a_sealed_store` (`sealed/first/tests/settings.rs`).
- C1.5: `the_events_file_keeps_its_urls_and_no_token` (`events/config.rs`).

## Decisions
- **A token in the settings of a sealed store is refused** (`LeftInSettings`), and so is one that differs from the
  value in its own file. Rejected: the sealed value wins with no word; it would lose a token that an older version
  wrote later.
- **A repo with no URL needs no token**, so a run there gives no warning when the tokens do not open.
- **`config get` shows the reason in the place of the token**, in the JSON too (`events.token` stays a string). The
  ADE never copies that value into its form.
- **`DaemonConfig` gets `tokens_in_settings`,** the list that the composition root gives. It is a public field.

## Deviations from plan
Files outside the list, each a consequence:
- `crates/ralphy-daemon/src/lib.rs`: `DaemonConfig` carries the list that the composition root gives.
- `crates/ralphy-daemon/src/serve.rs`: gives that list to `first_sealing`.
- `crates/ralphy-daemon/tests/boot_secrets.rs`: the new field of `DaemonConfig`.
- `crates/ralphy-daemon/tests/first_sealing.rs`: the same field.
- `crates/ralphy-daemon/tests/serve_pidfile.rs`: the same field.
- `crates/ralphy-daemon/src/attention/sealed/tests.rs`: the new argument of `first_sealing`.
- `crates/ralphy-daemon/src/tests/security_store.rs`: the same argument.
- `crates/ralphy-cli/src/config/view.rs`: it read an events store that does not open as "not set".
- `crates/ralphy-cli/src/config.rs`: the help of the `events.*` keys names both files.
- `docs/telegram.md`: where the token is.
- `docs/events.md`: the same.
- `docs/configuration.md`: the same.

Existing tests whose expectation changed, because the token left the settings file: `the_saved_config_is_owner_only`
and `the_saved_store_is_owner_only` now check both files; the counts and the settings text in `sealed/first/tests.rs`
follow the two new kinds and the new order.

## Surprises / notes
- The step that deletes the old Telegram config copied its plain token into `telegram.toml` after the kinds were
  sealed. It now runs first. While that copy fails and the store has no `telegram.toml`, the Telegram kind waits.
- The events store is `RALPHY_EVENTS_DIR` or `~/.ralphy`. When it is not the daemon's store, no daemon seals it and its
  token file stays plain and owner-only.
- No test covers that `ralphy daemon` passes the events step: the compiler asks for the field, not for its content.
- `changelog.d/1522.md` is in the file list of stage 3, so this stage adds none.

### Noticed, not touched
- `crates/ralphy-cli/src/telegram.rs`: `disable` and `setup --token` open the stored token first, so they fail while it
  does not open. The advice (delete the file first) works, and so does Settings.
- `OffReason::Unreadable` says "the Telegram settings file cannot be read" for a token that does not open too. A new
  word on the wire would not read in an older main daemon.
