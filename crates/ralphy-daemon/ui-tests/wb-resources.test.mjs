// Unit tests for assets/ui/wb-resources.ts, the Resources tab of a machine:
// "Expand" in the load summary opens it once per machine, its Performance
// list shows CPU and memory with a sparkline each, and it takes the whole
// canvas. The bindings run from the markup of the two parts; the readings
// are the golden meter frame (fixtures/machine-meter.json); the charts draw
// with a fake uPlot class that the fake loader hands back.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { MODULE_COMPONENTS } from "./harness-components.mjs";
import { wbResources } from "../assets/ui/wb-resources.ts";

const PART = "wb-resources.part.html";
const SUMMARY_PART = "wb-machine-summary.part.html";

const LOCAL = { key: "local", daemon: "", local: true, header: true, environment: "Windows 11", rows: [] };
const PEER = { key: "01XYZ", daemon: "01XYZ", local: false, header: true, environment: "Ubuntu", rows: [] };

// The value of `attr` on the first tag of `markup` whose class list has `cls`.
function binding(markup, cls, attr) {
  const tag = markup.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr.replaceAll(/[$]/gu, "\\$&")}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// A scope that adds the `x-for` and magic names of a row to a component's scope.
function withLocals(scope, locals) {
  return new Proxy(locals, {
    get: (own, k) => (k in own ? own[k] : scope[k]),
    has: (own, k) => k in own || k in scope,
  });
}

// A uPlot class that records each chart made, and the steps of a chart that
// hand it back, with every holder on screen.
function fakeCharts() {
  const made = [];
  class FakePlot {
    constructor(opts, data, target) {
      Object.assign(this, { opts, data, target });
      made.push(this);
    }
    setData(data) {
      this.data = data;
    }
    destroy() {
      this.ended = true;
    }
  }
  const deps = {
    load: () => Promise.resolve({ ok: true, module: { default: FakePlot } }),
    style() {},
    computed: () => ({ getPropertyValue: () => " #e8d9a8" }),
    shown: () => true,
    onShown: () => () => {},
  };
  return { made, deps };
}

// A page with the stores, the tab store listening, and a viewer that records
// what it was told to paint. The test calls `restore` when it ends.
function resourcesPage() {
  const loaded = loadShell({ window: fakeWindow() });
  const { state, window } = loaded;
  window.WBView = { patch() {}, read: () => null };
  const painted = [];
  const real = globalThis.WBViewer;
  globalThis.WBViewer = {
    setActive: (id, slot) => painted.push([id, slot ?? null]),
    width: () => 1280,
    open() {},
    close() {},
    jumpTo() {},
    find() {},
    repath() {},
  };
  state.$store.tabs.init();
  const expand = (g) => runIn({ $store: state.$store, g }, binding(partMarkup(SUMMARY_PART), "machine-summary-expand", "@click"));
  const restore = async () => {
    await new Promise((r) => {
      setImmediate(r);
    });
    globalThis.WBViewer = real;
  };
  return { loaded, state, painted, expand, restore };
}

// The component, built with the fake chart steps.
function resourcesComponent(page, deps) {
  const real = MODULE_COMPONENTS.wbResources;
  MODULE_COMPONENTS.wbResources = () => wbResources(deps);
  try {
    return loadComponent("wbResources", { from: page.loaded }).scope;
  } finally {
    MODULE_COMPONENTS.wbResources = real;
  }
}

const resourcesTabs = (state) => state.$store.tabs.tabs.filter((t) => t.kind === "resources").map((t) => [t.id, t.title]);

test("Expand opens one Resources tab per machine", async () => {
  const page = resourcesPage();
  try {
    page.expand(LOCAL);
    page.expand(LOCAL);
    assert.deepEqual(resourcesTabs(page.state), [["resources:local", "Resources · Windows 11"]], "one tab for two Expands");
    assert.equal(page.state.$store.tabs.active, "resources:local");

    page.expand(PEER);
    assert.deepEqual(resourcesTabs(page.state), [
      ["resources:local", "Resources · Windows 11"],
      ["resources:01XYZ", "Resources · Ubuntu"],
    ]);
    assert.equal(page.state.$store.tabs.active, "resources:01XYZ");
  } finally {
    await page.restore();
  }
});

test("the Performance list shows CPU and memory with a sparkline each", async () => {
  const page = resourcesPage();
  try {
    page.state.$store.machine.take(fixture("machine-meter"));
    page.expand(LOCAL);
    const charts = fakeCharts();
    const tab = resourcesComponent(page, charts.deps);
    const markup = partMarkup(PART);
    assert.equal(Boolean(valueIn(tab, binding(markup, "resources-tab", "x-show"))), true, "the tab shows");

    const list = markup.match(/x-for="item in ([^"]*)"/u);
    assert.ok(list, "the list reads its items");
    const items = valueIn(tab, list[1]);
    const text = (item, cls) => valueIn(withLocals(tab, { item }), binding(markup, cls, "x-text"));
    assert.deepEqual(
      items.map((item) => [text(item, "resources-item-name"), text(item, "resources-item-value"), text(item, "resources-item-detail")]),
      [
        ["CPU", "37 %", ""],
        ["Memory", "38 %", "6.0 of 16.0 GB"],
      ],
    );

    const draw = binding(markup, "resources-spark", "x-effect");
    const holders = items.map((item) => {
      const holder = { clientWidth: 70, clientHeight: 30, textContent: "", isConnected: true };
      runIn(withLocals(tab, { item, $el: holder }), draw);
      return holder;
    });
    await new Promise((r) => {
      setImmediate(r);
    });
    assert.equal(charts.made.length, 2, "a sparkline for each item");
    assert.deepEqual(
      charts.made.map((c) => [c.target, c.data[1]]),
      [
        [holders[0], [37]],
        [holders[1], [38]],
      ],
      "each draws its own reading",
    );

    holders[0].isConnected = false;
    tab.drawSpark(holders[1], items[1]);
    assert.deepEqual(charts.made.map((c) => c.ended === true), [true, false], "a row that left ends its chart");
  } finally {
    await page.restore();
  }
});

test("a Resources tab takes the whole canvas", async () => {
  const page = resourcesPage();
  try {
    const tabs = page.state.$store.tabs;
    page.state.$store.projects.setOpen("o/r");
    tabs.openTab({ project: "o/r", path: "a.js", title: "a.js", ftype: "code", content: "x", checkout: null });
    tabs.pinTab("file:o/r:a.js");
    page.expand(LOCAL);
    assert.deepEqual(page.painted.at(-1), [null, null], "no pane, and none beside it");
  } finally {
    await page.restore();
  }
});
