// Unit tests for the GPU items of the Resources view: the Performance list and
// its ranges (wb-resources-performance.ts), the load summary (wb-machine-store.ts)
// and the GPU column of the Top consumers table (wb-resources-top.ts). The
// bindings run from the markup of the parts; the frames are the golden
// `machine.detail` frames with their `gpus` and `gpu` changed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, valueIn } from "./harness.mjs";
import { wbResourcesTop } from "../assets/ui/wb-resources-top.ts";

const MARKUP = partMarkup("wb-resources.part.html");
const SUMMARY = partMarkup("wb-machine-summary.part.html");
const LOCAL = { key: "local", daemon: "", local: true, header: true, environment: "Windows 11", rows: [] };
const GIB = 1024 ** 3;

// The value of `attr` on the first tag of `markup` whose class list has `cls`.
function bound(markup, cls, attr) {
  const tag = markup.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// A scope that adds the `x-for` names of a row to another scope.
const withRow = (scope, locals) =>
  new Proxy(locals, { get: (own, k) => (k in own ? own[k] : scope[k]), has: (own, k) => k in own || k in scope });

const gpu = (name, busy, used = GIB, total = 4 * GIB) => ({
  name,
  busy,
  memory_used: used,
  memory_total: total,
  unknown: {},
});

// The golden frame with `gpus` set (or removed when `without`), the reason of an
// empty or unknown list in `unknown.gpus`.
function frameWith(gpus, why, without = false) {
  const frame = fixture("machine-detail");
  if (without) delete frame.gpus;
  else frame.gpus = gpus;
  frame.unknown = why === undefined ? {} : { gpus: why };
  return frame;
}

// A page on the Resources tab of this machine with the frames given, and its summary open.
function pageWith(frame) {
  const loaded = loadShell({ window: fakeWindow() });
  const { state } = loaded;
  state.$store.machine.take(fixture("machine-meter"));
  state.$store.tabs.active = "resources:local";
  state.$store.machine.summaries = { local: frame };
  state.$store.machine.opened = { local: true };
  const tab = loadComponent("wbResources", { from: loaded }).scope;
  tab.take(frame);
  return { state, tab };
}

// The rows of the Performance list: [name, value, detail].
function items(page) {
  const text = (item, cls) => valueIn(withRow(page.tab, { item }), bound(MARKUP, cls, "x-text"));
  return valueIn(page.tab, "items()").map((item) => ({
    key: item.key,
    name: text(item, "resources-item-name"),
    value: text(item, "resources-item-value"),
    detail: text(item, "resources-item-detail"),
  }));
}

// The rows of the load summary: label -> [value, title].
function summary(page) {
  const scope = { $store: page.state.$store, g: LOCAL };
  const read = (row, cls, attr) => valueIn(withRow(scope, { row }), bound(SUMMARY, cls, attr));
  return valueIn(scope, "$store.machine.summaryRows(g)").map((row) => [
    read(row, "machine-summary-label", "x-text"),
    read(row, "machine-summary-value", "x-text"),
    read(row, "machine-summary-row", ":title"),
  ]);
}

test("each gpu is a performance item", () => {
  const page = pageWith(frameWith([gpu("NVIDIA GeForce RTX 3060", 18), gpu("Intel UHD Graphics", 3, GIB, null)]));
  const gpus = items(page).filter((i) => i.key.startsWith("gpu"));
  assert.deepEqual(
    gpus.map((i) => [i.name, i.value]),
    [
      ["GPU 1", "18 %"],
      ["GPU 2", "3 %"],
    ],
  );
  assert.equal(gpus[0].detail, "NVIDIA GeForce RTX 3060");
  assert.equal(new Set(gpus.map((i) => i.key)).size, 2, "each item has its own key");
  page.tab.select(gpus[1].key);
  assert.deepEqual(
    page.tab.stats().map((s) => [s.label, s.value]),
    [
      ["GPU in use", "3"],
      ["Video memory", "1.0"],
    ],
  );
});

test("a gpu chart has the short ranges only", () => {
  const page = pageWith(frameWith([gpu("NVIDIA GeForce RTX 3060", 18)]));
  const labels = () => valueIn(page.tab, "ranges()").map((r) => r.label);
  assert.deepEqual(labels(), ["60 s", "5 min", "1 h", "24 h"], "CPU offers every range");
  page.tab.select("gpu:0");
  assert.deepEqual(labels(), ["60 s", "5 min"]);
  page.tab.setRange("24h");
  assert.deepEqual(labels(), ["60 s", "5 min"], "a range the item has not falls back");
  assert.deepEqual([page.tab.mainTitle(), page.tab.mainModel()], ["GPU", "NVIDIA GeForce RTX 3060"]);
});

test("no gpu shows a dash with its reason", () => {
  const none = pageWith(frameWith([], "no_gpu"));
  assert.deepEqual(summary(none).filter(([label]) => label === "GPU"), [["GPU", "—", "GPU not supported"]]);
  assert.deepEqual(items(none).filter((i) => i.key.startsWith("gpu")), []);

  const slow = pageWith(frameWith(null, "timed_out"));
  assert.deepEqual(summary(slow).filter(([label]) => label === "GPU"), [
    ["GPU", "—", "The system did not answer in time"],
  ]);

  const older = pageWith(frameWith(null, undefined, true));
  assert.deepEqual(
    summary(older).filter(([label]) => label === "GPU"),
    [["GPU", "—", "Not known"]],
    "a frame with no gpus key is not known, never no GPU",
  );

  const some = pageWith(frameWith([gpu("NVIDIA GeForce RTX 3060", 18)]));
  assert.deepEqual(
    summary(some).filter(([label]) => label === "GPU"),
    [["GPU", "18 %", "NVIDIA GeForce RTX 3060"]],
  );
});

// The second line of the GPU row in the load summary.
const detail = (page) =>
  page.state.$store.machine.summaryRows(LOCAL).find((r) => r.label === "GPU").detail;

// The Video memory number of the first GPU: its value, unit and line.
const video = (page) => {
  page.tab.select("gpu:0");
  const { value, unit, note } = page.tab.stats().at(-1);
  return [value, unit, note];
};

test("a gpu with little memory of its own says it shares the computer's", () => {
  const own = pageWith(frameWith([gpu("RTX", 18, GIB, GIB)]));
  assert.equal(detail(own), "1.0 of 1.0 GB");
  const shared = pageWith(frameWith([gpu("Iris", 18, GIB / 32, GIB / 8)]));
  assert.equal(detail(shared), "", "0.0 of 0.1 GB says nothing");
  assert.deepEqual(video(shared), ["Shared", "", "This GPU uses the memory of the computer"]);
  assert.deepEqual(video(own), ["1.0", "GB", "Of 1.0 GB"]);
  const noTotal = pageWith(frameWith([gpu("RTX", 18, GIB, null)]));
  assert.deepEqual(video(noTotal), ["1.0", "GB", ""], "a card whose size is not known");
});

test("a gpu whose system gives no card name shows no name twice", () => {
  const page = pageWith(frameWith([gpu("GPU", 18)]));
  assert.deepEqual(items(page).find((i) => i.key === "gpu:0").detail, "");
});

// The Top consumers table of a page that holds `frame`: its head labels and its GPU cells.
function topOf(frame) {
  const page = pageWith(frameWith([]));
  page.tab.setSubTab("top");
  page.tab.tops = { local: frame };
  const top = withRow(page.tab, { ...wbResourcesTop() });
  const cells = valueIn(top, "rows()").map((row) => {
    const scope = withRow(top, { row });
    const cls = "top-gpu";
    return [valueIn(scope, bound(MARKUP, cls, "x-text")), valueIn(scope, bound(MARKUP, cls, ":title")), valueIn(scope, bound(MARKUP, cls, "x-show"))];
  });
  return { heads: valueIn(top, "columns()").map((c) => c.label), cells };
}

test("the gpu column follows the rows", () => {
  const plain = fixture("machine-detail--top");
  assert.ok(!topOf(plain).heads.includes("GPU"), "rows with no gpu have no GPU column");

  const rows = plain.rows.map((r, i) => ({ ...r, gpu: i === 0 ? 12.5 : null }));
  rows[1].unknown = { ...rows[1].unknown, gpu: "not_supported" };
  const shown = topOf({ ...plain, rows });
  const heads = shown.heads;
  assert.equal(heads[heads.indexOf("I/O") + 1], "GPU", "the column follows I/O");
  assert.deepEqual(shown.cells[0], ["12.5 %", "", true]);
  assert.deepEqual(shown.cells[1], ["—", "Not given by this system", true]);
});
