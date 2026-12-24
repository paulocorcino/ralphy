// Unit tests for the CPU beyond its total: the processor in the head of the chart and
// one chart per logical processor (wb-resources-cores.ts, wb-resources.ts). The frames
// are the golden `machine.detail` frame with its `cores` and `processor` changed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";

const AT = 1_766_400_000_000;

function frameWith(change) {
  return { ...fixture("machine-detail"), ...change };
}

// A page on the CPU of this machine, fed `frames`.
function tabWith(frames) {
  const loaded = loadShell({ window: fakeWindow() });
  loaded.state.$store.machine.take(fixture("machine-meter"));
  loaded.state.$store.tabs.active = "resources:local";
  const tab = loadComponent("wbResources", { from: loaded }).scope;
  for (const frame of frames) tab.take(frame);
  return tab;
}

const head = (change) => tabWith([frameWith(change)]).mainModel();

test("the head of the CPU names the processor with what is known of it", () => {
  const intel = { name: "i7-1165G7", cores: 4, logical: 8, unknown: {} };
  assert.equal(head({ processor: intel }), "i7-1165G7 · 4 cores, 8 logical processors");
  assert.equal(
    head({ processor: { ...intel, name: null, cores: 1 } }),
    "1 core, 8 logical processors",
  );
  assert.equal(head({ processor: { ...intel, cores: null, logical: null } }), "i7-1165G7");
  assert.equal(head({ processor: undefined }), "", "an older peer sends none");
});

test("Each core shows one chart per logical processor, in the short ranges", () => {
  const tab = tabWith([
    frameWith({ at: AT, cores: [null, null] }),
    frameWith({ at: AT + 1000, cores: [7.4, null] }),
  ]);
  const labels = () => tab.ranges().map((r) => r.label);
  assert.deepEqual([tab.coresOffered(), tab.coresShown(), tab.coreRows()], [true, false, []]);
  assert.equal(labels().length, 4);

  tab.setRange("24h");
  tab.setEachCore(true);
  assert.deepEqual([tab.coresShown(), tab.totalShown()], [true, false]);
  assert.deepEqual(labels(), ["60 s", "5 min"], "the daemon keeps only the total for a day");
  assert.equal(tab.range(), "60s");
  assert.deepEqual(
    tab.coreRows().map((c) => [c.key, c.value, c.data]),
    [
      [
        1,
        "7 %",
        [
          [AT / 1000, AT / 1000 + 1],
          [null, 7.4],
        ],
      ],
      [
        2,
        "—",
        [
          [AT / 1000, AT / 1000 + 1],
          [null, null],
        ],
      ],
    ],
  );

  tab.select("memory");
  assert.deepEqual([tab.coresOffered(), tab.totalShown()], [false, true], "only the CPU has cores");
});

test("the CPU buttons switch the chart and the grid", () => {
  const tab = tabWith([frameWith({ at: AT, cores: [7, 9] })]);
  const markup = partMarkup("wb-resources.part.html");
  const bound = (cls, attr) => {
    const tag = markup.match(new RegExp(`<[^>]*class="(?:[^"]*\\s)?${cls}(?:\\s[^"]*)?"[^>]*>`, "u"))?.[0] ?? "";
    return tag.match(new RegExp(`\\s${attr}="([^"]*)"`, "u"))?.[1] ?? "";
  };
  const shown = () => ["resources-chart", "resources-cores"].map((cls) => valueIn(tab, bound(cls, "x-show")));
  const withRow = (row) =>
    new Proxy(row, {
      get: (own, k) => (k in own ? own[k] : tab[k]),
      set: (_own, k, v) => Reflect.set(tab, k, v),
      has: (own, k) => k in own || k in tab,
    });
  const click = (label) => {
    const m = tab.coreModes().find((mode) => mode.label === label);
    runIn(withRow({ m }), bound("resources-mode", "@click"));
  };
  const on = () => tab.coreModes().filter((m) => m.cls === "on").map((m) => m.label);
  assert.deepEqual([shown(), on()], [[true, false], ["Total"]]);
  click("Each core");
  assert.deepEqual([shown(), on()], [[false, true], ["Each core"]]);
  assert.equal(tab.mainUnit(), "% of each logical processor in use");
  const drawn = [];
  const scope = withRow({ c: tab.coreRows()[1], $el: "holder", drawSpark: (el, c) => drawn.push([el, c.key]) });
  runIn(scope, bound("resources-core-chart", "x-effect"));
  assert.deepEqual(drawn, [["holder", 2]], "each box draws its own processor");
  click("Total");
  assert.deepEqual([shown(), on()], [[true, false], ["Total"]]);
});

test("the ranges of Each core keep their own time", () => {
  const tab = tabWith([frameWith({ at: AT - 120_000, cores: [5] }), frameWith({ at: AT, cores: [6] })]);
  tab.setEachCore(true);
  assert.deepEqual(tab.coreRows()[0].data[1], [6]);
  tab.setRange("5m");
  assert.deepEqual(tab.coreRows()[0].data[1], [5, 6]);
});

test("a daemon that sends no cores offers only the total", () => {
  const tab = tabWith([frameWith({ cores: undefined })]);
  tab.setEachCore(true);
  assert.deepEqual([tab.coresOffered(), tab.coresShown(), tab.totalShown()], [false, false, true]);
});
