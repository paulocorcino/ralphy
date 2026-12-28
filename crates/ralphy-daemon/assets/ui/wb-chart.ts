// The charts of the Resources tab: the one module that loads and calls uPlot
// (ADR-0106 D2). The library and its stylesheet load the first time a chart
// is made (ADR-0091 D8). A chart reads its colors from the design tokens when
// it is made, draws nothing while it is hidden (ADR-0107 D4), and has no
// timer: its owner calls `update` when new data comes.
import { plain } from "./wb-number.ts";
import { axisTimes } from "./wb-time.ts";
import { loadVendor } from "./wb-vendor-load.ts";
import type { VendorLoad } from "./wb-vendor-load.ts";

export const UPLOT_PATH = "./vendor/uplot/uPlot.esm.mjs";
const UPLOT_CSS_PATH = "vendor/uplot/uPlot.min.css";

/** The times of the readings in seconds, then one array per series; `null` is a gap. */
export type ChartData = [number[], ...(number | null)[][]];

/** The design tokens of one line, its color and the color under it, and its scale. */
export type SeriesSpec = { label?: string; stroke: string; fill?: string; side?: "right" };

/** A large chart: its series, and the range of its y axis when fixed. With `units` it has a
 * second scale on the right for the series of that `side`, and both scales start at 0. */
export type TimeSpec = {
  series: SeriesSpec[];
  range?: [number, number];
  units?: { left: string; right: string };
};

/** What uPlot gives `values`: the ticks and their step are in the unit of the scale. */
type TickArgs = [plot: unknown, ticks: number[], axis: number, space: number, step: number];
type ScaleRange = [number, number] | ((plot: unknown, min: null, max: number | null) => number[]);
type AxisOptions = {
  show: boolean;
  scale?: "right";
  /** The side of the box: 1 is the right one. */
  side?: 1;
  stroke?: string;
  font?: string;
  grid?: { stroke: string; width: number };
  ticks?: { stroke: string; width: number };
  /** The least px between two ticks. */
  space?: number;
  /** The px of the axis, across its direction. */
  size?: number;
  /** The text of each tick. */
  values?: (...args: TickArgs) => string[];
};
type SeriesOptions = {
  label?: string;
  stroke?: string;
  fill?: string;
  width?: number;
  points?: { show: boolean };
  scale?: "right";
};
type PlotOptions = {
  width: number;
  height: number;
  legend: { show: boolean };
  cursor: { show: boolean; points?: { show: boolean }; y?: boolean };
  select: { show: boolean; left: number; top: number; width: number; height: number };
  scales: { x: { time: boolean }; y: { range?: ScaleRange }; right?: { range: ScaleRange } };
  axes: AxisOptions[];
  /** Top, right, bottom, left in px; `null` is uPlot's own. */
  padding?: (number | null)[];
  series: SeriesOptions[];
};

type Size = { width: number; height: number };

/** The part of a uPlot chart this module uses. */
interface Plot {
  setData(data: ChartData): void;
  setSize(size: Size): void;
  destroy(): void;
}

/** The part of the uPlot module this module uses: its default export, the class. */
export type UplotKit = {
  default: new (opts: PlotOptions, data: ChartData, target: HTMLElement) => Plot;
};

/** Whether a loaded module is uPlot's ES module. */
export function isUplot(module: unknown): module is UplotKit {
  if (typeof module !== "object" || module === null || !("default" in module)) return false;
  return typeof module.default === "function";
}

/** The steps of a chart: the page gives the live ones, a test fakes them. */
export type ChartDeps = {
  load: (path: string) => Promise<VendorLoad>;
  /** Adds uPlot's stylesheet to the page, once. */
  style: () => void;
  /** The computed style that holds the design tokens. */
  computed: () => Pick<CSSStyleDeclaration, "getPropertyValue">;
  shown: (holder: HTMLElement) => boolean;
  /** Calls `fn` each time `holder` shows; the result stops it. */
  onShown: (holder: HTMLElement, fn: () => void) => () => void;
};

/** A chart in its holder. */
export type Chart = { update: (data: ChartData) => void; destroy: () => void };

const styledPages = new WeakSet<Document>();

function linkStyle(page: Document) {
  if (styledPages.has(page)) return;
  styledPages.add(page);
  const link = page.createElement("link");
  link.setAttribute("rel", "stylesheet");
  link.setAttribute("href", UPLOT_CSS_PATH);
  page.head.append(link);
}

// A holder in a hidden tab has no box; the observer sees it get one.
function watchShown(holder: HTMLElement, fn: () => void): () => void {
  if (typeof ResizeObserver === "undefined") return () => {};
  const observer = new ResizeObserver(([entry]) => {
    if ((entry?.contentRect.width ?? 0) > 0) fn();
  });
  observer.observe(holder);
  return () => {
    observer.disconnect();
  };
}

// Whether any part of `holder` is inside the window.
function onScreen(holder: HTMLElement): boolean {
  if (holder.getClientRects().length === 0) return false;
  const { top, bottom } = holder.getBoundingClientRect();
  return bottom > 0 && top < window.innerHeight;
}

// Also when a scroll or an unfolded group brings the holder on screen.
function watchOnScreen(holder: HTMLElement, fn: () => void): () => void {
  if (typeof IntersectionObserver === "undefined") return () => {};
  const observer = new IntersectionObserver((entries) => {
    if (entries.some((entry) => entry.isIntersecting)) fn();
  });
  observer.observe(holder);
  return () => {
    observer.disconnect();
  };
}

export const liveChartDeps: ChartDeps = {
  load: loadVendor,
  style: () => {
    linkStyle(document);
  },
  computed: () => getComputedStyle(document.documentElement),
  shown: (holder) => holder.getClientRects().length > 0,
  onShown: watchShown,
};

/** For one of many small charts in a long list: it draws only while it is on screen. */
export const onScreenChartDeps: ChartDeps = {
  ...liveChartDeps,
  shown: onScreen,
  onShown: watchOnScreen,
};

type Colors = (token: string) => string;

function colorsOf(deps: ChartDeps): Colors {
  const style = deps.computed();
  return (token) => style.getPropertyValue(token).trim();
}

function lineOf(spec: SeriesSpec, color: Colors): SeriesOptions {
  const line: SeriesOptions = {
    stroke: color(spec.stroke),
    width: 1,
    points: { show: false },
  };
  if (spec.label !== undefined) line.label = spec.label;
  if (spec.fill !== undefined) line.fill = color(spec.fill);
  if (spec.side !== undefined) line.scale = spec.side;
  return line;
}

const NO_SELECT = { show: false, left: 0, top: 0, width: 0, height: 0 };

function sizeOf(holder: HTMLElement): Size {
  return { width: holder.clientWidth, height: holder.clientHeight };
}

function sparkOptions(holder: HTMLElement, spec: SeriesSpec, color: Colors): PlotOptions {
  return {
    ...sizeOf(holder),
    legend: { show: false },
    cursor: { show: false },
    select: NO_SELECT,
    // Room at both ends: a line at 0 or at 100 is not cut at the edge of the canvas.
    scales: { x: { time: false }, y: { range: [-8, 108] } },
    axes: [{ show: false }, { show: false }],
    series: [{}, lineOf(spec, color)],
  };
}

function axisOf(color: Colors): AxisOptions {
  const line = { stroke: color("--border"), width: 1 };
  return {
    show: true,
    stroke: color("--text-muted"),
    font: `11px ${color("--font-mono")}`,
    grid: line,
    ticks: line,
  };
}

/** Room for the longest time, `10:21:05 PM`, so two never overlap. */
const TIME_WIDTH = 90;

function timeAxisOf(color: Colors): AxisOptions {
  return {
    ...axisOf(color),
    space: TIME_WIDTH,
    size: 32,
    values: (...[, ticks, , , step]) =>
      axisTimes(
        ticks.map((at) => at * 1000),
        step * 1000,
      ),
  };
}

// From 0 to a little over the highest value, so that two lines compare.
const fromZero = (_plot: unknown, _min: null, max: number | null) => [0, (max ?? 0) * 1.25 || 1];

const withUnit = (unit: string) => (_plot: unknown, splits: number[]) =>
  splits.map((value) => `${plain(value)}${unit}`);

type Sides = Pick<PlotOptions, "scales" | "axes" | "padding">;

function sidesOf(spec: TimeSpec, color: Colors): Sides {
  const { units, range } = spec;
  const x = { time: true };
  if (units === undefined) {
    const y = range === undefined ? {} : { range };
    // Half a time at the right edge, where the newest tick is.
    const padding = [null, TIME_WIDTH / 2, null, null];
    return { scales: { x, y }, axes: [timeAxisOf(color), axisOf(color)], padding };
  }
  const left = { ...axisOf(color), values: withUnit(units.left) };
  const right: AxisOptions = {
    ...axisOf(color),
    scale: "right",
    side: 1,
    size: 64,
    values: withUnit(units.right),
    // One grid: that of the left scale.
    grid: { stroke: color("--border"), width: 0 },
  };
  const scales = { x, y: { range: fromZero }, right: { range: fromZero } };
  return { scales, axes: [timeAxisOf(color), left, right] };
}

function timeOptions(holder: HTMLElement, spec: TimeSpec, color: Colors): PlotOptions {
  return {
    ...sizeOf(holder),
    legend: { show: false },
    cursor: { show: true, points: { show: false }, y: false },
    select: NO_SELECT,
    ...sidesOf(spec, color),
    series: [{}, ...spec.series.map((s) => lineOf(s, color))],
  };
}

async function loadKit(deps: ChartDeps): Promise<UplotKit | string> {
  const outcome = await deps.load(UPLOT_PATH);
  if (!outcome.ok) return outcome.text;
  if (!isUplot(outcome.module)) return "The chart could not load. Reload the page to try again.";
  deps.style();
  return outcome.module;
}

type Options = (color: Colors) => PlotOptions;

// The life of one chart: made once the library is here and the holder shows,
// then fed through `setData`. The last data waits while the holder is hidden.
function makeChart(holder: HTMLElement, options: Options, deps: ChartDeps): Chart {
  let kit: UplotKit | null = null;
  let plot: Plot | null = null;
  let data: ChartData = [[]];
  let drawn: Size = { width: 0, height: 0 };
  let stale = false;
  let ended = false;
  // A new plot has the size of its holder; a kept one follows it.
  const fit = (kept: Plot | null) => {
    const size = sizeOf(holder);
    if (size.width === drawn.width && size.height === drawn.height) return;
    drawn = size;
    kept?.setSize(size);
  };
  const draw = () => {
    if (kit === null || ended || !deps.shown(holder)) return;
    fit(plot);
    if (plot === null) plot = new kit.default(options(colorsOf(deps)), data, holder);
    else if (stale) plot.setData(data);
    stale = false;
  };
  const stop = deps.onShown(holder, draw);
  const start = async () => {
    const loaded = await loadKit(deps);
    if (typeof loaded === "string") holder.textContent = loaded;
    else kit = loaded;
    draw();
  };
  void start();
  return {
    update(next) {
      data = next;
      stale = true;
      draw();
    },
    destroy() {
      ended = true;
      stop();
      plot?.destroy();
      plot = null;
    },
  };
}

/** A small chart of one series in `holder`: no axis, no legend, 0 to 100. */
export function sparkline(holder: HTMLElement, spec: SeriesSpec, deps = liveChartDeps): Chart {
  return makeChart(holder, (color) => sparkOptions(holder, spec, color), deps);
}

/** A large chart with axes in `holder`. */
export function timeChart(holder: HTMLElement, spec: TimeSpec, deps = liveChartDeps): Chart {
  return makeChart(holder, (color) => timeOptions(holder, spec, color), deps);
}
