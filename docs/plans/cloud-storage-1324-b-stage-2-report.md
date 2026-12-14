# Stage 2 — The Google Drive adapter: Drive API v3 file verbs — Post-stage report

**Backlog items:** #1327
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-b.md

## Files changed
- `crates/ralphy-storage-gdrive/src/drive.rs` (new): `Session` with `create`, `list`, `get`, `stat`,
  `delete`; folders found per segment (`folders_for_read` reads every folder of a name,
  `folder_for_write` uses the oldest one or makes it); multipart upload up to 5 MB, resumable above;
  `appProperties` for `Meta`; `layout.json` before the first create (`ensure_layout`); `failure` maps
  401 → `NotConnected`, 404 → `NotFound`, reason `storageQuotaExceeded` → `QuotaFull`.
- `crates/ralphy-storage-gdrive/src/drive/query.rs` (new): `quoted`, `children`, `named` and `Kind`.
- `crates/ralphy-storage-gdrive/src/lib.rs`: the five file verbs call `with_drive`; the access token
  is held in memory (`access: Mutex<Option<Access>>`), from the grant or from a refresh;
  `with_drive` retries once with a new token when Drive answers 401; `disconnect` forgets it.
- `crates/ralphy-storage-gdrive/src/tests.rs`: the seven checks and the `Granting` wrapper for the
  contract run.
- `crates/ralphy-storage-gdrive/src/tests/fake.rs`: the fake reads methods, queries and byte bodies;
  `Answer::Raw` and `Answer::Endless`; switches for a full quota, a broken list and an endless download;
  a refresh grant is answered by default.

## Gate results
- `cargo nextest run -p ralphy-storage-gdrive --locked`: 15 passed.
- `cargo clippy -p ralphy-storage-gdrive --all-targets --locked -- -D warnings`: clean.
- `xtask oversized --check` and `xtask complexity --check --base main`: pass (`walk` scores 9).
- `gate --fast`: run by the verify script after the commit.

## Acceptance criteria audit
- [x] C2.1 `the_contract_holds_for_google_drive` — red: drop the sort in `Session::list`.
- [x] C2.2 `a_large_file_uses_the_resumable_upload` — red: `MULTIPART_MAX = usize::MAX`.
- [x] C2.3 `a_full_drive_is_quota_full` — red: match a wrong reason name in `failure`.
- [x] C2.4 `folders_are_made_once` — red: `folder_for_write` always makes the folder.
- [x] C2.5 `a_silent_server_is_unreachable` — red: `Session::expect` turns `Unreachable` into `BadAnswer`.
- [x] C2.6 `an_answer_of_the_wrong_shape_is_refused` — red: `#[serde(default)]` on `FileList::files`.
- [x] C2.7 `a_body_over_the_cap_is_refused` — red: `Session::expect` reads with `u64::MAX`.
Each mutation failed only its own test.

## Deviations from plan
- `crates/ralphy-storage-gdrive/src/http.rs` — consequence: `read_capped` (the cap is a parameter, so a
  test can lower it), `Reply::location` (the resumable session address), `agent_with(timeout)` (a test
  timeout of 300 ms), `BODY_CAP` made `pub(crate)`.
- `crates/ralphy-storage-gdrive/src/token.rs` — consequence (named by the parent): the in-memory
  `Access` type; `refresh` returns it.
- `crates/ralphy-storage-gdrive/src/tests/fake/drive.rs` — consequence of the size cap: the Drive
  endpoints of the fake; with them inside `fake.rs` the file had 500 lines.

## Decisions
- The contract runs through a test wrapper `Granting` whose `connect` runs the device flow to the end
  (`connect`, then `status` with a granted code). Rejected: making `GoogleDrive::connect` return
  `Connected` when a token file exists — that changes Stage 1's connect, which must always start a new
  code (a reconnect to another account).
- The access token lives 50 minutes in memory (Google gives one hour); a 401 drops it and the verb runs
  once more. Rejected: reading `expires_in` — `device.rs` would change for no gain.

## Surprises / notes
- `create` checks for an existing key before the upload; two daemons racing on one key could both write.
  Keys hold the time, the host and a random part (ADR-0103 D3), so this is accepted.
- Drive's `appProperties` is passed as `Meta` pairs; `Meta::new` checks them again on read, and a file
  whose pairs break the limits is `BadAnswer`.
