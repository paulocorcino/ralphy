# Stage 2 — Open without installing and Delete this copy in the ADE — Post-stage report

**Backlog items:** #1331
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-f.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-cloud-opened.ts` (new): password, opened entry list, Restore of one entry
  (with the overwrite confirmation), reply types of the three routes.
- `crates/ralphy-daemon/assets/ui/wb-cloud-restore.ts`: spreads `openedMembers()`; Delete this copy after a confirmation.
- `crates/ralphy-daemon/assets/ui/wb-cloud-restore.part.html`: bindings for password, Open without installing, entry list, Delete.
- `crates/ralphy-daemon/ui-tests/wb-cloud-restore.test.mjs`: new tests C2.1-C2.3 and two more.
- `changelog.d/1331.md`: feature fragment.

## Gate results
See the verify script stamp.

## Acceptance criteria audit
- C2.1, C2.2, C2.3: named tests pass. C2.4: changelog check.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: typed the three new routes through `apiFetch` (the brief requires it).

## Surprises / notes
- The opened copy lives in the daemon for 15 minutes; a 404 on restore tells the operator to open it again.
