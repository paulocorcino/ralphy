# Stage 3 — The registrar sets the project identity instead of moving the entry — Post-stage report

**Backlog items:** #1169
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-a.md

**Status: STOP, not committed.** C3.8 cannot pass with in-scope files (see Deviations).

## Files changed
- `crates/ralphy-cli/src/daemon/register.rs` — `register_or_migrate` finds the entry by path
  (`kept_key`), keeps its key, applies the forge-wins / hash-never-displaces-forge rule to the
  project identity, writes `project` only when it differs from the key, refuses a second clone by
  project identity (`same_project_elsewhere`, `key_for_new_path`), drops duplicate entries of the
  path (`drop_duplicates`). No `RegistryStore::rekey`, no `former_slugs` write. `Registration`
  gains `project`; `migrate_side_stores(&Registration)` moves ledger + events sink from
  `migrated_from` (former identities) to `project`. `add_and_report` / `register_repo` no longer
  read `former_slugs`.
- `crates/ralphy-cli/src/daemon/register/tests.rs` — new: the tests moved out (rustfmt put the
  file at 514 lines); rewritten tests + C3.1–C3.6.
- `crates/ralphy-daemon/src/bin/command_test_child.rs` — `RALPHY_TEST_REGISTRY_REKEY` is now
  `<file>|<key>|<project>` and inserts `project = "..."` under `[repos.<key>]`.
- `crates/ralphy-daemon/tests/repos_rekey.rs` — test renamed to
  `api_repos_keeps_the_key_once_the_repo_has_a_remote`; expects slug `path-abc` + project `o/r`.
- `changelog.d/1169.md` — `kind: fix`.
- `crates/ralphy-cli/src/daemon.rs` — not changed: `add_and_report` lives in register.rs.

## Gate results
See the return message (gate --fast, ralphy-cli and ralphy-daemon suites).

## Acceptance criteria audit
- C3.1–C3.6: pass (nextest, each named test ran).
- C3.7: pass.
- C3.8: FAIL — see Deviations.
- C3.9: pass.

Red evidence (mutation -> failing tests):
- register.rs `entry.project = None` -> a_remote_gained_keeps_the_key_and_sets_the_project (+4 others)
- register.rs `migrate_side_stores` always returns -> a_remote_gained_moves_the_ledger_to_the_new_project only
- register.rs `previous.filter(|_| true)` -> registering_twice_changes_nothing (+2)
- register.rs drop `&& !is_forge(&derived)` -> a_renamed_remote_keeps_the_key_and_changes_the_project only
- register.rs forge arm `if false` -> a_lost_remote_keeps_the_forge_project only
- register.rs compare key instead of identity -> a_second_clone_is_refused_by_project_identity only
- api_read.rs `project: slug.to_owned()` -> api_repos_keeps_the_key_once_the_repo_has_a_remote

## Deviations from plan
- C3.8's verify script greps `\.rekey(` in `crates/ralphy-cli/src` and excludes only paths with
  "tests". It hits (1) `events.rekey(from, to)` in register.rs `carry_events_sink` — this is
  `EventsStore::rekey`, the events-sink move the stage scope REQUIRES, not `RegistryStore::rekey`;
  (2) the inline tests of `crates/ralphy-cli/src/events/config.rs:249-264`, outside the file list.
  The claim (no production source writes `former_slugs`) holds. The check needs a narrower
  pattern (e.g. `store.rekey(` / `RegistryStore`) or an exclusion for `events`.
- Tests moved to `register/tests.rs` in the same change, not in a separate commit.

## Surprises / notes
- Noticed, not touched: when a new path derives a key that already exists as the key of another
  entry with a different project identity (renamed project), `upsert` would overwrite that
  entry's path. Rare; register.rs `key_for_new_path`.
