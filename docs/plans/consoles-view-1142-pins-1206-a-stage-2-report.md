# Stage 2 — Reveal a console on double click and Enter — Post-stage report

**Backlog items:** #1144
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-a.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`: `selected`, `select`, `isSelected`, `rowClass`,
  `reveal(row)` (through `showConsoleWindow`, then the terminal focus after the tab is laid out) and
  `revealSelected`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`: `tabindex`, `@click`, `@dblclick` and
  `@keydown.enter` on a row; the class comes from `rowClass(r)`.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css`: `.console-row.selected`.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-reveal.test.mjs`: tests for C2.1 to C2.4.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports the new test file.

## Gate results
`gate --fast`: every row ok. UI suite passes.

## Acceptance criteria audit
- C2.1 double click reveals the console: pass.
- C2.2 reveal shows the Consoles tab first: pass.
- C2.3 reveal opens the console's own tab: pass.
- C2.4 enter reveals the selected row: pass.

## Deviations from plan
None.

## Surprises / notes
- `showConsoleWindow` discards the result of `WBConsole.reveal`, so the view passes its own
  after-layout callback that calls `WBConsole.reveal(id)` once and focuses `_term.term`.
- A console in its own tab only activates the tab; its terminal is not focused.
