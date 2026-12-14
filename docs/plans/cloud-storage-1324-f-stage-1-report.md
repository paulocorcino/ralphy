# Stage 1 — Open a cloud copy read-only and delete a cloud copy — Post-stage report

**Backlog items:** #1331
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-f.md

## Files changed

- `crates/ralphy-daemon/src/vault/cloud/opened.rs` (new): `OPENED_FOR` (15 minutes),
  `OpenedCopies` (in memory, keyed `<copy>/<version>`, pruned on each use), `open`,
  `restore_entry`, `forget_copy`, `CopyError`, `OpenedEntry`, `EntryRestored`, `checkout_of`.
- `crates/ralphy-daemon/src/vault/cloud/opened/tests.rs` (new): C1.1–C1.4.
- `crates/ralphy-daemon/src/vault/cloud.rs`: `delete_copy`, `mod opened`, re-exports.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore.rs`: `open_route`,
  `restore_entry_route`, `delete_route`, bodies, replies, `copy_not_done` (status by error),
  `COPY_BODY_MAX_BYTES` (8 KiB); `RestorePaths` carries the `OpenedCopies`.
- `crates/ralphy-daemon/src/vault/restore.rs`: not changed. `restore::restore` already takes
  the content as bytes, not from the checkout's vault.

## Gate results

- `cargo run -q -p xtask -- gate --fast`: first run red (clippy: a wildcard arm, too many
  arguments, two test lints; ratchet `failure_free_text` counted a function named `refused(`).
  All fixed; the failed steps re-run green alone (clippy workspace, lint-added, xtask suite).
- `cargo nextest run -p ralphy-daemon --locked`: 1878 passed, 2 skipped.

## Acceptance criteria audit

- C1.1 `an_opened_copy_writes_nothing`: pass.
- C1.2 `a_wrong_password_opens_no_copy`: pass.
- C1.3 `an_entry_of_an_opened_copy_lands_in_the_chosen_checkout`: pass.
- C1.4 `an_opened_copy_is_forgotten_after_15_minutes`: pass.
- C1.5 `delete_removes_only_that_cloud_copy`: pass.
- C1.6 `a_deleted_copy_is_not_found`: pass.
- C1.7 `a_bearer_cannot_open_or_delete_a_cloud_copy`: pass.
- Each test seen red alone under one mutation (see the commit body).

## Deviations from plan

Consequences outside the file list:

- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs`: registers the three routes, with
  the body limit, and makes the one `OpenedCopies` of the router.
- `crates/ralphy-daemon/src/vault.rs`: re-exports the new items.
- `crates/ralphy-daemon/src/vault/cloud/install.rs`: the name rule became
  `is_plain_name` and `version_key` became `pub(super)`, so open and delete use the one rule;
  the registry lookup became `registered_checkout`, shared with restore-entry.
- `crates/ralphy-daemon/src/vault/cloud/tests.rs`: the test module of `cloud.rs`, C1.5 and C1.6.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/tests.rs`: C1.7 and the golden replies
  test `open_restore_entry_and_delete_reply_their_shapes`; `restore_scene` now adds a `.env`
  entry to the vault.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-open.json`: the shared reply of
  open (the `shared_replies` ratchet).
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-restore-entry.json`: the shared
  reply of restore-entry.
- `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-delete.json`: the shared reply of
  delete.
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage-reply.test.mjs`: reads the three fixtures, as
  the ratchet needs a reader for each.

## Decisions

- Reply shapes: open → `{"entries":[{"path","state","last","size"}]}`; restore-entry →
  `{"restored", "ask": null|"overwrite", "target"}`, with an optional body field
  `overwrite` (default false), as `vault.restore` asks before an overwrite; delete →
  `{"deleted": <objects>}`.
- Status codes: 403 bearer or plain http that is not loopback (open, restore-entry), 409 no
  provider, 400 bad name or an entry that cannot go to the checkout, 401 wrong password,
  404 unknown copy, version, entry, project or a copy no longer open, 422 not a vault,
  502 provider, 500 disk.
- An entry anchored outside a checkout (an absolute path of the sending host) is refused (400),
  never written.
- Delete also forgets the opened versions of that copy.

## Surprises / notes

- "Forgotten when the Restore list closes" has no route in this stage's three; the copy is
  forgotten by the 15-minute rule. Stage 2 may need a close call or can rely on the expiry.
