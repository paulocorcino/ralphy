# Stage 3 — The port in the daemon config and the Send now verb — Post-stage report

**Backlog items:** #1326
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-a.md

## Files changed
- Split commits (no behavior change): `dispatch/verb.rs` → `dispatch/verb/class.rs` (`effect_class`,
  `takes_checkout_cwd`); `serve.rs` → `serve/listen.rs` (`serve_until_stopped`, `serve_listeners`, `stopped`,
  `SOCKETS_WAIT`); `routes.rs` → `routes/shared.rs` (`RouterShared`, re-exported from `routes`).
- `lib.rs`: `DaemonConfig.cloud_storage: Option<Arc<dyn CloudStorage>>`, `Default` `None`, passed by `run` to `serve`.
- `serve.rs`: `serve` takes the port and puts it in `RouterDependencies`; `routes.rs`: `RouterDependencies.cloud_storage`
  moves into `RouterShared.cloud_storage` (`routes/shared.rs`).
- `routes/ws_command.rs`: `CommandCtx.cloud_storage`; `routes/ws_command/vault_verbs.rs`: the local verb runs
  `vault::run_with_cloud` in `blocking_read` (spawn_blocking) with the port.
- `dispatch/verb.rs`: `Verb::VaultCloudSend` / `"vault.cloud.send"`; `class.rs`: Native.
- `vault.rs`: `mod cloud;`, re-exports `run_with_cloud`.
- `vault/cloud.rs` (new): `send(storage, checkout, store, host, now)`, `cloud_object`, the state file
  `cloud-vaults.json` (written whole with `write_owner_only`, read fail-open), `meta.json` create-when-missing,
  version key via `Key::version`, version meta `host` + `parent`. A version 1 vault is rewritten once through
  `capture::rewrite` to get its id.
- `vault/cloud/tests.rs` (new): C3.1–C3.6 over `InMemory` and an `Unreachable` test provider.
- `vault/verbs.rs`: `VaultVerb::CloudSend`, `run_with_cloud`, `cloud_send`, `host_name`; `run_at` answers
  CloudSend with no provider.
- `vault/access.rs`: CloudSend refused to a bearer and to an ungranted relay; carries no secret.
- `vault/format.rs`: the temporary `expect(dead_code)` on `vault_id` removed (now called).
- `Cargo.toml` / `Cargo.lock`: `ralphy-cloud-storage` path dependency.
- `tests/boot_secrets.rs`, `tests/serve_pidfile.rs`: `cloud_storage: None`.
- `ralphy-cli/src/daemon.rs`: `cloud_storage: None` with a comment that phase B wires Google Drive.

## Gate results
- Proofs C3.1–C3.6: pass (nextest). clippy `-D warnings` on daemon + cli: pass. fmt: pass. oversized: pass.
  complexity: pass. Full gate `--fast`: run by the verify script after the commit.

## Acceptance criteria audit
- C3.1 send_now_creates_a_version_and_meta_json — pass
- C3.2 a_second_send_adds_a_version_and_keeps_one_meta_json — pass
- C3.3 the_vault_state_shows_the_send — pass
- C3.4 a_failed_send_is_shown_as_failed — pass
- C3.5 a_bearer_cannot_send_a_vault — pass
- C3.6 without_a_provider_the_cloud_is_not_available — pass
Each seen red alone under one mutation (listed in the commit body).

## Decisions
- The reply of `vault.cloud.send` is `{"status":"ok","cloud":<the cloud object>}` also when the provider fails or no
  provider is set: the failure is in `cloud.state` `failed` with `cloud.error`. Rejected: a new catalog failure — it
  needs `assets/wording/daemon.json` and `wording.rs`, outside the file list. Disk and vault failures keep the
  existing vault refusals (`body_refusal`, `VaultStepFailed`).
- `cloud-vaults.json` records `pending` before the upload and `sent`/`failed` after, so a stopped send reads as
  `pending`.
- The host name is the daemon identity's name, else `host` (no OS host name crate added).

## Deviations from plan
Consequences outside the file list:
- `crates/ralphy-daemon/src/dispatch/verb/all.rs` — the new verb in the list of every verb
- `crates/ralphy-daemon/src/dispatch/argv.rs` — the new verb in the exhaustive argv match
- `crates/ralphy-daemon/src/dispatch/tests.rs` — the new verb in the registry round-trip test
- `crates/ralphy-daemon/src/tests/vault_access.rs` — the new verb in the list of vault verbs the test names
- `crates/ralphy-daemon/src/mux/kinds.rs` — the mux `Ctx` carries the port to `CommandCtx`
- `crates/ralphy-daemon/src/routes/presence.rs` — the page shared values carry the port to the mux `Ctx`
- `crates/ralphy-daemon/src/routes/api_command.rs` — `POST /api/command` builds `CommandCtx` with the port
- `crates/ralphy-daemon/src/mux/socket/tests.rs` — `cloud_storage: None` in a test constructor
- `crates/ralphy-daemon/src/mux/socket/read/tests.rs` — `cloud_storage: None` in a test constructor
- `crates/ralphy-daemon/src/routes/ws_command/tests.rs` — `cloud_storage: None` in a test constructor
- `crates/ralphy-daemon/src/routes/ws_command/quota_verbs/tests.rs` — `cloud_storage: None` in a test constructor
- `crates/ralphy-daemon/src/tests/agents_repos.rs` — `cloud_storage: None` in a test constructor
- `crates/ralphy-daemon/src/tests/repo_budget.rs` — `cloud_storage: None` in a test constructor
- `crates/ralphy-daemon/src/tests/setup_push.rs` — `cloud_storage: None` in a test constructor
- `crates/ralphy-daemon/src/vault/format.rs` — remove the temporary `expect(dead_code)` on `vault_id`, now called
- `crates/xtask/tests/ratchets/failure_cli_text_verbs.rs` — the ratchet reads `effect_class` from `dispatch/verb/class.rs` after the split
- `crates/ralphy-daemon/ui-tests/fixtures/vault.cloud.send.json` — the shared-reply ratchet: a new verb starts with its reply file
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` — a reply file must be read by a UI test (the orphan check)
- `crates/xtask/tests/ui_contract/reply_fields.rs` — `vault.cloud.send` is a flat reply whose `cloud` key `vault/verbs.rs` writes

## Surprises / notes
- `ui-tests` failed once in the gate on `wb-console-checkout.test.mjs` (a `/api/device/stall` call under load), a
  known load-flaky UI test; the stage changes no UI code and the step passed in the run before.
- The `cloud` object is encoded from a `Serialize` struct: the free-text ratchet counts a `"error":` key in a
  `json!` literal, and this `error` is the recorded state of a send, not a reply failure.
- Noticed, not touched: `routes/ws_command/vault_from_peer.rs` still calls `vault::run`, so a `vault.cloud.send`
  relayed (with a grant) to a peer answers `available: false`, and a relayed `vault.state` has no `cloud` object.
  A later stage should pass the peer daemon's port there.
- `meta.json` `remote` comes from `ralphy_git_read::origin_url`, as `registry.rs` already reads it.
