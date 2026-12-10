# Stage 2 — The neighbor dropdown on the login page — Post-stage report

**Backlog items:** #1128
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-e.md

## Files changed
- `docs/DESIGN-SYSTEM.md` — "Neighbor list" row in the Components table and a paragraph under it
  (own commit `docs(design-system): add the neighbor list`).
- `crates/ralphy-daemon/assets/ui/wb-login-neighbors.ts` — new `wbLoginNeighbors`: reads
  `GET /api/neighbors` once on `workbench:auth-read` with `authed: false` (or on `workbench:log-off`);
  `hrefFor`, `hasNeighbors`, `keyOf`, `toggle`, `close`; pure `neighborHref`.
- `crates/ralphy-daemon/assets/ui/wb-login.part.html` — `<nav class="menu-wrap login-neighbors">` after
  the login card: a `.btn` "Another account on this computer" and a `.dropdown` of `<a>` rows
  (avatar + name).
- `crates/ralphy-daemon/assets/ui/wb-api.ts` — `"GET /api/neighbors"` in `ApiRoutes`.
- `crates/ralphy-daemon/assets/ui/main.ts` — import and `Alpine.data("wbLoginNeighbors", …)`.
- `crates/ralphy-daemon/ui-tests/wb-login-neighbors.test.mjs` — 5 tests (C2.2–C2.5, plus read-once and
  markup bindings), using the `api-neighbors` fixture.
- `crates/ralphy-daemon/ui-tests/index.mjs` — imports the new test file.
- `tests/browser/security/wb_login_neighbors.py` — two scratch daemons, both armed with TOTP and
  require-login; reuses helpers from `wb_csp_connect.py`.
- `changelog.d/1128.md` — `kind: feature`.

## Gate results
See the stage commit body and the verify script stamp.

## Acceptance criteria audit
- C2.1 grep — pass. C2.2–C2.5 node tests — pass (each seen red under one mutation).
- C2.6 browser check — `PASS neighbor listed and the jump opens its login`.
- C2.7 `changelog --check` — pass.

## Deviations from plan
- The browser check arms login on B as well as on A: without it B's page has no login card, and C2.6
  asks for B's login.

- `crates/ralphy-daemon/src/tests/shell_modules.rs` — consequence: the source pin
  `the_shell_family_lists_every_module_on_disk` requires each module `main.ts` registers in
  `SHELL_FAMILY`; the new module is added in sorted order.

## Surprises / notes
- The connection store's `authed` defaults to `true` until the session read, so the component waits for
  the `workbench:auth-read` event instead of reading `$store.connection.authed` at `init`.
