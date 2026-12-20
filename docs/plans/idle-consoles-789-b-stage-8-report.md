# Stage 8 — A saved screen under a grey veil, and the Starting hint — Post-stage report

**Backlog items:** #755, ADR-0083 D8, D13
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-b.md

## Files changed
- `crates/ralphy-daemon/src/routes/api_sessions.rs` — `ScreenQuery`, `screen_route` and the route
  `GET /api/sessions/screen?record=<id>`: `200` `text/plain; charset=utf-8` with the saved text, else `404`.
  Tests `the_screen_route_returns_the_saved_text` and `the_screen_route_answers_404_without_a_screen`.
- `crates/ralphy-daemon/assets/ui/wb-api.ts` — `"GET /api/sessions/screen?record": { ok: string }` (read with `text()`).
- `crates/ralphy-daemon/assets/ui/wb-console-veil.ts` (new) — `savedScreen`, `buildVeil`, `showStarting`,
  `veilUntilOpen` and the two hints.
- `crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts` — `spawnPlaceholder` reads the screen and puts the
  veil over the note; a click in the veil shows "Starting…" and runs the Relaunch click; `relaunchHere` moves the
  veil to the new window until its `session-open`. A peer view other than relaunch, and a missing worktree, take
  the veil down.
- `crates/ralphy-daemon/assets/ui/styles/06-consoles.css` — `--veil-bg`, `--veil-bg-ended` and `.console-veil*`.
- `docs/DESIGN-SYSTEM.md`, `docs/design-system/console-veil.md` (new) — the entry and the token note.
- `crates/ralphy-daemon/ui-tests/wb-console-veil.test.mjs` (new), `ui-tests/index.mjs` — three tests.
- `docs/ARCHITECTURE.md` — the ADR-0083 row: queue and custody record built, states and blockers planned; the
  screen route listed.
- `changelog.d/789-console-start.md` (new) — `kind: feature`, `topic: consoles`.

## Gate results
- `cargo fmt --all --check`, `cargo clippy -p ralphy-daemon --all-targets --all-features -D warnings`: pass.
- `oversized --check`, `complexity --check --base main`, `changelog --check`: pass.
- `node --test crates/ralphy-daemon/ui-tests`: 2138 pass, 0 fail. tsc, oxlint, oxfmt: pass.
- jscpd against main: 0 new clones.
- `cargo nextest run -p ralphy-daemon -E 'test(/^tests::/) | test(/the_screen_route/) | test(/custody/)'`:
  279 passed.

## Acceptance criteria audit
- C8.1, C8.2 — both route tests pass; both red with the arms swapped (`.xor(Some(String::new()))`).
- C8.3 — "the placeholder shows the saved screen under the veil" passes; red with the hint text emptied.
- C8.4 — "a click shows starting until the session opens" passes; red with `veil.layer.remove()` taken out.
- C8.5 — `console-veil.md` is linked from `docs/DESIGN-SYSTEM.md`.
- C8.6 — `changelog --check` passes.

## Deviations from plan
- `wb-console-veil.ts` (new, outside the list): the placeholder would pass 500 lines with the veil inside
  (457 + about 45); the veil is its own module instead of a split commit. The placeholder is 483 lines.
- `wb-console-spawn.ts` (one line): the spawn's `onSession` now also calls the caller's `termOpts.onSession`.
  It is the only signal of a window's `session-open` the placeholder can reach; the veil leaves on it.
- `session/manager/custody.rs`: the `dead_code` expectation on `saved_screen_text` is gone, and
  `SessionManager::saved_screen_text` forwards to it for the route.
- `session/screen.rs`: the `dead_code` expectation on `Screen::text` is gone too (it was unfulfilled now, and
  clippy `-D warnings` fails on that).
- `src/tests/families.rs`: `wb-console-veil.ts` joins `CONSOLE_FAMILY`
  (`the_console_family_lists_every_module_on_disk`).

## Decisions
- The veil tokens live on `:root` in `06-consoles.css` (the plan names that file), not in `01-base.css`;
  `DESIGN-SYSTEM.md` says so under Tokens.
- Every veil is the stronger `.ended` one with the hint "The session ended. Click to start a new one.": no
  console resumes yet (D7 is not built).

## Surprises / notes
- The route reads only this daemon's custody folder: a peer console's screen is on the peer, so its placeholder
  gets `404` and shows no veil. A relay is later work.
- A launch that ends before any `session-open` keeps the veil on the new window (ADR-0083 D19 is not built).
- The note's "Relaunch" button stays on placeholders with no saved screen.
