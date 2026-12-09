# Stage 2 — Open the row's context menu with four actions — Post-stage report

**Backlog items:** #1148
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-e.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-menu.ts`: new; `rowMenu(row, show)` returns Show in the canvas, Rename…, Restart…, Close…. Restart and Close press the window's own buttons, so each asks its own question. Rename sends the name's double click after `reveal`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`: `contextMenu(row, ev)` selects the row and calls `$store.tabs.renderMenu`; Show uses the view's `reveal`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`: `@contextmenu.prevent` on a row.
- `crates/ralphy-daemon/assets/ui/wb-context-menu-touch.ts`: `.console-row` joins the long-press selector.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-menu.test.mjs`, `crates/ralphy-daemon/ui-tests/index.mjs`: tests C2.1 to C2.4 and their import.
- `docs/DESIGN-SYSTEM.md`, `docs/design-system/consoles-view.md`, `changelog.d/1148.md`.

## Gate results
`gate --fast`: passed. UI suite: passed. Windows suite not run (no Rust change).

## Acceptance criteria audit
- C2.1 to C2.4: each named test runs and passes.

## Deviations from plan
None.

## Surprises / notes
- `WBConsole` exposes no rename, restart or close, so the menu uses the window's buttons and the name's double click (needs `_lastPointerType = "mouse"`).
- `rowMenu` takes a second argument, the Show callback, so it reuses the view's `reveal`.
