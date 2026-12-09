# Stage 1 report - Select a row, flash its window, and reveal on tap

## Gate results
- `gate --fast`: every row ok, after fixing three oxlint sites, one type-aware oxlint site and
  the lint-added rows they caused (test-only `undefined`, a setter return, a `void` reflow).
- UI suite: 1778 pass, 0 fail.
- Browser check `wb_consoles_view_gestures.py`: `flash in view` and `double click slides` pass.
  Slide: 16 steps over about 220 ms to a window in view; the stored offset is written.

## Acceptance criteria audit
- C1.1 a click flashes a window in view: pass (`a click flashes a window in view`).
- C1.2 a click never moves the canvas: pass (`a click never moves the canvas`).
- C1.3 a tap closes the sidebar and reveals: pass (`a tap closes the sidebar and reveals`).
- C1.4 browser flash in view, scroll unchanged: pass.
- C1.5 browser double click slides: pass.

## Deviations from plan
- `crates/ralphy-daemon/ui-tests/wb-stage-view.test.mjs`: a harness test that a reveal slides only
  when asked and stores its offset either way (the parent's ruling needs a proof on the stage view).

## Surprises / notes
- `WBConsole.reveal(id, slide)`: `wb-console-api.ts` needed no edit, it passes `view.reveal` as is.
  Only the Consoles view passes `true`; the attention list and the page landing keep the jump.
- In `wb-stage-view.ts`, the stored-offset write of `revealNow` and `jumpToEl` is now one function,
  `storeOffset`; this freed the lines (the file is 500). No behavior change.
- A parked reveal (hidden viewport) still jumps on landing; the view reveals after layout, so it is not parked.
