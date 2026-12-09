# Stage 2 — Daemon facts about a project read the project identity, not the key shape — Post-stage report

**Backlog items:** #1169
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-a.md

## Files changed
- registry.rs: `project_name(project, path)` now takes the project identity. New `RepoEntry::project_name(&self, key)` = `project_name(self.project_identity(key), &self.path)`.
- routes/api_read.rs: the view name is `entry.project_name(slug)`. `claim_candidates` gets 4-tuples `(slug, project, path, remote)`.
- fleet.rs: the local rows use `entry.project_name(slug)`. The peer rows use `project_name(row.project or slug, path)`.
- audit/read.rs: `name_repos` uses `entry.project_name(slug)`. New test C2.5.
- routes/ws_command/registry_verbs.rs: `added_reply` names the project from `e.project_name(slug)`.
- routes/ws_session/upgrade.rs: new `registered_project` returns `(project identity, path)`. `registered_repo` now wraps it.
- routes/ws_session/agent_launch.rs: `SettledLaunch.project` is new. `spawn_agent` names the session with `project_name(&project, &path)`.
- rekey.rs: `claim_candidates` tests `is_hash_key(project)`. Its tests moved to rekey/tests.rs in a separate commit (a pure move).
- rekey/tests.rs: the existing tuples now include the project. New test C2.3.
- routes/presence/repo_stamps.rs: `is_hash_key(entry.project_identity(&slug))`.
- routes/presence/tests.rs, registry/tests/project.rs, fleet/tests/project.rs: tests C2.4, C2.1 and C2.2.

## Gate results
The verify script passed 14/14: C2.1 to C2.6, `cargo build --workspace --locked`, `xtask gate --fast` and the full ralphy-daemon nextest suite.

## Acceptance criteria audit
- C2.1 to C2.5: pass. Each test was seen red under its mutation (recorded in the commit body).
- C2.6: pass.

## Deviations from plan
- I did not change the return type of `registered_repo`. `console_launch.rs` calls it, and that file is not in the stage file list. I added a sibling, `registered_project`, which returns both the identity and the path. The agent launch uses it.
- `rekey.rs` was split (ADR-0022) in its own commit, 24a86f61: the tests moved to `rekey/tests.rs`.
- `project_name` stays a free function that takes the identity. I added the method `RepoEntry::project_name(key)` for the callers that hold an entry. C2.1 tests that method, because the free function was already correct when given a slug.

## Surprises / notes
- `registry/tests.rs` still calls `project_name("path-…", path)` and `project_name("owner/…", path)`. Those calls are still valid, because an identity can have both shapes.
- When `registered_project` finds an entry through `entry_or_former` and the entry has no `project`, it returns the slug that was asked for. That is the same as the old behavior.
