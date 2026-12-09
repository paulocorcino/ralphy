# Stage 2 - Spend and the Ledger send the open project's project identity - Post-stage report

**Backlog items:** #1170
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-b.md

## Files changed
- wb-project.ts: `Project.project` added.
- wb-projects-store.ts: `loadRepos` maps `RepoRow.project` (495 -> 496 lines, no split).
- wb-projects-fleet.ts: `peerRow` maps `FleetRepoRow.project`.
- wb-spend-panel.ts: `projectIdentity(ref)` reads the open row's `project` (falls back to the ref); `loadSpend` and `loadLedger` send it. Stale checks still compare `openSlug`.
- wb-spend-panel.test.mjs: tests C2.1 to C2.3.
- changelog.d/1170.md: kind internal.

## Gate results
`gate --fast`: rc 0, every row ok. UI tests 1742 pass. Targeted C2.1-C2.3 pass.

## Acceptance criteria audit
C2.1, C2.2, C2.3 pass. C2.4 (oversized) and C2.5 (changelog) ok inside the gate.

## Deviations from plan
None. wb-projects-store.test.mjs needed no fixture change.

## Surprises / notes
Red was seen before the code: all three tests failed (query carried `path-abc`).
