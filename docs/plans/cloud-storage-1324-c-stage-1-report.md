# Stage 1 — The vault space switch, the exclusion and the send after each change — Post-stage report

**Backlog items:** #1328
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-c.md

## Files changed
- `crates/ralphy-daemon/src/vault/cloud.rs`: adds `vault_space` and `excluded` to `cloud-vaults.json` (serde defaults: off, empty). Every write is one locked read-modify-write (`update`). Adds `set_vault_space`, `vault_space`, `exclude`, `send_if_allowed` (the guards are read when the send runs), `file_vault_id`, and the failed sends kept in memory (`SendProblem`, `Problem`, `send_problems`, `note_problem`). The `cloud` object gains `vault_space` and `excluded`.
- `crates/ralphy-daemon/src/vault/cloud/schedule.rs` (new): `SEND_DELAY` = 60 s and a `Scheduler` with one timer per vault id. Each change restarts the timer, and a `sending` lock stops two sends from running at once. Also `start` and `changed`.
- `crates/ralphy-daemon/src/vault/cloud/tests.rs`: C1.1–C1.5 and C1.7, over a `Switchable` in-memory port with a 50 ms delay.
- `crates/ralphy-daemon/src/vault/capture/vault_file.rs`: `change` calls `cloud::schedule::changed` after it writes a new body.
- `crates/ralphy-daemon/src/serve.rs`: starts the sends beside `start_capture` when the build has a provider.
- `crates/ralphy-daemon/src/attention.rs`: adds the kinds `CloudSendFailed` and `CloudQuotaFull`, which cannot be dismissed. Adds `RunsRead.cloud` and its place in the chain of `list`.
- `crates/ralphy-daemon/src/attention/cloud.rs` (new): `located` finds the repo or checkout of each problem, and `request` builds the request with id `cloud:<vault id>`. A full quota gets the detail "the Google Drive is full".
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs`: adds `POST /api/cloud-storage/space {"vaults": bool}` (`deny_unknown_fields`, any other body is 400, same body limit). `GET` gains `vault_space` in `local`.
- `crates/ralphy-daemon/src/dispatch/verb.rs`, `dispatch/verb/class.rs`: adds `VaultCloudExclude` / `"vault.cloud.exclude"`, class Native.
- `crates/ralphy-daemon/src/vault/verbs.rs`: adds `VaultVerb::CloudExclude` and `cloud_exclude`. `host_name` becomes `pub(crate)`.
- `crates/ralphy-daemon/src/vault/access.rs`: refuses `CloudExclude` to a bearer and to an ungranted relay. It carries no secret.

## Gate results
- Stage proofs C1.1–C1.7: pass. C1.8 grep: present.
- `cargo nextest run -p ralphy-daemon --locked`: 1868/1869. The one failure was the known flake `api_repos_keeps_the_key_once_the_repo_has_a_remote`, which passes when run alone.
- `cargo nextest run -p xtask --locked`: 298/298. `node --test crates/ralphy-daemon/ui-tests`: 2029 pass, 0 fail.
- `xtask complexity --check --base main`: ok. `xtask oversized --check`: ok.

## Acceptance criteria audit
- [x] C1.1 no_vault_is_sent_while_the_space_is_off
- [x] C1.2 captures_within_the_delay_send_once
- [x] C1.3 an_excluded_vault_is_never_sent (the cloud copy and its meta.json stay)
- [x] C1.4 a_failed_send_raises_a_request_until_a_good_send
- [x] C1.5 a_full_quota_raises_its_own_request
- [x] C1.6 the_space_switch_takes_only_a_bool
- [x] C1.7 a_bearer_cannot_exclude_a_vault
- [x] C1.8 SEND_DELAY is 60 s

## Deviations from plan
Files outside the list (consequences):
- `crates/ralphy-daemon/src/vault.rs`: re-exports `start_cloud_sends`, `host_name`, `send_problems`, `set_vault_space`, `vault_space`, `Problem` and `SendProblem` for serve, the route and the attention tick.
- `crates/ralphy-daemon/src/attention/tick.rs`: `read_runs` fills `runs.cloud`. The repo-root lookup of `vault_checks` moved into `roots` / `place` so that `attention/cloud.rs` can use the same rule (one rule, one function). Behavior did not change.
- `crates/ralphy-daemon/src/attention/telegram.rs`: arms for the two new kinds in exhaustive matches. They are not sent.
- `crates/ralphy-daemon/src/dispatch/argv.rs`: an arm for the new verb (497 lines).
- `crates/ralphy-daemon/src/dispatch/verb/all.rs`: the new verb in `Verb::ALL`.
- `crates/ralphy-daemon/src/dispatch/tests.rs`: the registry count goes from 85 to 86, plus the new verb's class row.
- `crates/ralphy-daemon/src/tests/vault_access.rs`: the new verb's name, and the array length goes from 26 to 27.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/tests.rs`: C1.6, `vault_space` in the existing state asserts, and the new route in the login test.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage.json`: re-goldened with `vault_space`.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-space.json`: new golden of the new route (the `shared_replies` ratchet; `UNSHARED_BASELINE` stays at 77).
- `crates/ralphy-daemon/ui-tests/fixtures/vault.cloud.send.json`: the two new fields of the `cloud` object, hand-edited as before.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.cloud.exclude.json`: new, hand-written reply of the new verb (the `shared_replies` ratchet).
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage-reply.test.mjs`: reads the new route fixture and `vault_space`.
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs`: reads the new verb fixture and the new fields.
- `crates/xtask/tests/ui_contract/reply_fields.rs`: `vault.cloud.exclude` added to `FLAT_REPLIES`.
- Not changed: `wording.rs` and `daemon.json`: attention details are not worded there.

## Decisions
- **The failed-send record is kept in memory** (`PROBLEMS`, by vault id), as `VaultFull` is kept in `capture/full.rs`. It is not written to `cloud-vaults.json`. Rejected: a persisted problem field, because it would add a new key to a persisted schema that no door covers. Result: after a daemon restart, a request disappears until the next send fails again. `state: failed` in the file still shows in `vault.state`.
- **Send now (`vault.cloud.send`) does not check the switch or the exclusion.** It is an explicit operator action. Only the automatic send checks them. A manual send still raises or clears the two requests.
- **The scheduler never reads `pending`.** It decides only from the switch, the exclusion and its own timer, so a `pending` left behind by a dead daemon does not block anything.
- **The host name is read once, when the scheduler starts** (`vault::host_name`), not at each send.
- **Only `capture::change` (a body that really changed) restarts the timer.** `rewrite` (giving a v1 vault its id) and `write_whole` do not, so a send never schedules itself.

## Surprises / notes
- The first `gate --fast` run flagged `wildcard_enum_match_arm` in `cloud.rs` and `verbs.rs`, and `assert_is_empty` in the tests. These were fixed before the commit was amended. The one `ui-tests` failure (`wb-viewer-scripts`, unrelated) was a load flake and passes when rerun.
- The first red check of C1.3 used `if false && …`. It printed no FAIL line, probably because that mutation did not build. A clean mutation (the guard removed) fails only that test.
- `POST /api/cloud-storage/space` is local to this daemon. It does not take a `daemon_id`, so it is not relayed to a peer. Stage 2 may need this when Settings lists peers.
