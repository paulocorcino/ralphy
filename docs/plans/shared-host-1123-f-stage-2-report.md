# Stage 2 - The neighbor bar in the ADE - Post-stage report

**Backlog items:** #1130
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-f.md

## Files changed
- `docs/DESIGN-SYSTEM.md`: a "Notice bar" row and paragraph, in its own commit `docs(design-system): add the notice bar`.
- `crates/ralphy-daemon/assets/ui/wb-neighbor-bar.ts`: new; `wbNeighborBar` reads `GET /api/security/state`; `shown()`, `openSetup()`.
- `crates/ralphy-daemon/assets/ui/wb-neighbor-bar.part.html`: new; the bar, bindings only.
- `crates/ralphy-daemon/assets/ui/index.html`, `main.ts`: include and registration.
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: `neighbor_warning: boolean` on the reply.
- `crates/ralphy-daemon/ui-tests/wb-neighbor-bar.test.mjs`, `ui-tests/index.mjs`: C2.2 to C2.4.
- `changelog.d/1130.md`: `kind: security`.

## Gate results
- `gate --fast`: every row ok after the consequence below.
- `cargo nextest run -p ralphy-daemon --locked`: 1493 passed, 2 skipped.
- UI suite: pass.
- Red: `shown()` returning only `neighborWarning` fails `the neighbor bar hides once the login is on`.

## Acceptance criteria audit
- C2.1 to C2.5: pass.

## Deviations from plan
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: `SHELL_FAMILY` lists the new module (the source pin `the_shell_family_lists_every_module_on_disk` demands it).
- `shown()` also reads the page's security fact (`$store.connection.security.requireLogin`), because the Security dialog sends no close event; the bar hides when the login is turned on there.

## Surprises / notes
- The shared reply fixture for the route needed no change.
