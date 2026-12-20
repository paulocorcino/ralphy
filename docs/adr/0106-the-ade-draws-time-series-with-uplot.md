# The ADE draws time series with uPlot

Status: proposed
Kind: feature
Protects: responsiveness, consistency of the ADE

## Context

The ADE has no chart library. The Spend tab draws every proportion as a bar
in CSS ("length before colour", `styles/12-spend.css`). Three needs now
want a line over time:

- the load of an engine container and of a machine, read every 5 s while
  the Containers view is visible (ADR-0105 D14);
- the cost and the tokens of the Spend tab over days and weeks;
- a small chart, updated close to real time, that a later feature will
  show.

Each of these is a time series. Two of them update while the operator
watches. The page often runs on a phone over a tunnel.

Sizes, from the projects and one comparison (not measured here):

| Library | Size | Built for |
| --- | --- | --- |
| uPlot 1.6.32 | about 50 KB minified (`uPlot.iife.min.js`, 51,081 bytes) | time series, streaming |
| Chart.js | about 46 to 60 KB gzip (TanStack comparison) | general charts |
| Apache ECharts | about 157 to 177 KB gzip (TanStack comparison) | a wide catalog |

uPlot is MIT licensed, draws on a canvas, needs no `eval`, and has no
dependency.

## Decision

**D1. A line, an area or a bar over time in the ADE is drawn with uPlot.**
It is vendored under `assets/ui/vendor/`, pinned with its version and
SHA-256 in `vendor/manifest.json` (ADR-0072 D12), and reviewed as every
vendored library is (ADR-0057).

**D2. One module, `wb-chart.ts`, is the only code that calls uPlot.** A
feature asks it for a sparkline or a time chart and gives it the series.
The module reads the colours from the design tokens with
`getComputedStyle` when it makes a chart, because a canvas cannot read a
CSS variable. A chart adds no colour that DESIGN-SYSTEM.md does not list.

**D3. A comparison between categories stays a bar in CSS,** as in the
Spend tab. No pie and no donut chart: uPlot has none, and a length is read
more exactly than an angle.

**D4. A chart that updates replaces its data with `setData`** and draws
nothing while its tab is hidden. The feature that feeds it decides how
often it reads; the chart adds no timer of its own.

## Consequences

- DESIGN-SYSTEM.md gets two entries before the first chart: the sparkline
  and the time chart.
- The Spend tab may move a series over time to the module; its bars stay
  as they are.

## Considered options

- **Chart.js.** Rejected: built for general charts, larger, and its
  strengths (pie, radar, many types) are what D3 does not want.
- **Apache ECharts.** Rejected: about three times the size for a catalog the
  ADE does not need.
- **SVG drawn by hand.** Rejected: axes, time ticks, scales and a cursor are
  a chart library's work, and the repo prefers a mature library to a new one
  written here.
