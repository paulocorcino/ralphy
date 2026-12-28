// Unit tests for the Stats tab of a container and for the CPU line of its row: the five minutes
// of load (assets/ui/wb-containers-load.ts, wb-containers-sparks.ts, wb-containers-stats.ts).
// The frames are the golden `containers-load`, given to the tab as its channel does; the bindings
// run from wb-containers.part.html and wb-containers-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, runIn, valueIn } from "./harness.mjs";
import { MODULE_COMPONENTS } from "./harness-components.mjs";
import { wbContainers } from "../assets/ui/wb-containers.ts";
import { wbContainersStats } from "../assets/ui/wb-containers-stats.ts";
import { loadHistory } from "../assets/ui/wb-containers-sparks.ts";
import { LIST, PANE, binding, openPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const START = fixture("containers-load").at_ms;
const [OTHER, DB] = fixture("containers-load").engines[0].containers.map((c) => c.id);

// The golden frame `seconds` after the first one, with `change` on the load of `shop-db-1`.
function frame(seconds, change = {}) {
  const next = fixture("containers-load");
  next.at_ms = START + seconds * 1000;
  Object.assign(next.engines[0].containers[1], change);
  return next;
}

// Chart steps that record the charts made and the data each got.
function chartSteps() {
  const made = [];
  let loads = 0;
  class Plot {
    constructor(opts, data) {
      this.data = data;
      made.push(this);
    }
    setData(data) {
      this.data = data;
    }
    setSize() {}
    destroy() {
      this.gone = true;
    }
  }
  const deps = {
    load: () => {
      loads += 1;
      return Promise.resolve({ ok: true, module: { default: Plot } });
    },
    style: () => {},
    computed: () => ({ getPropertyValue: () => "#000" }),
    shown: () => true,
    onShown: () => () => {},
  };
  return { deps, made, loads: () => loads };
}

const holder = () => ({ clientWidth: 100, clientHeight: 20, textContent: "", isConnected: true });

// The page with the pane on `shop-db-1` and the Stats component nested in it.
async function statsPage(t, { list, rows = chartSteps(), charts = chartSteps() } = {}) {
  const real = { ...MODULE_COMPONENTS };
  t.after(() => Object.assign(MODULE_COMPONENTS, real));
  MODULE_COMPONENTS.wbContainers = () => wbContainers(loadHistory(rows.deps));
  MODULE_COMPONENTS.wbContainersStats = () => wbContainersStats(charts.deps);
  const page = await openPage(t);
  const stats = page.nest("wbContainersStats", "containers-stats");
  if (list !== undefined) page.list = list;
  page.front();
  await page.tab.load();
  await page.select("shop-db-1");
  const give = async (...frames) => {
    for (const one of frames) page.tab.sample(one);
    await flush();
  };
  const show = async () => {
    runIn(page.pane, binding(PANE, "containers-tab-stats", "@click"));
    await flush();
  };
  const shown = (cls) => Boolean(valueIn(stats, binding(PANE, cls, "x-show")));
  // The space between a number and its unit does not break.
  const tile = (key) => {
    const one = valueIn(stats, "tiles()").find((each) => each.key === key);
    return { ...one, value: one.value.replaceAll("\u00A0", " ") };
  };
  return Object.assign(page, { stats, give, show, shown, tile, rows, charts });
}

test("a container keeps five minutes of load", async (t) => {
  const page = await statsPage(t);
  await page.give(...Array.from({ length: 70 }, (_, at) => frame(at * 5)));
  await page.show();
  const times = () => valueIn(page.stats, "points()").map((p) => (p.at - START) / 1000);
  assert.equal(times().length, 60);
  assert.deepEqual([times()[0], times().at(-1)], [50, 345]);
  // After a pause the oldest are gone by their age, and the chart has a gap.
  await page.give(frame(500));
  assert.equal(times().length, 30);
  runIn(withLocals(page.stats, { $el: holder() }), binding(PANE, "containers-load-chart", "x-effect"));
  await flush();
  const [, cpu] = page.charts.made[0].data;
  assert.equal(cpu.length, 31);
  assert.equal(cpu.at(-2), null, "a gap where samples are missing");

  // A container that the list no longer has leaves the page.
  page.list = structuredClone(fixture("api-containers"));
  page.list.daemons[0].engines[1].containers.shift();
  await page.tab.load();
  assert.deepEqual(valueIn(page.stats, "points()"), []);
  assert.equal(page.shown("containers-tiles"), false);
});

test("network and disk show a rate", async (t) => {
  const page = await statsPage(t);
  await page.show();
  await page.give(frame(0, { net_in: 1000, net_out: 500, disk_read: 0, disk_write: 2048 }));
  assert.equal(page.tile("network").value, "— / —", "one total gives no rate");
  await page.give(frame(5, { net_in: 11_240, net_out: 500, disk_read: 5120, disk_write: 1024 }));
  assert.equal(page.tile("network").value, "2.0 KB/s / 0.0 B/s");
  assert.equal(page.tile("network").note, "11 KB / 500 B since start");
  // The write total fell: the container counts from zero again.
  assert.equal(page.tile("disk").value, "1.0 KB/s / —");
});

test("a stopped container adds no point", async (t) => {
  const page = await statsPage(t);
  await page.show();
  await page.give(frame(0));
  const stopped = frame(5);
  stopped.engines[0].containers.pop();
  await page.give(stopped);
  assert.equal(ringOf(page, DB).length, 1);
  assert.equal(ringOf(page, OTHER).length, 2, "the running one gets its point");
});

// The samples that the page keeps of the container `id` of the first engine.
function ringOf(page, id) {
  let ring;
  page.window.addEventListener("workbench:containers-load", (e) => (ring = e.detail.ring), { once: true });
  page.tab.sample({ daemon: fixture("containers-load").daemon, at_ms: START + 5000, engines: [] });
  return ring.get(`${fixture("containers-load").daemon}/11111111-2222-4333-8444-555555555555/${id}`) ?? [];
}

test("a container that stops keeps its lines and its tiles show a dash", async (t) => {
  const page = await statsPage(t);
  await page.show();
  const note = () => valueIn(page.stats, binding(PANE, "containers-stats-note", "x-text"));
  await page.give(frame(0), frame(5));
  assert.equal(page.shown("containers-stats-rhythm"), true);
  page.detail = structuredClone(fixture("api-containers-detail"));
  page.detail.container.state = "exited";
  await page.tab.load();
  await flush();
  assert.equal(note(), "The container is not running.");
  assert.equal(page.shown("containers-load-card"), true);
  assert.equal(page.shown("containers-stats-rhythm"), false);
  assert.equal(valueIn(page.stats, "points()").length, 2);
  const tiles = valueIn(page.stats, "tiles()");
  assert.equal(tiles.length, 5);
  assert.deepEqual([...new Set(tiles.map((one) => `${one.value}${one.note}${one.bar}`))], ["—"]);

  // Another one that does not run, with no line kept.
  page.stats.sample({ ring: new Map() });
  assert.equal(note(), "The container is not running.");
  assert.equal(page.shown("containers-tiles"), false);
  assert.equal(page.shown("containers-load-card"), false);
});

test("a hidden Stats tab draws nothing", async (t) => {
  const page = await statsPage(t);
  const draw = async () => {
    const spark = withLocals(page.stats, { $el: holder(), t: { key: "cpu" } });
    runIn(spark, binding(PANE, "containers-tile-spark", "x-effect"));
    runIn(withLocals(page.stats, { $el: holder() }), binding(PANE, "containers-load-chart", "x-effect"));
    await flush();
  };
  await page.give(frame(0), frame(5));
  await draw();
  assert.equal(page.charts.loads(), 0, "Overview shows: no chart and no library");
  assert.equal(page.charts.made.length, 0);
  await page.show();
  await draw();
  assert.equal(page.charts.made.length, 2);
  assert.deepEqual(page.charts.made[1].data.slice(1), [[150, 150], [64, 64]]);

  // Another container has its tile on another element, and the old line is let go.
  await draw();
  assert.equal(page.charts.made.length, 3, "the large chart stays");
  assert.deepEqual(page.charts.made.map((one) => one.gone === true), [true, false, false]);
});

test("a container with no load says why", async (t) => {
  const list = structuredClone(fixture("api-containers"));
  list.daemons[0].engines[1].limited = true;
  const page = await statsPage(t, { list });
  await page.show();
  const note = () => valueIn(page.stats, binding(PANE, "containers-stats-note", "x-text"));
  assert.equal(note(), "This engine does not give the load of its containers.");
  assert.equal(page.shown("containers-tiles"), false);
  assert.equal(page.shown("containers-load-card"), false);
});

test("a row draws its CPU as a line", async (t) => {
  const page = await statsPage(t);
  const rows = valueIn(page.tab, "hosts()")[0].engines.flatMap((e) => e.groups.flatMap((g) => g.rows));
  const draw = async (name) => {
    const c = valueIn(page.tab, "hosts()")[0]
      .engines.flatMap((e) => e.groups.flatMap((g) => g.rows))
      .find((row) => row.name === name);
    const row = withLocals(page.tab, { c, $el: holder() });
    if (valueIn(row, binding(LIST, "container-cpu-spark", "x-show"))) {
      runIn(row, binding(LIST, "container-cpu-spark", "x-effect"));
    }
    await flush();
  };
  assert.ok(rows.length > 0);
  await draw("shop-db-1");
  assert.equal(page.rows.made.length, 0, "no sample, no line");
  await page.give(frame(0), frame(5, { cpu: 600 }));
  await draw("shop-db-1");
  await draw("scratch");
  assert.equal(page.rows.made.length, 1, "an ended container has no line");
  // The engine of the golden list has 12 CPUs, so 150 % of one core is 12.5 % of it.
  assert.deepEqual(page.rows.made[0].data, [[START / 1000, START / 1000 + 5], [12.5, 50]]);
});
