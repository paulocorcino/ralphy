# Stage 1 — Interactive usage rows carry the entry's project identity — Post-stage report

**Backlog items:** #1170
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-b.md

## Files changed
- crates/ralphy-daemon/src/usage.rs: `interactive_records` builds `RegisteredRepo.slug` from `entry.project_identity(key)`.
- crates/ralphy-daemon/src/tests/usage_project_identity.rs: new; C1.1 to C1.3.
- crates/ralphy-daemon/src/tests.rs: `mod usage_project_identity;`.

## Gate results
- gate --fast: pass (all rows ok). `cargo nextest run --locked -p ralphy-daemon`: 1463 passed.
- Red seen: C1.1 and C1.2 failed before the change (interactive row had project `path-abc`).

## Acceptance criteria audit
- C1.1, C1.2, C1.3: executed and passed.
- C1.3 is a fold-level test (`fold_fleet_usage` then `scope_to_project`), not a live peer route; it is green before and after the change.

## Deviations from plan
- C1.3 does not go through a live peer HTTP server.

## Surprises / notes
- Editing usage.rs with Python on Windows wrote CRLF; editorconfig-checker caught it; restored LF.
