# Stage 2 — The daemon keeps the vault it last wrote, keeps the vault out of git, and gives one vault per repo — Post-stage report

**Backlog items:** #1406 (daemon), #1407 (daemon), #1408 (daemon: `tracked`, docs)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** vault-1405.md

## Files changed
- `crates/ralphy-daemon/src/vault/keystore.rs` — `last_path` (`<id>.last.ralphy.vault`), `keep_last`
  (owner-only through `owner_only::write_owner_only`), `forget_last`.
- `crates/ralphy-daemon/src/vault/capture/vault_file.rs` — `BodyError::Changed` and `BodyError::Gone`;
  `checked` compares the root file with the kept copy (equal: go on; differ: `Changed`; root gone and
  copy kept: `Gone`; no copy: adopt it), one `info` line per detection with the vault id. Every
  write (`change`, `rewrite`, `write_whole`, `write_first`, new `write_over`) refreshes the kept copy
  under the `WRITES` lock; `read_open` and the new `read_checked` take the lock too, so a reader never
  sees the root file and its copy half written. New `keep_root` and `put_back` for the pick.
- `crates/ralphy-daemon/src/vault/capture.rs` — the capture treats `Changed` and `Gone` as "write
  nothing"; the new functions are re-exported; `replace` is re-exported for the tests only.
- `crates/ralphy-daemon/src/vault/changed.rs` (new) — `KeptSide` (`disk`, `saved`), `sides` (time
  of each side, entry and secret counts when the identity opens it), `pick`.
- `crates/ralphy-daemon/src/vault/exclude.rs` (new) — `keep_out_of_git`: `/.ralphy.vault` in
  `<common git dir>/info/exclude` once, unless `is_ignored`; `append_line` moved here from
  `verbs/open.rs`.
- `crates/ralphy-daemon/src/vault.rs` — `mod changed`, `mod exclude`.
- `crates/ralphy-daemon/src/vault/verbs/open.rs` — `vault.state` answers `changed` and `gone`, and
  `tracked` (left out and logged at debug when git cannot say); create writes through
  `capture::write_first` (kept copy), refuses a `gone` vault with `vault-changed`, and create and
  open add the exclude line.
- `crates/ralphy-daemon/src/vault/verbs/conflict.rs` — `vault.sides` answers the `disk`/`saved`
  sides when the vault changed or is gone; `vault.pick` takes `disk`/`saved` (to `changed.rs`) beside
  `ours`/`theirs` (D16, refused with `vault-changed` while the vault changed); any other side is
  `vault-bad-options`.
- `crates/ralphy-daemon/src/vault/verbs/entries.rs` — `Changed`/`Gone` map to `vault-changed`; the
  `vault-ignored` warning is gone (see Decisions); `append_line` comes from `exclude.rs`.
- `crates/ralphy-daemon/src/vault/conflict.rs` — `write_whole` gets the key store.
- `crates/ralphy-daemon/src/vault/locate.rs` — D2a: `checkout_holding` answers the canonical
  registered checkout for a folder in one of its agent worktrees; `checkout_root` still checks the
  named worktree but answers the registered folder.
- `crates/ralphy-daemon/src/vault/cloud.rs` — `vault_with_id` reads through `read_checked`, so a
  changed or gone vault is not sent until the pick.
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` — `Gone` is `Withheld::NoVault`, `Changed` is
  `Withheld::NoVaultId` (409: cannot send now).
- `crates/ralphy-daemon/src/vault/cloud/install.rs` — every write goes through the kept-copy writes
  (`write_first`, `write_whole`, `write_over`).
- `crates/ralphy-daemon/src/wording.rs`, `assets/wording/daemon.json` — `DaemonFailure::VaultChanged`
  (`vault-changed`): "the vault file changed outside Ralphy. Pick the one to keep."
- Tests: `vault/tests.rs` (`mod changed; mod out_of_git;`), `vault/tests/changed.rs` (C2.4–C2.11),
  `vault/tests/out_of_git.rs` (C2.1, C2.2, C2.12), `vault/tests/locate.rs` (C2.3),
  `vault/tests/conflict.rs` (C2.13: the helper tracks the vault with `git add -f` and picks `disk`
  after the branch switch), `vault/tests/keystore.rs` (git repo for the two `vault.state` fixtures; the
  store keeps exactly one copy of the vault, and it holds no password).
- Fixtures: `vault.state.json`, `vault.state--none.json` (with `tracked`); new
  `vault.state--changed.json`, `vault.state--gone.json`, `vault.sides--changed.json`.
- `docs/vault.md`, ADR-0092 D2d text, `changelog.d/1406.md`, `changelog.d/1407.md`.

## Gate results
- Before the commit: `cargo nextest run -p ralphy-daemon --locked --retries 2` 2020 passed, 2 skipped,
  no test passed only on a retry; `cargo nextest run -p xtask --locked` 298 passed;
  `node --test crates/ralphy-daemon/ui-tests` passed.
- `gate --fast` before the commit: every row `ok` but `lint-added` (six `clippy::indexing_slicing`
  sites on `serde_json::Value` indexing in new lines); fixed with `serde_json::Map`, then
  `docs/lint/gate.py added --base main` reported 0 sites. The verify script runs the gate again
  after the commit.
- `xtask oversized --check` and `xtask complexity --check --base main` pass.

## Acceptance criteria audit
- [x] C2.1 `creating_a_vault_adds_the_exclude_line_once`
- [x] C2.2 `a_vault_verb_from_an_agent_worktree_uses_the_vault_of_its_registered_checkout`
- [x] C2.3 `a_folder_inside_an_agent_worktree_belongs_to_its_registered_checkout`
- [x] C2.4 `each_write_keeps_a_copy_of_the_vault_in_the_store`
- [x] C2.5 `a_vault_replaced_from_outside_is_not_written_until_the_operator_picks`
- [x] C2.6 `picking_the_file_on_disk_keeps_it_and_refreshes_the_kept_copy`
- [x] C2.7 `picking_the_saved_copy_puts_it_back_at_the_root`
- [x] C2.8 `a_deleted_vault_is_restored_from_the_kept_copy`
- [x] C2.9 `a_capture_after_an_outside_change_does_not_overwrite_the_file`
- [x] C2.10 `the_sides_of_a_changed_vault_show_counts_only_when_the_file_opens`
- [x] C2.11 `a_vault_from_before_the_kept_copy_is_adopted_without_a_question`
- [x] C2.12 `the_state_of_a_vault_says_whether_git_tracks_it`
- [x] C2.13 `picking_a_side_writes_it_and_recaptures_changed_files`
- Red runs: every new test failed before the change; one mutation per test is in the commit body.
  C2.3 and C2.2 both reach `checkout_holding`; the disk-pick mutation of C2.6 also fails the D16 and
  peer cloud tests whose helpers pick `disk`; the kept-copy check mutation of C2.9 also fails C2.5.
- Manual verification, run as a throwaway test on a scratch repo with a temp store (not committed):
  `git switch` to a commit that tracks an older vault made `vault.state` `changed`; the switch back
  deleted the file and made it `gone`.

## Decisions
- **The `vault-ignored` warning is no longer sent.** Literal shape: `vault.state` answers
  `"warnings": []`, and `vault.list` sends only the `tracked` warnings of entries. Rejected: keep it.
  Under the new D2 every vault in a git repo is ignored through `info/exclude`, so the warning would
  show on every vault and say the opposite of the rule. The ADE still knows the kind (Stage 5 may
  remove the case).
- **`vault.sides` of a changed vault** answers `{"conflict": true, "sides": [{"side": "disk" |
  "saved", "modified": RFC 3339 | null, "opens": bool, "entries"?: number, "secrets"?: number}]}`;
  `entries` and `secrets` are counts and are left out when the side does not open. Rejected: the
  lists of paths and names that the D16 sides carry: the brief asks for counts, and a count names
  nothing of the vault.
- **`vault.pick` `disk` on a `gone` vault deletes the kept copy** (the operator accepts the
  deletion; the state becomes `none`). `vault.create` on a `gone` vault is refused with
  `vault-changed`. Rejected: create over a gone vault: it would write over the only copy without a
  question.
- **`disk` and `saved` are accepted in every state**: a pick of the side already at the root rewrites
  the same bytes (Swept: idempotency).

## Deviations from plan
- `crates/ralphy-daemon/src/peer/cloud_sender/tests.rs` — consequence: its `change_vault` helper
  wrote the vault file from outside the daemon, which D2c now refuses to send; it now picks `disk`
  after the write, as the operator would. The file was at 500 lines; one `if/else` became
  `bool::then` to stay at the limit.
- `crates/ralphy-daemon/src/peer/cloud_sender/pending_tests.rs` — consequence: holds the
  `keep_the_disk` helper, and its test deletes the vault file and then picks `disk`, so the new
  vault is not refused as `gone`.
- `crates/ralphy-daemon/src/vault/tests/capture.rs` — consequence of the `vault-ignored` decision:
  `an_ignored_vault_file_warns` became `an_ignored_vault_file_gives_no_warning`.
- `crates/ralphy-daemon/ui-tests/wb-vault-replies.test.mjs` — consequence: the ratchet
  `message_types_without_a_shared_reply_match_the_baseline` fails while no UI test reads a fixture;
  two reply-shape tests read the three new fixtures.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` is not changed: the pin hashes the TypeScript page
  types, and this stage changes none (`wb-vault-store.ts` is Stage 5's). Stage 5 moves the hash when
  it adds `changed`, `gone` and `tracked` to the page types.
- `append_line` lives in `vault/exclude.rs`, not `verbs/entries.rs`: `exclude.rs` cannot reach a
  child of `verbs` without a re-export in `vault/verbs.rs`, which this stage does not edit.

## Surprises / notes
- The guard hook refuses a Bash command whose text holds the word "worktree" together with a path
  write (a `printf` into `changelog.d/`); the editor tool wrote the fragments.
- For Stage 5: the page type `VaultState` in `wb-vault-store.ts` knows neither `changed` nor
  `gone`, so the ADE reads such a reply as no state until Stage 5; the `vault-ignored` case of
  `wb-vault-entries.ts` no longer comes from the daemon. A `vault.pick` of `disk` or `saved`
  answers `{status, picked, state}` with the state after the pick.

## Noticed, not touched
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs` (`listed` and the worktree rows above it)
  still lists a `.ralphy.vault` found in an agent worktree as a vault of that worktree for the
  cloud list. Under D2a that file is an ordinary file; the list could skip worktrees.
