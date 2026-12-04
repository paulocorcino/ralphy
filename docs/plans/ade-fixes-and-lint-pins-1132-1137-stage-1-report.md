# Stage 1 — Keep the console tab menu inside the viewport — Post-stage report

**Backlog items:** #1133
**Commit:** _filled by parent_
**Plan:** ade-fixes-and-lint-pins-1132-1137.md

## Files changed

- `wb-console-tabs.ts`: measure the menu after Alpine renders and clamp its left edge.
- `wb-console-tabs.part.html`: give the rendered menu an Alpine ref.
- `styles/05-workspace.css`: keep the measured content width stable and bound it to the viewport.
- `wb-console-tabs-place.test.mjs`: table-driven component regression for four viewport cases.
- `docs/DESIGN-SYSTEM.md`: document the existing menu's placement and width rule.
- `changelog.d/ade-fixes-1132-1137.md`: start the shared track capability fragment.

## Gate results

- Workspace build: pass, `cargo build --locked --workspace`, including the final source.
- Stage verifier: focused suite passed; fast gate completed every step. Its initial failures
  were `tsc`, `oxlint-types`, and `lint-added`, all caused by two typing sites in this change.
  The ref now uses index access and the redundant open guard is removed.
- Exact failed-step commands rerun: all passed (`tsc`, `oxlint-types`, `lint-added`).
  Passing steps were retained without another full fast run, as directed by the parent.
- Full UI suite from the gate: 1734 tests passed, zero failed, 91.2 seconds.
- Final focused suite: 15 tests passed, zero failed.
- Ratchets: 297 passed. Daemon source pins: 220 passed.
- Regression red alone: replacing the clamp with a self-assignment failed at left 850,
  expected 572. Under the same mutation, the complete UI suite reported 1733 passes and
  exactly that one failure. The mutation was reverted.
- The first mutated UI run kept handles open after emitting its tests. Only that run's
  exact node PIDs were stopped. Repeating with `--test-force-exit` completed in 15.4 seconds.
- Final scratch-daemon Chromium check: passed at 1440, 960, 320, and 240 px.
- Changelog validation and whitespace check: passed.

## Acceptance criteria audit

- [x] Menu fits the viewport: rendered right edges were 952 at 960 px, 312 at 320 px,
  and 232 at 240 px. Narrow-menu widths were 304 and 224 px respectively.
- [x] Ample-room anchor stays unchanged: left 200 at 1440 px, measured width 373.109375 px.
- [x] Vertical position stays unchanged: top 54 in all browser cases.
- [x] Removing the clamp fails the focused regression alone and in the full UI suite.
- [x] Names and state labels remain visible; long names retain the existing ellipsis.

Screenshots: `.ralphy/screenshots/stage-1-menu-1440.png`,
`.ralphy/screenshots/stage-1-menu-960.png`, `.ralphy/screenshots/stage-1-menu-320.png`,
and `.ralphy/screenshots/stage-1-menu-240.png`.

## Deviations from plan

- The parent directed failed-step reruns instead of repeating unrelated passing checks.
- No executor name or email was supplied. The parent directed omission of the co-author
  trailer rather than inventing an identity.
- The browser check used a controlled console roster in a scratch daemon to exercise
  rendered names and states without creating live consoles.

## Surprises / notes

- Browser measurement found that automatic fixed-menu width changed after moving it.
  `width: max-content`, bounded by the viewport, keeps that measurement stable.
- The console-tab feature commit `aee6029d` is an ancestor of `v0.1.0-rc.48`;
  the shared fragment therefore uses `kind: fix`.
- A rebuild attempted while the scratch binary ran hit Windows executable locking.
  Stopping only the owned scratch process and rebuilding passed. The user's daemon
  was never stopped or updated.
