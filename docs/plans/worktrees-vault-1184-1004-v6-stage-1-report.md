# Stage 1 — Files outside the checkout: absolute entries and their watch — Post-stage report

**Backlog items:** #1003
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v6.md

## Files changed
- `crates/ralphy-daemon/src/vault/capture/vault_file.rs` (new, split commit
  `refactor(daemon): split vault capture by the read and write of the vault file`): `BodyError`, `WRITES`,
  `read_open`, `change`, `write_whole`, `replace`, `still_holds`. `capture.rs` re-exports them at the old paths.
- `crates/ralphy-daemon/src/vault/outside.rs` (new): the outside-path rule `outside_path` (absolute, local, no control
  character, no `..`, no `.git` folder, not a vault file), `resolve` (canonical path without `\\?\`), `inside`
  (an outside path that leads into the checkout becomes a checkout path), `read`, `add` (anchor `absolute`),
  `keep_following` / `stop_following` / `follows` (this host's list), and `impl Capture`: `follow_outside`,
  `scan_outside`, `watch_outside`, `release_outside`, `hold_outside` — one watcher per outside folder, named
  `<key>\0outside\0<folder>`, each with its own nudge task.
- `crates/ralphy-daemon/src/vault/capture.rs`: `follow` also calls `follow_outside`; `read_file` split out of
  `read_entry`; `capture_read` split out of `capture_one`; `reported` holds the logging of a scan for both scans;
  `scan_nudged`; the `outside` field (`outside::Watches`); `keys`, `watchers`, `runtime` are `pub(super)`.
- `crates/ralphy-daemon/src/vault/keystore.rs`: `<id>.outside.json` (owner-only), `outside` / `set_outside`;
  `checkouts` reads only `<id>.json` (`is_record`).
- `crates/ralphy-daemon/src/vault/restore.rs`: `restore_outside` writes the entry's own absolute path only when this
  host's list names it (else `BadTarget`); `write_confirmed` holds the overwrite check and the owner-only write.
- `crates/ralphy-daemon/src/vault/verbs/entries.rs`: `entry_path` takes a checkout path or an outside path;
  `add` uses `file_to_add` and keeps the path on this host's list; `remove` takes it off; `ignore` takes checkout
  paths only (`raw_path` + `checkout_path`); `opens_as` is `pub(in crate::vault)`.
- `crates/ralphy-daemon/src/vault.rs`: `mod outside;`.
- `crates/ralphy-daemon/src/routes/ws_command/registry_verbs.rs`: `dir.list` replies `files` only when the payload's
  `files` is `true`; test `dir_list_lists_files_only_when_asked`.
- `crates/ralphy-daemon/src/vault/tests/outside.rs` (new): C1.1–C1.5 and the two tests of the ruling.
- `crates/ralphy-daemon/src/vault/tests.rs`: `mod outside;`.

## Gate results
- Proofs C1.1–C1.6 and the two ruling tests: pass (Windows, `cargo nextest run -p ralphy-daemon`).
- `cargo clippy -p ralphy-daemon --all-targets --locked -- -D warnings`: pass.
- `complexity --check --base main`: pass (`children` 8, `watch_outside` 7, `checkouts` 7).
- `oversized --check`: pass.
- `gate --fast` and the whole daemon suite: run by the verify script after the commit.

## Acceptance criteria audit
- [x] C1.1 `an_outside_file_is_added_with_its_absolute_path`: red when `outside::add` sets the anchor `checkout`.
- [x] C1.2 `a_change_to_an_outside_file_gives_a_version`: red when `follow_outside` watches no folder.
- [x] C1.3 `the_watch_on_an_outside_file_survives_a_daemon_restart`: red when `catch_up` follows only the checkout
  entries (only this test fails).
- [x] C1.4 `an_outside_entry_restores_to_its_path_owner_only`: red when `restore_outside` writes with
  `std::fs::write`.
- [x] C1.5 `adding_an_outside_file_is_refused_to_a_bearer_caller`: red when `bearer_reaches(AddOutside)` is `true`.
- [x] C1.6 `dir_list_lists_files_only_when_asked`: red when `files` is always replied.
- [x] Ruling: `an_outside_entry_of_another_host_is_not_read_or_restored_to_its_path`: red when `follows` ignores the
  list. A restore of that entry to a target inside the checkout still works.
- [x] Ruling: `an_outside_path_in_a_git_folder_or_to_a_vault_file_is_refused`: red without the `.git` check.
- No existing test failed under any of the eight mutations.

## Deviations from plan
Consequences outside the file list, one per line:
- `crates/ralphy-daemon/src/vault/capture/vault_file.rs` — created by the split of `capture.rs`.
- `crates/ralphy-daemon/src/vault/keystore.rs` — this host's list of outside paths (ruling; not in the verify list).
- `crates/ralphy-daemon/src/vault/restore.rs` — the restore of an outside entry to its own path (ruling; not in the
  verify list).
- `crates/ralphy-daemon/src/vault/capture/nudges.rs` — `nudged` takes the scan to run (`Scan`), so an outside folder
  nudge captures the outside files; it is visible to `vault::outside`.
- `crates/ralphy-daemon/src/vault/verbs/restore.rs` — the call site: no target and an `absolute` entry go to
  `restore_outside`; `target` returns `Option`.
- `crates/ralphy-daemon/src/vault/verbs.rs` — `VaultVerb::AddOutside`, `VaultVerb::of_command`, its `run` arm, and the
  re-export of `opens_as`.
- `crates/ralphy-daemon/src/vault/access.rs` — the `AddOutside` arms of the three exhaustive matches (operator only).
- `crates/ralphy-daemon/src/routes/ws_command/vault_verbs.rs` — the call site uses `VaultVerb::of_command`.
- `crates/ralphy-daemon/src/dir_list.rs` — `Listing.files` (`#[serde(skip)]`) filled by the same name rule as the
  folders (`children`), so one rule lists a folder.

## Decisions
- `vault.add` of an absolute path is its own access verb, `VaultVerb::AddOutside`, chosen from the payload by
  `VaultVerb::of_command`. Rejected: deciding it in the handler — the access rule is the one place a verb decides its
  callers, and V7 opens `Add` to the bearer while `AddOutside` stays the operator's.
- An outside entry keeps the canonical path without the Windows `\\?\` prefix. An absolute path that leads into the
  checkout is added as a checkout entry. Rejected: keeping the path as typed — two spellings of one file would be two
  entries, and a link could lead the read somewhere the rule refuses.
- `dir.list` files follow the folder name rule: a hidden file shows when the typed prefix starts with `.` or names it.
  Rejected: every file — a second rule for one listing.
- This host's list is `<store>/vaults/<id>.outside.json`, a JSON array of paths. `vault.remove` takes the path off.

## Surprises / notes
- No reply shape of a vault verb changed: `vault.list` does not say an entry's anchor. Stage 2 needs it to tell an
  outside entry from a checkout entry by the path alone (absolute), or a new field with its fixture.
- An outside entry that this host does not follow is listed, read with `vault.read`, and restorable to a target inside
  the checkout; capture and a restore to its own path skip it.
- The first verify run failed once in an existing test, `the_entry_verbs_reply_their_shared_fixtures`: `vault.add`
  replied `vault-step-failed` (a disk error reading or writing the vault file) under the load of the whole suite. Ten
  runs of the test alone and a whole `cargo nextest run -p ralphy-daemon --locked --no-fail-fast` (1551 passed)
  did not show it again. The likely cause is a Windows lock on the vault file during the rename, which this stage does
  not touch; the log is
  `docs/plans/logs/worktrees-vault-1184-1004-v6-stage-1-proofs-C1.1_C1.2_C1.3_C1.4_C1.5_C1.6-20261210-105534-192.log`.
- The second verify run failed once in another existing test, `restore_to_another_path_writes_there`, at
  `capture::change` in its scene setup: `writing ...\.ralphy.vault: Access denied (os error 5)`, the rename of
  `replace` over a vault file in a temp folder. Both failures came in the suite that the verify script runs right
  after `gate --fast`. Three more whole runs of `cargo nextest run -p ralphy-daemon --locked --no-fail-fast` at the
  stage commit passed (1551 each). The rename in `replace` (`vault/capture/vault_file.rs`, older than this stage) does
  not retry when Windows holds the target file open, for example during a virus scan of a new file.
