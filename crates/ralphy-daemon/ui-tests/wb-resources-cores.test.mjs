// Unit tests for the CPU beyond its total: the processor in the head of the chart and
// one chart per logical processor (wb-resources-cores.ts, wb-resources.ts). The frames
// are the golden `machine.detail` frame with its `cores` and `processor` changed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell } from "./harness.mjs";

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
  assert.equal(head({ processor: null }), "", "an older peer sends none");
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

test("a daemon that sends no cores offers only the total", () => {
  const tab = tabWith([frameWith({ cores: undefined })]);
  tab.setEachCore(true);
  assert.deepEqual([tab.coresOffered(), tab.coresShown(), tab.totalShown()], [false, false, true]);
});
