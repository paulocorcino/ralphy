# Stage 3 — The composition root, the cloud storage routes and the peer relay — Post-stage report

**Backlog items:** #1327
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-b.md

## Files changed
- `crates/ralphy-daemon/src/routes/api_cloud_storage.rs` (new): `GET /api/cloud-storage[?local=1]`,
  `POST /api/cloud-storage/connect` and `/disconnect` (`{"daemon_id"?}`, body limit 256 bytes), each port call
  in `spawn_blocking`; `status_every(storage, every, shutdown)`, started with the router at 24 h.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/peer.rs` (new): `change_on` sends the change to the peer
  named by `daemon_id` (40 s timeout) and passes its connection on; unknown id is 404.
- `crates/ralphy-daemon/src/routes/api_cloud_storage/tests.rs` (new): C3.1, C3.2, C3.4, C3.5 over a test port.
- `crates/ralphy-daemon/tests/cloud_storage_peer.rs` (new): C3.3 with a fake peer.
- `crates/ralphy-daemon/src/routes.rs`: `mod api_cloud_storage;`, its `use`, and `.merge(cloud_storage_routes(shared))`.
- `crates/ralphy-cli/src/daemon/cloud.rs` (new): `storage(store)`; `None` when `Client::embedded()` is `None`.
- `crates/ralphy-cli/src/daemon.rs`: `mod cloud;` and `cloud_storage: cloud::storage(&store)`.
- `crates/ralphy-cli/Cargo.toml`, `Cargo.lock`: the edges to `ralphy-cloud-storage` and `ralphy-storage-gdrive`.
- `.github/workflows/release.yml`: the build step's `env` gets the two variables from `secrets`.
- `docs/BUILDING.md`: one paragraph on the two variables.

## Gate results
- `cargo clippy -p ralphy-daemon -p ralphy-cli --all-targets -D warnings`: pass.
- `cargo nextest run -p ralphy-daemon -p ralphy-cli --locked`: 2860 passed.
- `xtask oversized --check`, `xtask complexity --check --base main`: pass.

## Acceptance criteria audit
- C3.1 `without_a_provider_cloud_storage_says_so`: pass.
- C3.2 `connect_then_state_gives_the_account`: pass.
- C3.3 `a_peer_connect_runs_on_the_peer`: pass.
- C3.4 `cloud_storage_routes_need_a_login`: pass.
- C3.5 `the_daily_task_keeps_the_token_fresh`: pass.
- C3.6 grep on `release.yml`: present.
- C3.7 `core_and_adapters_keep_their_dependency_edges`: pass.

## Deviations from plan
- Consequences of the gate's reply-contract ratchet (`shared_replies`: a new route starts with a shared reply),
  added by the parent after the stage agent stalled:
  - `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage.json` — golden reply of the route test
  - `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-connect.json` — golden reply of the route test
  - `crates/ralphy-daemon/ui-tests/fixtures/api-cloud-storage-disconnect.json` — golden reply of the route test
  - `crates/ralphy-daemon/ui-tests/wb-cloud-storage-reply.test.mjs` — the page-side test that reads them
  - `crates/ralphy-daemon/ui-tests/index.mjs` — imports that test

## Decisions
- The `provider` field is the literal `"google-drive"` whenever the daemon has a port: the port has no name
  method, and one build carries one adapter. Rejected: a `name()` on the `CloudStorage` trait — a change to
  the leaf crate's port that no stage of this phase lists.
- A failed `status` on `GET` shows `disconnected` and is logged; a failed connect or disconnect is a bare 502
  (the cause is logged); a build with no provider answers a bare 409; an unknown peer id a bare 404. Bare
  statuses, because the ratchet `failure_free_text_matches_the_baseline` forbids new free error text in a
  reply, and a catalog failure (`assets/wording/daemon.json`) is outside this stage's file list. Stage 4
  words each status on the page.
- `expires_at` is an RFC 3339 string (the workspace `jiff` has no `serde` feature).

## Surprises / notes
- A test router built over the relative path `does-not-exist` writes `daemon-audit.jsonl` into the crate
  folder; the route tests build over a temp dir instead.
