# Stage 4 — Restore into a peer checkout through the main daemon (daemon side) — Post-stage report

**Backlog items:** #1383
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** peer-cloud-1378.md

## Files changed
- `crates/ralphy-daemon/src/vault/cloud/install.rs` — `install` is now `version_bytes` (stat, get,
  header check) then `install_bytes(checkout, store, &GivenVersion { version, created, bytes }, now)`
  (version name check, header check, dated backup, replace, forget identity, `record_sent`).
- `crates/ralphy-daemon/src/vault/cloud/opened.rs` — `restore_entry` is now `entry_content` (the
  current version of an entry of an opened copy, as `EntryContent { path, content, executable }`,
  refused for an entry outside the checkout) then `write_entry(checkout, &entry, overwrite)`.
- `crates/ralphy-daemon/src/vault/access.rs` — `PeerWrite { Install { vault_there }, RestoreEntry }`
  and `peer_write_refusal(write, granted, secret_ok) -> Option<DaemonFailure>`, matched exhaustively.
- `crates/ralphy-daemon/src/vault.rs` — re-exports of the above, `Installed`, `ENTRY_LIMIT`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` — `POST /api/cloud-storage/main/install`
  and `/main/restore-entry` in `main_side_routes` with their body limits;
  `GET /api/cloud-storage/targets`; restore-entry gets `CloudShared`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_restore.rs` — new: the two peer handlers
  (machine bearer, base64 decode, grant check through `peer_write_refusal`, write).
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore.rs` — `daemon_id` on the install and
  restore-entry bodies; a peer id relays (after the bearer / secret check); the reply structs are
  shared with the peer routes (`InstallReply::of`, `RestoreEntryReply::of`, `Ask`).
- `crates/ralphy-daemon/src/routes/api_cloud_storage/restore_peer.rs` — new: the relay of an install
  (read the version, post base64 bytes with the kept grant, pass the status on), of an entry (content
  from the opened copy), and the target list.
- Tests: `main_restore/tests.rs` (C4.1–C4.6), `restore_peer/tests.rs` (C4.8–C4.12).
- UI tests: `ui-tests/cloud-main-restore-replies.test.mjs` (C4.7, and the fields of the targets
  fixture), imported in `ui-tests/index.mjs`; fixtures `api-cloud-storage-main-install`,
  `api-cloud-storage-main-restore-entry`, `api-cloud-storage-targets`. `api-cloud-storage-install`
  is unchanged (same reply).
- `crates/ralphy-daemon/src/peer/client.rs` — not changed: `post_json_with` already takes a timeout
  and headers, and a request body has no cap on the client side; only the reply is capped.

## Gate results
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 1986 passed, no retry needed.
- `cargo nextest run -p xtask --locked`: 298 passed (ratchets, `shared_replies` baseline unchanged).
- `node --test crates/ralphy-daemon/ui-tests`: 2062 passed.
- clippy (`-p ralphy-daemon --all-targets --all-features -D warnings`), `oversized --check`,
  `complexity --check --base main`: clean. The verify script runs the `gate --fast`.

## Acceptance criteria audit
- C4.1–C4.6, C4.8–C4.12: each test passes, and each was seen red alone under one mutation
  (listed in the commit body); every mutation failed exactly its one new test.
- C4.7: red by renaming `backup` in the install fixture.

## Decisions
- **The peer write routes do not check the cloud claim.** A restore is started by the operator of
  the main daemon, not by its sends, so any main daemon with the peer's token and (for a vault there
  or an entry) a grant may write. Rejected: requiring `main` as on the bytes route — the restore
  of a peer whose claim another main daemon holds would fail with no reason the operator can act on.
- **`executable` is an optional field of the restore-entry body** (serde default false). Rejected:
  leaving it out — an executable entry restored on a peer would lose its bit, unlike a local restore.
- **The peer's `/api/repos` gives the project list of the targets**; the peer's vault list gives its
  `host` and `own_connection`. Rejected: the vault list alone — it lists only checkouts that hold a
  vault, and a lost vault is the main case of an install. `label` is the `name` of the row, else
  `registry::project_name(id, path)`.
- **The access check runs before the bytes are checked**: a caller refused by the rule learns
  nothing about its bytes. C4.6 therefore uses a vault there with a grant.
- **The peer reads `vault_there` with `symlink_metadata`**, so a link named `.ralphy.vault` counts as
  a vault there and needs a grant.

## Deviations from plan
- `crates/ralphy-daemon/src/vault/cloud.rs` — consequence: the re-exports of `install_bytes`,
  `version_bytes`, `GivenVersion`, `Installed`, `write_entry`, `EntryContent` pass through it to
  `vault.rs`.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/main_side.rs` — consequence: `is_from_a_daemon`
  and `NO_IDENTITY_HOST` become `pub(super)`, so the peer write routes and the target list use the one
  machine-bearer rule and the one fallback host name.
- `crates/ralphy-daemon/src/peer/client.rs` — listed, not changed (see Files changed).
- The targets fixture is also read by `cloud-main-restore-replies.test.mjs` (a second test), because
  the `shared_replies` ratchet fails a fixture that no ui-test reads; Stage 5 reads it in
  `wb-cloud-restore.test.mjs` too.

## Surprises / notes
- For Stage 5: the target rows are `{daemon_id, host, repo, label}`; `repo` of a peer row is the
  peer's own slug (not `<peer id>/<slug>`), so the install and restore-entry bodies send it with
  `daemon_id`. A peer that did not answer, or answered 404, is left out of the targets.
- The relay sends the kept grant of the primary checkout (`checkout: ""`); with no kept grant, an
  install over a vault there or any entry answers 403 from the peer, passed on. The page should ask
  the operator to open the peer's vault first (that makes the grant).
- `api_cloud_storage.rs` is 470 lines; Stage 5 adds the peer rows and the space relay there, so it
  will likely need a split first.
- A vault that appears between the peer's `vault_there` check and the write is still backed up
  before it is replaced (the install keeps its dated backup), so no vault is lost in that window.

## Noticed, not touched
- `GET /api/cloud-storage/targets` asks each peer's `/api/repos`, which runs git in each project of
  the peer (up to 10 s on a WSL peer). The Restore dialog opens it once; no cache was added.
