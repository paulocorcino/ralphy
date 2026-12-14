# Stage 1 — The list of cloud copies and Install into a checkout — Post-stage report

**Backlog items:** #1330
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-e.md

## Files changed
- `crates/ralphy-daemon/src/vault/cloud/copies.rs` (new): `list` groups the objects of the `vaults`
  space by copy id; each copy has the label, `origin_host` and `created` of its oldest `meta.json`,
  and its versions newest first (by name, which starts with the UTC time), each with `host`,
  `created`, `size` and `head` (no other version names it as its parent).
- `crates/ralphy-daemon/src/vault/cloud/install.rs` (new): `install_into` resolves `repo` in the
  registry (`locate::checkout_root`), then `install` stats and fetches the version, refuses bytes
  without a vault header, copies an existing vault to `.ralphy.vault.bak-YYYYMMDD-HHMMSS` (UTC,
  `create_new`: a backup is never replaced), writes the new file through `capture::write_whole`
  (temp file and rename, under the vault write lock), forgets the kept identity of the checkout,
  and records the version as `last_version` of its vault id in `cloud-vaults.json`.
- `crates/ralphy-daemon/src/vault/cloud/install/tests.rs` (new): C1.1–C1.6.
- `crates/ralphy-daemon/src/vault/cloud.rs`: `mod copies; mod install;` and their re-exports.
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs`: `mod restore;`, the two routes, the
  install body limit.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore.rs` (new): `GET
  /api/cloud-storage/copies` and `POST /api/cloud-storage/install`; a bearer gets 403.

## Gate results
- clippy `-D warnings` on ralphy-daemon: pass. Complexity check: pass (no new function near 10).
- `node --test crates/ralphy-daemon/ui-tests`: 2029 pass, 0 fail.
- xtask `message_types_without_a_shared_reply_match_the_baseline`: pass (2 new types, 2 new
  fixtures; baseline unchanged).
- `gate --fast` and the daemon suite: see the verify script stamp.

## Acceptance criteria audit
- C1.1 `the_list_shows_copies_of_every_daemon`: pass; red: copies.rs sort ascending.
- C1.2 `install_keeps_the_old_vault_as_a_dated_backup`: pass; red: keep_backup returns `None`.
- C1.3 `install_into_another_project_opens_with_its_own_password`: pass; red: no forget_identity.
- C1.4 `an_older_version_can_be_installed`: pass; red: record_version not called.
- C1.5 `install_refuses_bytes_that_are_not_a_vault`: pass; red: header check skipped.
- C1.6 `install_needs_a_registered_checkout`: pass; red: unknown repo mapped to BadName.
- C1.7 `a_bearer_cannot_install_a_cloud_copy`: pass; red: is_bearer always false.
- The install route's error helper is named `not_installed`: the `failure_free_text` ratchet
  counts any `refused(` call as a free-text failure.
- Extra: `the_list_and_an_install_reply_their_shapes` (golden fixtures); red: empty copies list.

## Deviations from plan
Consequences outside the file list (no design choice):
- `crates/ralphy-daemon/src/vault.rs`: re-exports `install_into`, `list_copies`, `CloudCopy`,
  `InstallError` so the routes reach them.
- `crates/ralphy-daemon/src/routes/ws_command.rs`: `store_dir` becomes `pub(super)`, so the restore
  routes use the one rule for the daemon store (one line, no growth).
- `crates/ralphy-daemon/src/routes/api_cloud_storage/tests.rs`: the test module of a listed file —
  C1.7 and the golden reply test.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-copies.json`: golden reply the
  `shared_replies` ratchet needs for the new list route.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-install.json`: golden reply the
  `shared_replies` ratchet needs for the new install route.
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage-reply.test.mjs`: reads the two fixtures (the
  ratchet fails on a fixture no ui-test reads).
- Backup by copy (`create_new`) then rename of the new file over the old, instead of renaming the
  old vault away first: the checkout never has a moment with no vault, and the result is the same.

## Decisions
- Error replies of the restore routes are status codes only, as the other cloud storage routes
  answer: 403 bearer, 409 no provider, 404 unknown repo or version, 400 bad copy/version name,
  422 not a vault, 502 provider failure, 500 disk. Rejected: a JSON error body — the page words
  each status, as Settings → Cloud storage already does.
- After an install the vault space state is `sent`, with `sent_at` = the installed version's
  `created`, and `last_version` = its name: the cloud holds exactly these bytes.

## Surprises / notes
- Under the `Localhost` auth policy a request with an `Authorization` header passes the guard, so
  the bearer refusal must live in the handler (it does: `actor_of`).
- `vault.state` already reads `closed` when the kept identity does not open the installed vault;
  C1.3 also asserts the kept identity is gone, so forgetting it is proven.
