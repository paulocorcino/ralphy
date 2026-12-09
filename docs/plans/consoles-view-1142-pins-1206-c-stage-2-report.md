# Stage 2 — Count the waiting rows and go to the next one — Post-stage report

**Backlog items:** #1146
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-c.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`: a `waiting` flag per row, `waitingCount()`, `hasWaiting()`, `waitingText()`, `nextWaiting()` (selects, reveals, scrolls the row into view).
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`: the `· <n> waiting` button in the head (`@click.stop`, `@keydown.enter.stop`), and `data-console` on each row for the scroll.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css`: `.consoles-waiting` in the gold of the waiting dot.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-waiting.test.mjs` (new) and `index.mjs`: C2.1–C2.3.
- `docs/design-system/consoles-view.md`: Status line. `changelog.d/1146.md`: new fragment.

## Gate results
- New test file: 3/3 pass. Gate and full proofs: see the verify script stamp.

## Acceptance criteria audit
- C2.1, C2.2, C2.3: the harness tests of the same names pass.
- Red alone: `waitingText` returning "" fails only C2.1; dropping the wrap fails only C2.2; removing `.stop` fails only C2.3.

## Deviations from plan
None.

## Surprises / notes
- Noticed, not closed: the view's clock still runs while another sidebar view hides the pane. The pane's `x-show` reads only `openProject()`, so no hidden signal exists in this file; closing it needs a design choice (which member says the view is hidden).
- The Enter key on the count button would bubble to the head and fold it; `@keydown.enter.stop` stops that.
