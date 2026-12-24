# Stage 1 — uPlot, the chart module and the Resources tab — Post-stage report

**Backlog items:** #1455
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** resources-1449-f.md

## Files changed

Commit `refactor(daemon): split wb-tabs-store.ts by the viewer-pane decision`
(no behavior change):

- `crates/ralphy-daemon/assets/ui/wb-tabs-panes.ts` (new): `isPaneless`,
  `syncViewer(store)`, the paneless tab list.
- `crates/ralphy-daemon/assets/ui/wb-tabs-store.ts`: `syncViewer()` calls the
  module; 480 → 463 lines.

Commit `feat(ade): uPlot, the chart module and the Resources tab (#1455)`:

- `crates/ralphy-daemon/assets/ui/vendor/uplot/{uPlot.esm.mjs,uPlot.min.css,LICENSE}`:
  byte for byte from `npm pack uplot@1.6.32` (tarball sha1
  `c800a63b…49ae` = the registry's `dist.shasum`); `uPlot.esm.mjs` is
  `dist/uPlot.esm.js`.
- `crates/ralphy-daemon/assets/ui/vendor/manifest.json`: the uPlot entry (npm,
  version, tarball source, three SHA-256).
- `docs/WORKBENCH-BUILD-GUIDE.md`: `### uPlot (pinned 1.6.32)`.
- `docs/DESIGN-SYSTEM.md`: `### Sparkline`, `### Time chart`,
  `### Resources tab`, and two rows in the component table.
- `crates/ralphy-daemon/assets/ui/wb-chart.ts` (new): `UPLOT_PATH`, `UplotKit`,
  `isUplot`, `ChartDeps`, `liveChartDeps`, `sparkline`, `timeChart`; a chart's
  `update(data)` goes through `setData`; colors read from tokens with
  `getComputedStyle` when the chart is made; nothing drawn while hidden
  (`shown` + a `ResizeObserver` that draws the last data when the holder shows);
  the stylesheet is linked once, with the module.
- `crates/ralphy-daemon/assets/ui/wb-resources.ts` (new): component
  `wbResources(chartDeps = liveChartDeps)`: `machineKey`, `shown`, `subTabs`,
  `setSubTab`, `performanceShown`, `items`, `select`, `drawSpark`; state per
  machine in `views`, keyed by daemon key.
- `crates/ralphy-daemon/assets/ui/wb-resources.part.html` (new): toolbar
  (Performance, Top consumers, Ports; `every 5 s`; Detach) and the item list.
- `crates/ralphy-daemon/assets/ui/styles/14-resources.css`: the tab, toolbar,
  item list, sparkline holder, and the summary's Expand button.
- `crates/ralphy-daemon/assets/ui/wb-machine-store.ts`: `RESOURCES_TAB`,
  `resourcesTab(g)`, `Recent`, a ring of the last 60 readings per daemon
  (`take` → `remember`, read by `recent(daemon)`), `expand(g)` sends
  `workbench:tab-open`.
- `crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html`: the
  `machine-summary-expand` button.
- `crates/ralphy-daemon/assets/ui/wb-tabs-panes.ts`: `isPaneless` is true for a
  `resources:` tab.
- `crates/ralphy-daemon/assets/ui/index.html`: the part marker after the Spend
  panel.
- `crates/ralphy-daemon/assets/ui/main.ts`: `Alpine.data("wbResources", wbResources)`.
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: `wb-resources.ts` in
  `SHELL_FAMILY`.
- `crates/ralphy-daemon/ui-tests/harness-components.mjs`: `wbResources`.
- `crates/ralphy-daemon/ui-tests/wb-chart.test.mjs` (new): C1.4–C1.7.
- `crates/ralphy-daemon/ui-tests/wb-resources.test.mjs` (new): C1.8–C1.10.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports the two files.
- `changelog.d/1455.md` (new).

## Gate results

- `node --test crates/ralphy-daemon/ui-tests`: 2202 pass, 0 fail.
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2178 passed, no
  retry needed.
- `cargo nextest run -p xtask --locked --retries 2`: 301 passed (ratchets).
- tsc, oxlint, oxlint type-aware, oxfmt, stylelint, html-validate,
  markdownlint, jscpd against `main`: clean.
- `cargo run -q -p xtask -- changelog --check`: ok.
- `gate --fast`: first verify run failed on `ui-copy` (`every 5 s`) and
  `oversized` (one 109-character comment line in `wb-machine-store.ts`); both
  fixed in the stage commit, then the verify script ran again.

## Acceptance criteria audit

- C1.1 the manifest pins `uplot` 1.6.32 — yes.
- C1.2 `vendored_files_match_the_manifest` — passed.
- C1.3 no `vendor/uplot` in `wb-resources.ts` or `wb-machine-store.ts` — yes.
- C1.4–C1.7 (`wb-chart.test.mjs`) — pass; each seen red alone (commit body).
- C1.8–C1.10 (`wb-resources.test.mjs`) — pass; each seen red alone.
- C1.11, C1.12 — the headings exist in `docs/DESIGN-SYSTEM.md`.
- Manual verification: a scratch daemon (temp `RALPHY_DAEMON_DIR`, a free
  port, stopped by its own handle) in headless Chromium. The page loaded no
  uPlot file before the tab; the meter → Expand opened `Resources · Windows`;
  CPU and Memory listed, two sparkline canvases drawn; `uPlot.esm.mjs` and
  `uPlot.min.css` served 200; no CSP message in the console. The only console
  errors were two 401s of `/api/setup` (the scratch store has no setup; not
  this stage). Screenshot: `.ralphy/screenshots/1455-stage1-resources-tab.png`
  (not committed).

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/wb-alpine.ts` — consequence: the type of
  `$store` in `AlpineMagics` gains `machine: MachineStore`, so the component
  reads the store `machine` typed (tsc refuses `this.$store.machine` without
  it). No design choice.
- The rhythm label reads `Every 5 s`, with a capital: the `ui-copy` gate
  (ADR-0065 casing:first) refuses `every 5 s` as the first word of a text in
  the toolbar (the summary's `every 5 s` is not reported; the stage did not
  look for why). Stage 4's C4.6 names `every 1 s`; its proof must expect
  `Every 1 s`, or the parent rules an exemption in `docs/ui-copy-rules.json`.
  The rate is 5 s (the meter level that feeds the list in this stage), as the
  stage's order of operations says; the Context's
  `every 1 s` belongs to the `detail` level of Stage 3/4 (C4.6).
- Detach is shown disabled until the popup (Stage 5); Top consumers and Ports
  are shown `.unavailable` and disabled until phases G and H.

## Surprises / notes

- The sparkline data in this stage is a ring of the last 60 meter readings
  (5 minutes at 5 s) that the store `machine` keeps outside Alpine's
  reactivity (`recent(daemon)` copies it and reads `entries` so a view
  follows). Stage 4 can replace it with the history of the `detail` level.
- `wbResources` takes its chart steps as a factory argument (Alpine calls it
  with none, so the live ones apply); the test builds it with a fake uPlot by
  swapping the `MODULE_COMPONENTS` entry for the call.
- The uPlot charts live in a `WeakMap` in the component's closure, never in
  Alpine data: Alpine would proxy the chart.
- `timeChart` exists and is tested (C1.5); no markup draws it yet (Stage 4).
- The large chart, ranges and stat row are Stage 4's.
