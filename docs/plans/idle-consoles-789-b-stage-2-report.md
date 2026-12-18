# Stage 2 — The console gear menu holds Restart and Always on — Post-stage report

**Backlog items:** #755, ADR-0083 D10
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-b.md

## Files changed
- `docs/design-system/console-gear-menu.md` (new), `docs/DESIGN-SYSTEM.md`: the entry and its table row.
- `wb-stage-chrome.ts`: gear button (`session-gear`, `bi-gear`) in place of Restart; `buildChrome` returns `gearBtn`; seeds `_deskAlwaysOn` from the record.
- `wb-console-gear.ts` (new): the menu (Restart session, Always on switch, peer hint); sets `win._restart`.
- `wb-console-spawn.ts`: `wireGear` replaces the Restart click (file 497 -> 496 lines).
- `wb-consoles-view-menu.ts`: "Restart…" calls `win._restart()`.
- `styles/06-consoles.css`: gear hover and menu placement; the ended-state Restart tint is removed.
- Tests: `wb-stage-chrome.test.mjs` (4 new), `wb-consoles-view-menu.test.mjs`, `wb-console.test.mjs`, `wb-desk-restore.test.mjs` (fakes).

## Gate results
node ui-tests 2134 pass; tsc, oxlint, oxfmt, markdownlint clean. The verify script result is in the return to the parent.

## Acceptance criteria audit
C2.1 to C2.5 covered by the tests named in the plan.

## Deviations from plan
Files outside the list, changed mechanically: `wb-types.d.ts` (`_deskAlwaysOn`, `_restart` on the window, `alwaysOn` on `SpawnCarry`), `wb-window-state.ts` (their defaults), `wb-console-placeholder.ts` (`restartBtn` -> `gearBtn` type and hide). The verify script's file list does not name them.

## Surprises / notes
- Peer detection: `WBFleet.isPeerRef(win._deskRepo)`.
- `_deskAlwaysOn` is seeded from the record at birth only; `wb-desk-converge.ts` does not sync it from another page, and `recordOf` / `deskOf` do not carry it. Stage 7 should cover both.
