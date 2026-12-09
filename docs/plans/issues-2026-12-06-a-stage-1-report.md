# Stage 1 - The registry entry holds the project identity - Post-stage report

**Backlog items:** #1169
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-a.md

## Files changed
- registry.rs: `RepoEntry.project`, `project_identity`, `upsert` and `rekey` carry it.
- api_read.rs: `RepoView.project`. fleet.rs: `FederatedRepo.project`, `PeerRepoRow.project: Option<String>`, peer Row reads it (default slug). `local_rows` needs no edit: it calls `fleet::aggregate`.
- wb-api.ts: `project: string` on both row types.
- Tests: registry/tests/project.rs, fleet/tests/project.rs, agents_repos.rs, `mod project;` in two tests.rs.
- api_desk/tests.rs, api_sessions.rs: `project: None` in a `PeerRepoRow` literal (outside the list, forced by the new field).

## Gate results
gate --fast: every row ok after line endings fixed (editorconfig). nextest -p ralphy-daemon: 1455 passed.

## Acceptance criteria audit
C1.1-C1.6 pass (named tests ran). C1.7: the property holds (project: string at wb-api.ts lines 41 and 67), but the verify script regex fails to compile (`(?s)` not at the start of an alternative): a defect of the plan's script.

## Deviations from plan
Two files outside the list edited (see above). `local_rows` in api_fleet.rs untouched. `rekey` copies `project` too.

## Surprises / notes
Working copies were CRLF; edits had to be normalised to LF.
red: registry.rs upsert drops project fails upsert_keeps_the_project_attribute; fleet.rs peer default empty fails a_peer_row_without_a_project_reads_its_slug; registry.rs project_identity returns key fails the other three.
