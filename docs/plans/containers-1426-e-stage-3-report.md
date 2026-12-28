# Stage 3 — The Stats tab and the row sparklines — Post-stage report

**Backlog items:** #1433
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-e.md

## Files changed

In a commit of its own before this one: `fix(ade): read the origin again only
when its container changes (#1437)`. The origin is read again when the state,
the start time or the networks of the shown container change, or on Refresh.

- `wb-containers-load.ts` (new): the ring of each container, the rates, the
  chart data and the tiles. Pure.
- `wb-containers-sparks.ts` (new): the ring of the page and the CPU line of
  each row.
- `wb-containers-stats.ts` (new): the Stats tab.
- `wb-chart.ts`: a second scale on the right, a line with no fill, a chart that
  draws only on screen, and room at both ends of a sparkline.
- `wb-containers.ts`, `wb-containers-view.ts`, `wb-containers.part.html`: the
  rows draw a line in the place of the bar.
- `wb-containers-detail.ts`, `wb-containers-detail.part.html`: the Stats tab.
- `styles/15-containers.css`, `styles/16-containers-detail.css`: the line, the
  tiles and the chart; on a phone the Network tables scroll; the badge of a
  changed file and the Open link are fixed.
- `tests/browser/containers/`: `tabs_scenarios.py`, the three tabs and Show
  values on the real engines, on the desk and on a phone.
- `changelog.d/1437.md`, the design pages.

## Gate results

The verify script runs after the commit; its result is in the return to the
parent. The browser check passed whole: 163 of 163, with Docker Desktop (Linux)
and WSL containers. No check object was left.

## Acceptance criteria audit

- [x] C3.1 `a container keeps five minutes of load`
- [x] C3.2 `network and disk show a rate`
- [x] C3.3 `a stopped container adds no point`
- [x] C3.4 `a time chart takes a second scale on the right`
- [x] C3.5 `a hidden Stats tab draws nothing`
- [x] C3.6 `a row draws its CPU as a line`

Beside them: `a container with no load says why` (an engine marked `limited`).
This machine has no Podman, so that case was not seen in a browser.

## Differences from the mockups that are kept

- Network and disk tiles show a rate, and the totals since start under it
  (C3.2; mockup 03 shows the totals only).
- The legend says `Memory`, not `Memory MB`: the right axis writes the unit.
- The sentence under the chart is the one of the stage, not the one of the
  mockup.
- A row draws a line, not the bar of mockup 01 (#1433). A container that is
  almost idle has a flat line at the bottom: the top is all the CPUs.
- Mockups 04 and 12: no "Show in Files", no source and revision of the image,
  no "Open in editor" (Stage 2). "No source file found" is one line, not a card.
  The image lines of a short image are few.
- Mockup 05: the headings of the tables are not in capitals, and a neighbor has
  no state dot and no port (the reply has neither).
- On a phone the Networks table scrolls sideways.

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/wb-containers-sparks.ts`: new, so that `wb-containers.ts` keeps its size.
- `crates/ralphy-daemon/assets/ui/wb-containers-view.ts`: a row carries the key of its line in the place of the style of the bar.
- `crates/ralphy-daemon/assets/ui/wb-containers-origin.ts`: the fix of the first commit.
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: the event of the samples, and `fresh` on the event of the list.
- `docs/design-system/detail-pane.md`: the Stats tab and the Network tables on a phone.

Listed files that did not change or were not made:

- `wb-containers-stats.part.html` and its marker in `index.html`: the tab is
  inside the `<aside>` of the pane, and a part cannot name a part.

## Surprises / notes

- A sparkline cut a value near 0 at the edge of its canvas: nothing showed. Its
  y range now has room at both ends, so the small charts of the Resources tab
  show a line at 0 too.
- After the Containers tab comes back, the first sample has no CPU: the rows
  show `—` for about 5 s and the lines have a gap.
- The ring is not cleared when the tab leaves the front. Old points go by their
  age with the next sample.
