# Stage 1 — The core send over bytes and the peer routes for a main daemon — Post-stage report

**Backlog items:** #1379
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** peer-cloud-1378.md

## Files changed
- `crates/ralphy-daemon/src/vault/cloud.rs` — split first (commit `refactor(daemon): split vault/cloud.rs by
  responsibility`); then `send` builds on `send_bytes` and records through `state::record_sent` /
  `record_failed`; `note_problem` takes `(Problem, words)` (`problem_of` maps a `StorageError`), so a main
  daemon's result raises the same request; `sends_by_itself` (connected, or a failed `status`); `send_if_allowed`
  sends nothing without a connection of its own; `cloud_object` is `available` with a provider or a recorded
  send; `mod for_main` and its re-exports.
- `crates/ralphy-daemon/src/vault/cloud/state.rs` — new (split): `StateFile`, `VaultSpace`, `read_states`,
  `update`, `record`, `vault_space`, `set_vault_space`; then `sent_hash` (serde default, skipped when none),
  the constructors `VaultSpace::{pending, failed, picked}`, `hash_of`, `record_sent(store, checkout, id,
  version, at, hash)` and `record_failed`.
- `crates/ralphy-daemon/src/vault/cloud/version.rs` — new (split): `Label`, `without_credentials`,
  `send_version`, `key_host`, `random`; then `Label::new` and `send_bytes` (version + rotation, records
  nothing).
- `crates/ralphy-daemon/src/vault/cloud/version/tests.rs` — new: C1.1–C1.3.
- `crates/ralphy-daemon/src/vault/cloud/history.rs` — `after_send` cut into `rotate` (every send) and
  `note_conflict` (a local send); `pick` builds its `VaultSpace` with `VaultSpace::picked`.
- `crates/ralphy-daemon/src/vault/cloud/install.rs` — `record_version` removed; the install records through
  `state::record_sent` with `hash_of` the installed bytes.
- `crates/ralphy-daemon/src/vault/cloud/install/tests.rs` — C1.13.
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` — new: `vault_list` (registry walk: each project folder
  and its confined agent worktrees with a `.ralphy.vault`; size, SHA-256, state), `bytes_for_main` (switch,
  own connection, vault id, exclusion; base64), `record_result` (vault id must match; `record_sent` or
  `record_failed` and `note_problem`).
- `crates/ralphy-daemon/src/vault/cloud/for_main/tests.rs` — new: C1.5, C1.9, C1.10.
- `crates/ralphy-daemon/src/vault/cloud/schedule.rs` — only its test module line: the rule lives in
  `send_if_allowed`, which the scheduler calls.
- `crates/ralphy-daemon/src/vault/cloud/schedule/tests.rs` — new: C1.11.
- `crates/ralphy-daemon/src/vault.rs` — re-exports `bytes_for_main`, `record_result`, `sends_by_itself`,
  `vault_list`, `ListedState`, `NotRecorded`, `SendResult`, `Withheld`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` — `main_side_routes`: the three routes, the result
  with `RESULT_BODY_MAX_BYTES` (4 KiB).
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side.rs` — new: `MainSide`, `vaults_route`,
  `vault_route`, `result_route`; machine bearer only; failures are status codes only.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side/tests.rs` — new: C1.6, C1.7, C1.8 and the
  golden shapes test.
- `crates/ralphy-daemon/src/routes/api_telegram.rs` — `is_machine_bearer` is `pub(crate)`.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-main-{vaults,vault,result}.json` — new fixtures.
- `crates/ralphy-daemon/ui-tests/cloud-main-replies.test.mjs` — new: C1.12; imported in `ui-tests/index.mjs`.

## Gate results
- `cargo fmt -p ralphy-daemon`: applied (one long line in `main_side/tests.rs`).
- `cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings`: pass, after
  `record_sent` took a `Sent` (too many arguments), `from_a_daemon` became `is_from_a_daemon`, the version
  name check became one function, and the test hashes use `HEXLOWER`.
- `cargo run -q -p xtask -- complexity --check --base main`: pass (no function over 10, no exception).
- `cargo run -q -p xtask -- oversized --check`: pass.
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 1950 passed, 2 skipped, none on a retry.
- `node --test --test-reporter=spec crates/ralphy-daemon/ui-tests`: 2059 passed, 0 failed.
- The verify script (`gate --fast` + the crate suite) runs after the commit; its stamp is the record.

## Acceptance criteria audit
- [x] C1.1 — `a_send_of_given_bytes_writes_one_version_with_the_given_host_and_parent`: passed; seen red alone
- [x] C1.2 — `a_send_of_given_bytes_records_nothing_in_the_store`: passed; seen red alone
- [x] C1.3 — `a_send_of_given_bytes_keeps_the_newest_versions`: passed; seen red alone
- [x] C1.4 — `a_second_send_adds_a_version_and_keeps_one_meta_json (existing, unchanged)`: passed; existing test, no new red
- [x] C1.5 — `the_vault_list_names_each_vault_checkout_with_its_size_and_hash`: passed; seen red alone
- [x] C1.6 — `the_vault_bytes_are_refused_while_the_switch_is_off`: passed; seen red alone
- [x] C1.7 — `a_page_session_cannot_call_the_routes_for_a_main_daemon`: passed; seen red alone
- [x] C1.8 — `a_result_for_another_vault_id_records_nothing`: passed; seen red alone
- [x] C1.9 — `a_sent_result_shows_in_the_vault_state_of_the_peer`: passed; seen red alone
- [x] C1.10 — `a_quota_full_result_raises_the_quota_request_on_the_peer`: passed; seen red alone
- [x] C1.11 — `a_daemon_with_no_connection_sends_nothing_after_a_change`: passed; seen red alone
- [x] C1.12 — `the replies a main daemon reads from a peer keep their fields (UI suite)`: passed; seen red alone
- [x] C1.13 — `an_install_records_the_hash_of_the_installed_vault`: passed; seen red alone
- [x] shapes — `the_routes_for_a_main_daemon_reply_their_shapes (golden fixtures)`: passed; seen red alone

## Deviations from plan
- C1.6 and C1.8 are route tests in `main_side/tests.rs`, not in `for_main/tests.rs`: their claims are HTTP
  statuses (403, 409), which only the route answers. The proofs are the named tests, unchanged.
- `schedule.rs` changes only by its `mod tests;` line: the own-connection rule is in `send_if_allowed`
  (which the file list also names), the one function the scheduler calls.
- The local send also writes `sent_hash` (through `record_sent`), so every recorded send keeps its hash.

## Decisions
- **An excluded vault gives no bytes to a main daemon (403, as the switch off).** The exclusion is the
  operator's word that the sends after each change skip that vault; a main daemon's send is such a send.
  Rejected: giving the bytes — it would send a vault the peer operator excluded.
- **`own_connection` and the local scheduler use one rule, `sends_by_itself`:** connected, or `status`
  failed. Rejected: a failed `status` as "no connection" — the peer would still send by itself (its scheduler
  runs on `Err`) and the main daemon would send too, two heads from one change.
- **The result reply is `{"state": "sent"|"failed"}`**, the state the peer recorded (the door fixes the body,
  not the reply).
- **The list's `host` comes from the router's live identity**, falling back to `"host"` as
  `vault::host_name` does, so a test never reads the daemon identity in the home folder.

## Surprises / notes
- Stage 2: `ListedVault`, `VaultList`, `VaultBytes`, `SendResult` derive `Deserialize` too; `problem_of` in
  `cloud.rs` is private, widen it if the sender maps its `StorageError` to an `Outcome` there.
- `note_problem` now takes `Option<(Problem, String)>`.
- `state::record_sent(store, checkout, id, &Sent { version, at, hash })`: the plan's six arguments are
  one `Sent` value, because clippy denies more than five arguments. Stage 3 reads the same fields.
- `install::is_version_name` is the one rule for a version name; the install and a main daemon's
  result both use it.

## Noticed, not touched
- `"host"` is the fallback host name in `vault::host_name` (`vault/verbs.rs`) and in
  `NO_IDENTITY_HOST` (`routes/api_cloud_storage/main_side.rs`). It is one rule, but `verbs.rs` is
  outside this stage's files and `host_name` reads the identity in the home folder, so the route
  cannot call it in a test. One constant in `vault.rs`, used by both, would merge them.
