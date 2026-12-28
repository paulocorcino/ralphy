// Unit tests for assets/ui/wb-chart.ts, the one module that draws with uPlot:
// the colors come from the design tokens, an update reuses the chart, a
// hidden chart waits, and a failed load shows the loader's text. The library
// is a fake uPlot class that the fake loader hands back.
import { test } from "node:test";
import assert from "node:assert/strict";
import { UPLOT_PATH, sparkline, timeChart } from "../assets/ui/wb-chart.ts";
import { inLocale } from "./browser-locale.mjs";
import { axisTimes } from "../assets/ui/wb-time.ts";
import { VENDOR_FAILURE_TEXT } from "../assets/ui/wb-vendor-load.ts";

// The tokens as `getComputedStyle` gives them: with the space after the colon.
const TOKENS = {
  "--console-text": " #e8d9a8",
  "--console-bg": " #2b2410",
  "--text-muted": " #a49c91",
  "--border": " #4c4239",
  "--border-focus": " #7a6d5f",
};

// A uPlot class that records each chart made and each `setData`.
function fakeUplot() {
  const made = [];
  class FakePlot {
    constructor(opts, data, target) {
      this.opts = opts;
      this.data = data;
      this.target = target;
      this.sets = [];
      this.sizes = [];
      made.push(this);
    }
    setData(data) {
      this.sets.push(data);
    }
    setSize(size) {
      this.sizes.push(size);
    }
    destroy() {
      this.destroyed = true;
    }
  }
  return { made, module: { default: FakePlot } };
}

// The steps of a chart, with the holder shown or hidden by `screen.shown`.
function chartDeps(load) {
  const screen = { shown: true, onShown: [], paths: [], styled: 0 };
  const deps = {
    load: (path) => {
      screen.paths.push(path);
      return load();
    },
    style: () => {
      screen.styled += 1;
    },
    computed: () => ({ getPropertyValue: (name) => TOKENS[name] ?? "" }),
    shown: () => screen.shown,
    onShown: (_holder, fn) => {
      screen.onShown.push(fn);
      return () => {};
    },
  };
  const show = () => {
    screen.shown = true;
    for (const fn of screen.onShown) fn();
  };
  return { deps, screen, show };
}

const holder = () => ({ clientWidth: 72, clientHeight: 32, textContent: "" });
const settle = () =>
  new Promise((resolve) => {
    setTimeout(resolve, 0);
  });
const DATA = [
  [1, 2, 3],
  [10, null, 30],
];

test("a sparkline takes its colors from the design tokens", async () => {
  const uplot = fakeUplot();
  const { deps, screen } = chartDeps(() => Promise.resolve({ ok: true, module: uplot.module }));
  const chart = sparkline(holder(), { stroke: "--console-text", fill: "--console-bg" }, deps);
  chart.update(DATA);
  await settle();
  assert.deepEqual(screen.paths, [UPLOT_PATH]);
  assert.equal(screen.styled, 1, "the library's stylesheet is added with it");
  assert.equal(uplot.made.length, 1);
  const line = uplot.made[0].opts.series[1];
  assert.equal(line.stroke, "#e8d9a8");
  assert.equal(line.fill, "#2b2410");
});

test("a chart update replaces its data and makes no new chart", async () => {
  const uplot = fakeUplot();
  const { deps } = chartDeps(() => Promise.resolve({ ok: true, module: uplot.module }));
  const spec = { series: [{ label: "CPU", stroke: "--console-text", fill: "--console-bg" }] };
  const chart = timeChart(holder(), spec, deps);
  chart.update(DATA);
  await settle();
  const next = [
    [1, 2, 3, 4],
    [10, null, 30, 40],
  ];
  chart.update(next);
  assert.equal(uplot.made.length, 1, "one chart");
  assert.deepEqual(uplot.made[0].sets, [next]);
  assert.equal(uplot.made[0].opts.axes[0].stroke, "#a49c91", "the axis text is a token too");
  const ticks = uplot.made[0].opts.axes[0].values(null, [60, 120], 0, 90, 60);
  assert.deepEqual(
    ticks,
    axisTimes([60_000, 120_000], 60_000),
    "the times are those of wb-time.ts",
  );
});

test("a chart follows the size of its holder", async () => {
  const uplot = fakeUplot();
  const { deps, show } = chartDeps(() => Promise.resolve({ ok: true, module: uplot.module }));
  const box = holder();
  const chart = sparkline(box, { stroke: "--console-text", fill: "--console-bg" }, deps);
  chart.update(DATA);
  await settle();
  show();
  assert.deepEqual(uplot.made[0].sizes, [], "the same size draws nothing again");
  box.clientWidth = 50;
  show();
  assert.deepEqual(uplot.made[0].sizes, [{ width: 50, height: 32 }]);
});

test("a hidden chart draws nothing until it shows", async () => {
  const uplot = fakeUplot();
  const { deps, screen, show } = chartDeps(() =>
    Promise.resolve({ ok: true, module: uplot.module }),
  );
  screen.shown = false;
  const chart = sparkline(holder(), { stroke: "--console-text", fill: "--console-bg" }, deps);
  chart.update(DATA);
  await settle();
  assert.equal(uplot.made.length, 0, "no chart while hidden");

  show();
  assert.equal(uplot.made.length, 1, "it draws when it shows");
  assert.deepEqual(uplot.made[0].data, DATA);

  screen.shown = false;
  const later = [[1], [5]];
  chart.update(later);
  assert.deepEqual(uplot.made[0].sets, [], "an update while hidden draws nothing");
  show();
  assert.deepEqual(uplot.made[0].sets, [later], "the last data draws when it shows");
});

test("a chart whose library fails to load shows the failure text", async () => {
  const { deps } = chartDeps(() => Promise.resolve({ ok: false, text: VENDOR_FAILURE_TEXT }));
  const at = holder();
  const chart = sparkline(at, { stroke: "--console-text", fill: "--console-bg" }, deps);
  chart.update(DATA);
  await settle();
  assert.equal(at.textContent, VENDOR_FAILURE_TEXT);
});

test("the times under a chart are those of the page", async () => {
  const ticks = [1_800_000_000, 1_800_000_030];
  const one = [{ stroke: "--console-text" }];
  for (const spec of [{ series: one }, { series: one, units: { left: "%", right: " MB" } }]) {
    const uplot = fakeUplot();
    const { deps } = chartDeps(() => Promise.resolve({ ok: true, module: uplot.module }));
    timeChart(holder(), spec, deps).update(DATA);
    await settle();
    const shown = uplot.made[0].opts.axes[0].values(null, ticks, 0, 90, 30);
    assert.deepEqual(
      shown,
      axisTimes(
        ticks.map((at) => at * 1000),
        30_000,
      ),
    );
  }
});

test("a time chart takes a second scale on the right", async () => {
  const uplot = fakeUplot();
  const { deps } = chartDeps(() => Promise.resolve({ ok: true, module: uplot.module }));
  const spec = {
    series: [
      { stroke: "--console-text", fill: "--console-bg" },
      { stroke: "--border-focus", side: "right" },
    ],
    units: { left: "%", right: " MB" },
  };
  timeChart(holder(), spec, deps).update(DATA);
  await settle();
  const { series, axes, scales } = uplot.made[0].opts;
  assert.equal(series[1].scale, undefined);
  assert.equal(series[2].scale, "right");
  assert.equal(series[2].fill, undefined, "a line with no fill token has no color under it");
  assert.equal(axes.length, 3);
  assert.deepEqual([axes[2].scale, axes[2].side], ["right", 1]);
  assert.deepEqual(axes[1].values(null, [0, 10]), ["0%", "10%"]);
  assert.deepEqual(axes[2].values(null, [200]), ["200 MB"]);
  const portuguese = inLocale("pt-BR", () => axes[2].values(null, [2.5, 1500]));
  assert.deepEqual(portuguese, ["2,5 MB", "1.500 MB"]);
  assert.equal(scales.right.range(null, null, 400)[0], 0, "both scales start at 0");
  assert.equal(scales.y.range(null, null, 20)[0], 0);
});
