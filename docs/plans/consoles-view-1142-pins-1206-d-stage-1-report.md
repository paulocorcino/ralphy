# Stage 1 — Move the Consoles menu to the view's + button — Post-stage report

**Backlog items:** #1147
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-d.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-console-menu.ts` — new component `wbConsoleMenu`: the New-console menu, the Run field,
  `consoleItems`, `openConsoleItem`, `newConsole`, `newPlainConsole`, `toggleAgentMenu`, the `consoles.row` and
  `consoles.run` commands. Handler bodies unchanged.
- `crates/ralphy-daemon/assets/ui/wb-consoles-tab-menus.ts` — keeps Fence and Note; the moved members and the Go-to
  members (`windowMenu`, `windowList`, `toggleWindowMenu`, `revealWindow`, `windowMenuHead`) are gone.
- `crates/ralphy-daemon/assets/ui/wb-consoles-tab-menus.part.html` — the Consoles button with its dropdown and the
  Go-to `menu-wrap` are gone.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html` — `.menu-wrap.consoles-add` (`x-data="wbConsoleMenu"`,
  `@click.stop @keydown.enter.stop` so the `+` and the menu never fold the view) with the `+` (`.consoles-plus`) and
  the unchanged `.console-menu` dropdown.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts` — no change needed (the wrap's `.stop` keeps the fold).
- `crates/ralphy-daemon/assets/ui/main.ts`, `crates/ralphy-daemon/ui-tests/harness.mjs` — register `wbConsoleMenu`.
- `crates/ralphy-daemon/assets/ui/wb-attention.ts` — header comment points at `showConsoleWindow`.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` — `.consoles-add`, `.consoles-plus`, and
  `.consoles-add .dropdown { right: 0; max-width: calc(100vw - 16px); }`.
- `crates/ralphy-daemon/assets/ui/styles/05-workspace.css` — no change: no rule was used only by the removed button.
- `crates/ralphy-daemon/ui-tests/wb-console-menu.test.mjs` — C1.1, C1.2, and the three moved menu tests.
- `crates/ralphy-daemon/ui-tests/wb-consoles-tab-menus.test.mjs` — the Fence/Note tests stay.
- `crates/ralphy-daemon/ui-tests/wb-consoles-tab.test.mjs` — `page()` builds the three components; the one-dropdown
  test drives `wbConsoleMenu` (3 listeners); the keys and the menu-head tests use `wbConsoleMenu`.
- `crates/ralphy-daemon/ui-tests/wb-console-tabs-place.test.mjs` — calls `showConsoleWindow` in place of the deleted
  `revealWindow`.
- `crates/ralphy-daemon/ui-tests/index.mjs` — imports the new test file.
- `crates/ralphy-daemon/src/tests/stage_plane.rs` — the #337 pin: the view reveals through `showConsoleWindow`; the
  served canvas toolbar holds no `toggleAgentMenu(`, `aria-label="Consoles"`, `Go to` or `window-item`; the page holds
  no `toggleWindowMenu(` (C1.3).
- `crates/ralphy-daemon/src/tests/console_frame.rs` — the `toggleAgentMenu()` pin reads `wb-consoles-view.part.html`.
- `crates/ralphy-daemon/src/tests/families.rs` — `wb-console-menu.ts` joins `CONSOLE_FAMILY` (its name starts with
  `wb-console-`; the on-disk ratchet failed without it).
- `docs/design-system/dropdown.md` — the Consoles menu's place; the reference markup is the Fence picker.
- 17 browser scripts — `MENUS` points at `wbConsoleMenu` where only moved members are read; the Go-to reads move to
  the Consoles view (`wbConsolesView.windows` / `reveal`, `.consoles-pane .console-row`) or to
  `WBConsole.list()` + `WBConsoleName.consoleLabel` (`wb_console_names_479.py`); the one-dropdown check clicks
  `.consoles-plus` and reads `agentMenu` on `wbConsoleMenu`.

## Gate results
- `node --test crates/ralphy-daemon/ui-tests`: pass.
- `cargo nextest run -p ralphy-daemon --locked -E "test(/stage_plane|console_frame|families|stage_fence|served_shell|shell_modules|shell_family/)"`: 34 passed.
- `cargo run -q -p xtask -- gate --fast`: passed.
- Every edited browser script: `python -m py_compile` passes. No browser script was run.

## Acceptance criteria audit
- C1.1 — `the plus opens the Consoles menu`: pass; red with the `+`'s `@click` changed to `closeAgentMenu()`.
- C1.2 — `the Consoles menu stays inside the viewport`: pass; red with `right: -40px`.
- C1.3 — `stage_plane::shell_navigates_the_plane`: pass; red with the Fence title changed to "Go to one".
- C1.4 — `console_frame`: pass.
- C1.5 — no `toggleWindowMenu`, `window-menu` or `windowList` in `assets/ui` or `tests/browser`.

## Deviations from plan
- `crates/ralphy-daemon/src/tests/shell_modules.rs` — `wb-console-menu.ts` joins `SHELL_FAMILY`: the ratchet
  `the_shell_family_lists_every_module_on_disk` keeps the list equal to the components `main.ts` registers.
- `tests/browser/fence/wb_fence_346.py` — its reset sets `agentMenu` on `wbConsoleMenu` and drops the dead
  `windowMenu` (parent ruling).

## Surprises / notes
- The Go-to checks of `wb_agent_state.py`, `wb_silent_console.py` and `wb_console_names_479.py` read the Consoles view
  or the console list, not a selector swap: the Go-to menu they read is deleted. The silent row of the view has no
  title, so the reason is no longer read there (the console title and the project row still read it).
- `wb_toolbar_menu_phone.py` opens the Consoles menu from `.consoles-plus`, and skips the canvas-left check for it:
  the menu now hangs in the sidebar, left of the canvas.
- The open-console helper of `wb_fence_343.py` now clicks `.consoles-plus`; the one of `wb_fence_346.py` still
  clicks `button[title='Open a console']`, which is now the `+` (same title). The view shows only with a project
  open.
- Noticed, not touched: `.window-item` stays in `styles/01-base.css:188`, `styles/05-workspace.css` (the shared
  row rule, `.window-item .bi`, `.window-item .row-off`) and `wb-arrow-keys.ts:18`; nothing renders it any more.
  `docs/design-system/dropdown.md` still lists it among the row classes for that reason.
