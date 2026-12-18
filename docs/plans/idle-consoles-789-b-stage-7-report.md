# Stage 7 — The page starts no console on load, and the relaunch setting is gone — Post-stage report

**Backlog items:** #755, ADR-0083 D13
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-b.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-desk-folds.ts` — `reconcileDesk` gives `placeholder` for every record
  without a live session; the `relaunch` verdict and the `relaunchAgents` input are gone.
- `crates/ralphy-daemon/assets/ui/wb-desk-restore.ts` — `relaunchesAgents`, the `relaunch` dispatch and the
  `pending` wait for a worktree check are gone; every placeholder verdict carries its `unheard` flag.
- `crates/ralphy-daemon/assets/ui/wb-settings.ts` — the `consoles.relaunch_on_load` item is gone.
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.ts` — the seed and the `WBView.patch({ relaunch })` write are gone.
- `crates/ralphy-daemon/assets/ui/wb-client-view.ts` — the `relaunch` view field is gone; an old stored
  `relaunch` is dropped on read like `command`.
- `crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts` — `showPeerTurn` and `askHeld` no longer click
  Relaunch; the box offers the click ("… is back."). The unused `OPTS` dep is gone.
- `crates/ralphy-daemon/assets/ui/wb-console-session.ts` — `peerReturnDecision` answers `offer`/`stay` and
  `heldReturnDecision` answers `attach`/`offer`/`stay`; both lost their `kind` and `canLaunch` inputs.
- `crates/ralphy-daemon/ui-tests/wb-desk-folds.test.mjs` — new "a page load starts no console".
- `crates/ralphy-daemon/ui-tests/wb-console-session.test.mjs` — new "a returning peer starts no console by
  itself"; the two decision tests keep their stay/attach rows.
- `crates/ralphy-daemon/ui-tests/wb-desk.test.mjs` — the worktree-wait test of the removed relaunch path
  goes; the placeholder test expects a placeholder for the shell too.
- `crates/ralphy-daemon/ui-tests/wb-client-view.test.mjs` — a legacy `relaunch` is dropped on read and write.
- `crates/ralphy-daemon/ui-tests/wb-settings-dialog.test.mjs` — the client-key test uses `consoles.key_bar`.
- `crates/ralphy-daemon/src/tests/console_clicks.rs` — `relaunching_agent_consoles_on_load_is_opt_in`
  becomes `the_relaunch_setting_is_gone` (reads the built `wb-settings.js`).
- `tests/browser/desk/wb_desk_303.py` — scenario 10 goes; scenario 2 rows expect `placeholder`; scenario 7
  expects two placeholders and no channel at load, then clicks the shell back; scenario 11 seeds its own
  one-record desk (it used scenario 10's).

## Gate results
- `node --test crates/ralphy-daemon/ui-tests`: 2135 pass, 0 fail.
- tsc, oxlint, oxlint type-aware, oxfmt: pass. jscpd against main: 0 new clones. `cargo fmt --check`: pass.
- `cargo nextest run -p ralphy-daemon -E 'test(/^tests::/)'`: 268 passed.
- Verify script: 19/20 on the first commit; the one failure (a comment line in `wb-desk-restore.ts` at 108
  characters) was rewrapped and the commit amended; `oversized --check` and oxfmt pass after it.
- The browser test `wb_desk_303.py` was not run (needs a live daemon build); it compiles (`py_compile`).

## Acceptance criteria audit
- C7.1 — "a page load starts no console" passes; red before the change.
- C7.2 — no `relaunch_on_load|relaunchesAgents` under `assets/ui`.
- C7.3 — "a returning peer starts no console by itself" passes; red before the change.
- C7.4 — `the_relaunch_setting_is_gone` passes; red with the key put back in `wb-settings.ts`.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/wb-console.ts` (outside the list, mechanical): the `OPTS` argument to
  `createPlaceholders` is removed, because the placeholder no longer reads it.
- `wb-desk-restore.test.mjs` needed no change.

## Surprises / notes
- The `DeskRestoreDeps` Pick still names `OPTS`, `viewStore`, `spawnOrMissing` and `peerGroups`, which the restore
  no longer reads; removing them changes `wb-desk.ts` and its `DeskDeps` (outside the list). The comment on
  `viewStore` in `wb-desk.ts` ("whether a restore relaunches agents") is now stale.
- Stage 2's note: `_deskAlwaysOn` is seeded at birth only and not synced from another page
  (`wb-desk-converge.ts`, `recordOf` in `wb-desk-records.ts`, `deskOf` in `wb-console-spawn-records.ts`). None of
  these is in this stage's files: not touched.
