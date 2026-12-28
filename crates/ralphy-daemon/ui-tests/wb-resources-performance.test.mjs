// Unit tests for the Performance sub-tab of the Resources tab (assets/ui/wb-resources.ts,
// wb-resources-performance.ts) and the disks and network of the load summary
// (wb-machine-store.ts). The bindings run from the markup of the parts; the
// frames are the golden `machine.detail` frame (fixtures/machine-detail.json)
// pushed on a fake page socket; the charts draw with a fake uPlot class.
import { keep } from "../assets/ui/wb-resources-performance.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { MODULE_COMPONENTS } from "./harness-components.mjs";
import { commandBytes, onChannel, pageSockets } from "./wb-daemon-fixture.mjs";
import { wbResources } from "../assets/ui/wb-resources.ts";

const PART = "wb-resources.part.html";
const SUMMARY_PART = "wb-machine-summary.part.html";
const METER_PART = "wb-machine-meter.part.html";

const LOCAL = { key: "local", daemon: "", local: true, header: true, environment: "Windows 11", rows: [] };
const PEER = { key: "01XYZ", daemon: "01XYZ", local: false, header: true, environment: "Ubuntu", rows: [] };
const GIB = 1024 ** 3;

// The value of `attr` on the first tag of `markup` whose class list has `cls`.
function binding(markup, cls, attr) {
  const tag = markup.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr.replaceAll(/[$]/gu, "\\$&")}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// The list an `x-for="<name> in <list>"` of `markup` reads.
function listOf(markup, name) {
  const found = markup.match(new RegExp(`x-for="${name} in ([^"]*)"`, "u"));
  assert.ok(found, `the markup lists ${name}`);
  return found[1];
}

// A scope that adds the `x-for` and magic names of a row to a component's
// scope; a method run through it writes to the component, as in Alpine.
function withLocals(scope, locals) {
  return new Proxy(locals, {
    get: (own, k) => (k in own ? own[k] : scope[k]),
    set: (own, k, v) => {
      if (k in own) own[k] = v;
      else scope[k] = v;
      return true;
    },
    has: (own, k) => k in own || k in scope,
  });
}

// A uPlot class that records each chart made, and the steps of a chart that hand it back.
function fakeCharts() {
  const made = [];
  class FakePlot {
    constructor(opts, data, target) {
      Object.assign(this, { opts, data, target, ended: false });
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

const settle = () =>
  new Promise((r) => {
    setImmediate(r);
  });

// The `channel.open` payloads of the `detail` level the page sent on `ws`.
const detailOpens = (ws) =>
  ws.sent
    .filter((f) => f.channel === 0 && f.verb === "channel.open" && f.payload.kind === "machine")
    .map((f) => f.payload)
    .filter((p) => p.level === "detail");

// A `machine.detail` frame of the daemon on `channel`.
function pushDetail(ws, channel, payload) {
  ws.onmessage({ data: onChannel(channel, commandBytes({ id: 0, verb: "machine.detail", payload })).buffer });
}

// The golden frame, changed by `change`.
function detailWith(change = () => {}) {
  const frame = fixture("machine-detail");
  change(frame);
  return frame;
}

// A file viewer that paints nothing; the result puts the real one back.
function stubViewer() {
  const real = globalThis.WBViewer;
  globalThis.WBViewer = {
    setActive() {},
    width: () => 1280,
    open() {},
    close() {},
    jumpTo() {},
    find() {},
    repath() {},
  };
  return async () => {
    await settle();
    globalThis.WBViewer = real;
  };
}

// A page with a Resources tab of `g` open, its component, the fake socket,
// and the charts. `follow` runs the tab's effect that holds its channel.
function performancePage(g = LOCAL) {
  const sockets = pageSockets();
  const loaded = loadShell({ window: fakeWindow() });
  const { state, window } = loaded;
  window.WBDaemon = sockets.d;
  window.WBView = { patch() {}, read: () => null };
  const restore = stubViewer();
  state.$store.tabs.init();
  state.$store.machine.take(fixture("machine-meter"));
  runIn({ $store: state.$store, g }, binding(partMarkup(SUMMARY_PART), "machine-summary-expand", "@click"));
  const charts = fakeCharts();
  const real = MODULE_COMPONENTS.wbResources;
  MODULE_COMPONENTS.wbResources = () => wbResources(charts.deps);
  let tab;
  try {
    tab = loadComponent("wbResources", { from: loaded }).scope;
  } finally {
    MODULE_COMPONENTS.wbResources = real;
  }
  const markup = partMarkup(PART);
  const follow = () => sockets.withFakes(() => runIn(tab, binding(markup, "resources-tab", "x-effect")));
  follow();
  const ws = sockets.sockets[0];
  sockets.open(ws);
  const channel = () => {
    const ids = ws.sent.filter((f) => f.channel === 0 && f.verb === "channel.open" && f.payload.level === "detail");
    return ids.at(-1).payload.channel;
  };
  const push = (payload) => pushDetail(ws, channel(), payload);
  return { state, tab, markup, charts, ws, follow, push, channel, restore };
}

// The rows of the item list: [key, name, value, detail, title].
function itemRows(page) {
  const { tab, markup } = page;
  const text = (item, cls) => valueIn(withLocals(tab, { item }), binding(markup, cls, "x-text"));
  return valueIn(tab, listOf(markup, "item")).map((item) => ({
    item,
    name: text(item, "resources-item-name"),
    value: text(item, "resources-item-value"),
    detail: text(item, "resources-item-detail"),
    title: valueIn(withLocals(tab, { item }), binding(markup, "resources-item", ":title")),
  }));
}

// A click on the row of the item named `name`.
function clickItem(page, name) {
  const row = itemRows(page).find((r) => r.name === name);
  assert.ok(row, `the list has ${name}`);
  runIn(withLocals(page.tab, { item: row.item }), binding(page.markup, "resources-item", "@click"));
}

// The range buttons: their labels, and a click on one by its label.
function rangeLabels(page) {
  const { tab, markup } = page;
  return valueIn(tab, listOf(markup, "r")).map((r) => valueIn(withLocals(tab, { r }), binding(markup, "resources-range", "x-text")));
}
function clickRange(page, label) {
  const { tab, markup } = page;
  const r = valueIn(tab, listOf(markup, "r")).find((x) => valueIn(withLocals(tab, { r: x }), binding(markup, "resources-range", "x-text")) === label);
  assert.ok(r, `a range button ${label}`);
  runIn(withLocals(tab, { r }), binding(markup, "resources-range", "@click"));
}

// The stat row: label -> [value, unit, title, note].
function statRow(page) {
  const { tab, markup } = page;
  const read = (s, cls, attr) => valueIn(withLocals(tab, { s }), binding(markup, cls, attr));
  return Object.fromEntries(
    valueIn(tab, listOf(markup, "s")).map((s) => [
      read(s, "resources-stat-label", "x-text"),
      [
        read(s, "resources-stat-value", "x-text"),
        read(s, "resources-stat-unit", "x-text"),
        read(s, "resources-stat", ":title"),
        read(s, "resources-stat-note", "x-text"),
      ],
    ]),
  );
}

// The large chart drawn in a new holder: the chart the fake made there.
async function drawLarge(page) {
  const holder = { clientWidth: 800, clientHeight: 240, textContent: "" };
  runIn(withLocals(page.tab, { $el: holder }), binding(page.markup, "resources-chart", "x-effect"));
  await settle();
  const chart = page.charts.made.filter((c) => c.target === holder && !c.ended).at(-1);
  assert.ok(chart, "a large chart in its holder");
  return chart;
}

test("selecting an item shows its large chart and numbers", async () => {
  const page = performancePage();
  try {
    page.push(
      detailWith((f) => {
        f.disks.splice(1);
        delete f.volumes[0].disks;
      }),
    );
    clickItem(page, "Disk C:");
    const head = (cls) => valueIn(page.tab, binding(page.markup, cls, "x-text"));
    assert.equal(head("resources-title"), "Disk C:");
    assert.equal(head("resources-model"), "Disk 0 · Disk model");

    const chart = await drawLarge(page);
    assert.deepEqual(chart.opts.series.slice(1).map((s) => s.label), ["Read", "Write"]);
    assert.deepEqual(chart.data, [[1766400000], [1024], [2048]], "read and write in KB/s");

    const stats = statRow(page);
    assert.deepEqual(stats.Busy.slice(0, 2), ["25", "%"]);
    assert.deepEqual(stats.Read.slice(0, 2), ["1.0", "MB/s"]);
    assert.deepEqual(stats.Write.slice(0, 2), ["2.0", "MB/s"]);
    assert.deepEqual(stats["Used on C:"], ["384.0", "GB", "", "Of 512.0 GB, 128.0 GB free"], "an older peer: the one disk holds every volume");
  } finally {
    await page.restore();
  }
});

const moreButton = ({ tab, markup }) => ({
  text: valueIn(tab, binding(markup, "resources-more", "x-text")),
  click: () => runIn(tab, binding(markup, "resources-more", "@click")),
});

test("the range buttons offer 1 h and 24 h only for CPU and memory", async () => {
  const page = performancePage();
  try {
    page.push(detailWith());
    const names = () => itemRows(page).map((r) => r.name);
    const inUse = ["CPU", "Memory", "GPU", "Ethernet", "Disk 0", "Disk C:"];
    assert.deepEqual(names(), inUse, "every GPU and disk, and the interface with an address");
    assert.equal(moreButton(page).text, "+1 interface with no address");
    moreButton(page).click();
    assert.deepEqual(names(), inUse.toSpliced(4, 0, "Wi-Fi"), "and the other one on request");
    assert.equal(moreButton(page).text, "");
    const both = ["60 s", "5 min", "1 h", "24 h"];
    const short = ["60 s", "5 min"];
    for (const [name, ranges] of [["CPU", both], ["Memory", both], ["Disk 0", short], ["Ethernet", short]]) {
      clickItem(page, name);
      assert.deepEqual(rangeLabels(page), ranges, name);
    }

    clickItem(page, "CPU");
    clickRange(page, "24 h");
    clickItem(page, "Disk C:");
    const on = valueIn(page.tab, listOf(page.markup, "r")).filter((r) => r.on).map((r) => r.label);
    assert.deepEqual(on, ["60 s"], "a disk falls back to 60 s");
  } finally {
    await page.restore();
  }
});

test("the 24 h chart draws the mean and the peak of each minute", async () => {
  const page = performancePage();
  try {
    page.push(detailWith());
    clickItem(page, "CPU");
    clickRange(page, "24 h");
    const chart = await drawLarge(page);
    assert.deepEqual(chart.opts.series.slice(1).map((s) => s.label), ["Mean", "Peak"]);
    assert.deepEqual(chart.data, [[1766400000], [30], [40]], "one minute: its mean, then its peak");
    assert.deepEqual(chart.opts.scales.y.range, [0, 100]);

    clickItem(page, "Memory");
    const memory = await drawLarge(page);
    assert.deepEqual(memory.data, [[1766400000], [null], [null]], "a minute not known is a gap");
  } finally {
    await page.restore();
  }
});

test("an unknown value shows a dash with its reason as tooltip", async () => {
  const page = performancePage();
  try {
    page.push(detailWith());
    moreButton(page).click();
    const rows = itemRows(page);
    const disk = rows.find((r) => r.name === "Disk C:");
    assert.equal(disk.title, "Waiting for the second reading");
    assert.match(disk.detail, /^— busy/u);
    const wifi = rows.find((r) => r.name === "Wi-Fi");
    assert.equal(wifi.value, "↑ 4.0 KB/s · ↓ —");
    assert.equal(wifi.title, "Waiting for the second reading");

    clickItem(page, "Disk C:");
    let stats = statRow(page);
    assert.deepEqual(stats.Busy, ["—", "", "Waiting for the second reading", ""]);

    clickItem(page, "CPU");
    stats = statRow(page);
    assert.deepEqual(stats.Processes, ["312", "", "", ""], "threads not known leave no line");

    clickItem(page, "Wi-Fi");
    stats = statRow(page);
    assert.deepEqual(stats.Received, ["—", "", "Waiting for the second reading", ""]);
    for (const [label, [value]] of Object.entries(stats)) assert.notEqual(value, "0", label);
  } finally {
    await page.restore();
  }
});

test("the last hour moves on while the tab stays open", () => {
  const at = 1_766_400_000_000;
  const hour = { at: [at - 3_600_000, at - 5000], cpu: [90, 20], memory: [80, 10] };
  const first = detailWith((f) => Object.assign(f, { at, cpu: 30, history: { ...f.history, hour } }));
  const later = (ms, cpu) => detailWith((f) => Object.assign(f, { at: at + ms, cpu, history: undefined }));
  let kept = keep({ frames: [], history: null }, first);
  assert.deepEqual(kept.history.hour.cpu, [90, 20]);
  for (const frame of [later(1000, 70), later(5000, 50), later(400_000, 40)]) kept = keep(kept, frame);
  assert.deepEqual(kept.history.hour.at, [at - 5000, at, at + 5000], "one point every 5 s, none over an hour old");
  assert.deepEqual(kept.history.hour.cpu, [20, 30, 50]);
  assert.deepEqual(kept.frames.map((f) => f.cpu), [40], "the page keeps 5 minutes");
});

test("a line under each CPU and memory number explains it", async () => {
  const page = performancePage();
  try {
    page.push(
      detailWith((f) => {
        f.cpu = 7;
        f.uptime = { processes: 367, threads: 5240, seconds: 8 * 86400 + 21 * 3600 + 59, unknown: {} };
        f.history.hour.memory = [30, 38, null];
        f.commit = { used: 33 * GIB, limit: 40 * GIB };
      }),
    );
    clickItem(page, "CPU");
    const cpu = statRow(page);
    assert.deepEqual(Object.keys(cpu), ["CPU in use", "Processes", "Up time"]);
    assert.deepEqual(cpu["CPU in use"], ["7", "%", "", "Highest in the last hour: 40 %"]);
    assert.deepEqual(cpu.Processes, ["367", "", "", "5,240 threads in total"]);
    assert.equal(cpu["Up time"][0], "8d 21h");
    assert.match(cpu["Up time"][3], /^Since 1[34]\/12, \d\d:\d\d$/u);

    clickItem(page, "Memory");
    const memory = statRow(page);
    assert.deepEqual(memory["In use"], ["6.0", "GB", "", "Of 16.0 GB. Highest in the last hour: 38 %"]);
    assert.deepEqual(memory["Reserved memory"], ["33.0", "GB", "", "Of 40.0 GB, RAM and page file"]);
  } finally {
    await page.restore();
  }
});

test("the summary shows the disks and the network", () => {
  const sockets = pageSockets();
  const { state, window } = loadShell();
  window.WBDaemon = sockets.d;
  const scope = { $store: state.$store, g: LOCAL };
  const meter = partMarkup(METER_PART);
  sockets.withFakes(() => runIn(scope, binding(meter, "machine-meter", "x-init")));
  const ws = sockets.sockets[0];
  sockets.open(ws);
  sockets.push(ws, "machine", "machine.meter", fixture("machine-meter"));

  runIn(scope, binding(meter, "machine-meter", "@click"));
  const opens = detailOpens(ws);
  assert.equal(opens.length, 1, "the open summary reads its disks and network");
  assert.deepEqual([opens[0].daemon, opens[0].view], [null, "summary"]);

  const frame = detailWith((f) => {
    f.view = "summary";
    for (const k of ["cpu", "memory", "commit", "swap", "uptime", "history"]) delete f[k];
    f.network[1].received = 4096;
    f.network[1].unknown = {};
    f.volumes = [
      { mount: "C:", total: 512 * GIB, free: 128 * GIB, unknown: {} },
      { mount: "D:", total: 1000 * GIB, free: 900 * GIB, unknown: {} },
    ];
  });
  pushDetail(ws, opens[0].channel, frame);

  const summary = partMarkup(SUMMARY_PART);
  const rows = valueIn(scope, listOf(summary, "row"));
  const read = (row, cls) => valueIn({ row }, binding(summary, cls, "x-text"));
  const shown = rows.map((row) => [read(row, "machine-summary-label"), read(row, "machine-summary-value"), read(row, "machine-summary-detail")]);
  assert.deepEqual(shown, [
    ["CPU", "37 %", ""],
    ["Memory", "38 %", "6.0 of 16.0 GB"],
    ["GPU", "18 %", ""],
    ["Network", "↑ 8.0 KB/s · ↓ 12.0 KB/s", ""],
    ["Disk C:", "75 %", "128.0 GB free"],
    ["Disk D:", "10 %", "900.0 GB free"],
  ]);

  runIn(scope, binding(meter, "machine-meter", "@click"));
  const closed = ws.sent.filter((f) => f.verb === "channel.close").map((f) => f.payload.channel);
  assert.deepEqual(closed, [opens[0].channel], "closing the summary ends its reads");
});

test("each view says how often it updates", async () => {
  const page = performancePage();
  try {
    assert.equal(valueIn(page.tab, binding(page.markup, "resources-every", "x-text")), "Every 1 s");
    const every = partMarkup(SUMMARY_PART).match(/class="machine-summary-every"[^>]*>([^<]*)</u);
    assert.ok(every, "the summary says its rhythm");
    assert.equal(every[1], "every 5 s");
  } finally {
    await page.restore();
  }
});

test("the detail subscription follows the sub-tab", async () => {
  const page = performancePage();
  try {
    const opens = detailOpens(page.ws);
    assert.equal(opens.length, 1, "one detail channel for the tab");
    assert.deepEqual([opens[0].daemon, opens[0].view], [null, "performance"]);
    const on = opens[0].channel;
    const views = () => page.ws.sent.filter((f) => f.channel === on && f.verb === "view").map((f) => f.payload.view);

    page.tab.setSubTab("top");
    page.follow();
    assert.equal(views().length, 1, "leaving Performance sends the view frame");
    assert.notEqual(views()[0], "performance");
    page.tab.setSubTab("performance");
    page.follow();
    assert.equal(views().at(-1), "performance");
    assert.equal(detailOpens(page.ws).length, 1, "the same channel");

    page.state.$store.tabs.closeTab("resources:local");
    page.follow();
    const closed = page.ws.sent.filter((f) => f.verb === "channel.close").map((f) => f.payload.channel);
    assert.deepEqual(closed, [on], "closing the tab closes the detail channel");
  } finally {
    await page.restore();
  }
});

test("a machine attention request opens the Resources tab", async () => {
  const { state, window } = loadShell({ window: fakeWindow() });
  window.WBView = { patch() {}, read: () => null };
  const restore = stubViewer();
  state.$store.projects.fleetThis = { daemon_id: "01ME", daemon_name: "anvil", environment: "Windows 11", os: "windows" };
  state.$store.projects.fleetPeers = [
    { daemon_id: "01XYZ", name: "box", avatar: "", environment: "Ubuntu", os: "linux", state: "reachable", diagnosis: "" },
  ];
  state.$store.tabs.init();
  state.$store.machine.init();
  const open = (daemon) => window.dispatchEvent(new CustomEvent("workbench:machine-open", { detail: { daemon } }));

  open(PEER.daemon);
  assert.equal(state.$store.tabs.active, "resources:01XYZ");
  open(null);
  assert.equal(state.$store.tabs.active, "resources:local");
  const tabs = state.$store.tabs.tabs.filter((t) => t.kind === "resources").map((t) => [t.id, t.title]);
  assert.deepEqual(tabs, [
    ["resources:01XYZ", "Resources · Ubuntu"],
    ["resources:local", "Resources · Windows 11"],
  ]);
  await restore();
});

test("a click on an item shows its chart in a narrow tab, and All shows the list again", async () => {
  const page = performancePage();
  try {
    const shows = () => valueIn(page.tab, binding(page.markup, "resources-body", ":class"));
    assert.equal(shows(), "", "the tab opens on the list");
    clickItem(page, "Memory");
    assert.equal(shows(), "has-detail");
    runIn(page.tab, binding(page.markup, "resources-back", "@click"));
    assert.equal(shows(), "");
  } finally {
    await page.restore();
  }
});
