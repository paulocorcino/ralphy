# Stage 1 — List the open project's consoles above Files — Post-stage report

**Backlog items:** #1144
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-a.md

## Files changed
- `wb-consoles-view-rows.ts` (new): pure `consoleRows()`; filters to the open ref, joins session rows by record.
- `wb-consoles-view.ts` (new): `wbConsolesView` component: rows, head text, empty text, fold.
- `wb-consoles-view.part.html` (new): head, rows, empty text.
- `index.html`, `main.ts`: include the part above Files; register the component.
- `styles/02-rail-sidebar.css`: the section (six rows then scroll, dim `exited`, muted worktree name).
- `wb-client-view.ts`: new `consolesFolded` field of the per-client view (the fold key).
- `ui-tests/wb-consoles-view.test.mjs` (new), `ui-tests/index.mjs`: tests C1.1 to C1.7.
- `DESIGN-SYSTEM.md`, `design-system/consoles-view.md`, `changelog.d/1144.md`.

## Gate results
`gate --fast` run by the verify script; UI suite, daemon pins and changelog check pass.

## Acceptance criteria audit
C1.1 to C1.7 pass by their named tests.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/wb-client-view.ts` edited: the only module allowed to touch `localStorage` (pinned by stage_plane tests), so the fold lives as a field of its one key.
- `crates/ralphy-daemon/src/tests/families.rs`: the pin that keeps the shell family equal to `main.ts` needs `wb-consoles-view.ts` listed; that pushed the file to 503 lines, so the shell family moved, with no behavior change, to the new `crates/ralphy-daemon/src/tests/shell_modules.rs`; `crates/ralphy-daemon/src/tests.rs` (mod and import) and `docs/TESTING-KINDS.md` (pin inventory rows) follow from the move.
- `crates/ralphy-daemon/src/tests.rs`: mod and import of the moved shell family (parent's rewrite of the bullet below, one file per bullet).
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: the shell family moved out of `families.rs`, which reached 503 lines.
- `docs/TESTING-KINDS.md`: pin inventory rows follow the move.
- `harness.mjs` not changed: the tests build the component directly.

## Surprises / notes
- The worktree name comes from the session row (`checkout`); an exited console has no session row, so it shows no worktree name. `WBConsole.list()` does not carry the desk checkout.
