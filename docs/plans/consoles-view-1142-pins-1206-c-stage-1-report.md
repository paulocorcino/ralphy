# Stage 1 — Show each row's state, time and reduced motion — Post-stage report

**Backlog items:** #1146
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** consoles-view-1142-pins-1206-c.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-state.ts` (new): `rowLook`, `spinnerFrame`, `agentOf`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`: the one clock (`syncClock`, `beat`), `frame`, `ageOf`, the look per row.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`: spinner slot, dot with look classes, time at the right, `x-effect="syncClock()"`.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css`: spinner, halo keyframes, strong and muted rows, reduced-motion rule.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-state.test.mjs` (new) and `index.mjs`: C1.1–C1.5 and two clock tests.
- `tests/browser/consoles-view/wb_consoles_view_state.py` (new) and `tests/browser/README.md`: C1.6–C1.7.

## Gate results
- UI suite, new file: 7/7 pass. Browser check: both cases pass.
- `gate --fast`: passed (every row ok).

## Acceptance criteria audit
- C1.1–C1.5: harness tests of the same names pass.
- C1.6: `--only motion` prints `PASS spinner and halo move`.
- C1.7: `--only reduced` prints `PASS reduced motion stands still`.

## Deviations from plan
None.

## Surprises / notes
- The time text reuses `ageText(since, now)` of `wb-attention.ts`; under one minute it reads `Now`.
- The clock does not stop when another sidebar view hides the pane; it stops when the view folds,
  the project closes or no row needs it. A hidden pane costs one cheap beat per second.
- The whole UI suite takes several minutes here and once hung after a mutated run; the mutations
  were run on the new test file alone.
