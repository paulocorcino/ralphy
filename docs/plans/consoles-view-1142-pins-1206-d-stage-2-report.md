# Stage 2 — Open the Projects view and the menu from every view — Post-stage report

**Backlog items:** #1147
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-d.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-console-menu.ts`: the component uses `sideOpen`, `sideView` and
  `showSideView`. New `showProjectsView()` (opens the Projects view, asks the Consoles view to unfold),
  `openMenuFromAnotherView()` and `inProjectsView()`. `openConsoleRunMenu()` shows the view first. The
  `consoles.row` command opens the menu from another view and launches only from the Projects view.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`: `unfold()`, called when the window event
  `workbench:consoles-unfold` arrives.
- `crates/ralphy-daemon/ui-tests/wb-console-menu-keys.test.mjs`: new tests for C2.1 to C2.4.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports it.
- `docs/DESIGN-SYSTEM.md`: keyboard rows name the `+` and `wb-console-menu.ts:168` and `:178`.
- `docs/design-system/consoles-view.md`: Status line, and `wbConsoleMenu` for the `+`.
- `changelog.d/1147.md`: feature fragment.
- `docs/design-system/kbd.md`: not changed, it does not name the toolbar as the menu's place.

## Gate results
- UI tests of the new file: 4/4 pass; each is red alone under one mutation (see the commit body).
- `gate --fast`: see the Surprises section.

## Acceptance criteria audit
- C2.1 to C2.4: pass, by the named tests.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: the new window event `workbench:consoles-unfold`
  needs its type entry.

## Surprises / notes
- The menu cannot call `unfold()` of its parent component in the type system (`this` is limited by `uses`),
  so it sends a window event that `wbConsolesView` hears; `unfold()` is that component's method.
- A digit from another view shows the menu and launches nothing, as the plan decided; the person confirms.
