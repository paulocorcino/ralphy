// Which rows of the Containers tab are ticked (assets/ui/wb-containers-ticks-store.ts), on the real
// markup of the lists.
import { test } from "node:test";
import assert from "node:assert/strict";
import { runIn, valueIn } from "./harness.mjs";
import { LIST, binding, objectsPage } from "./wb-containers-page.mjs";
import { BAR, barOn, hex, manyPage } from "./wb-containers-several-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

test("a click with Shift ticks the rows between, and none of a folded group", async (t) => {
  const p = await manyPage(t, 4);
  p.click("test-1");
  p.click("test-3", true);
  assert.deepEqual(p.names(), ["test-1", "test-2", "test-3"]);
  p.click("test-2", true);
  assert.deepEqual(p.names(), ["test-1"], "a click with Shift on a ticked row takes the ticks away");

  const [project, single] = p.groups();
  assert.deepEqual([project.name, single.name], ["shop", "Single containers"]);
  p.ticks.clear();
  p.click("shop-db-1");
  p.page.tab.folded[single.key] = true;
  p.offer();
  p.click("cache", true);
  assert.deepEqual(p.names(), ["shop-db-1", "cache"]);
});

test("the box of a group ticks its rows, and shows when only some are ticked", async (t) => {
  const p = await manyPage(t, 2);
  assert.deepEqual(p.group("Single containers"), { checked: true, indeterminate: false });
  assert.deepEqual(p.names(), ["scratch", "test-1", "test-2"]);
  p.click("test-1");
  assert.deepEqual([p.inRow("test-1", ":checked"), p.inRow("test-2", ":checked")], [false, true]);
  assert.deepEqual(p.drawn("Single containers"), { checked: false, indeterminate: true });
  assert.deepEqual(p.group("Single containers"), { checked: true, indeterminate: false });
  assert.deepEqual(p.group("Single containers"), { checked: false, indeterminate: false });
  assert.deepEqual(p.names(), []);
});

test("at most 100 rows are ticked, by a click, by Shift and by a group", async (t) => {
  const p = await manyPage(t, 130);
  p.group("Single containers");
  const names = p.names();
  assert.deepEqual([names.length, names[0], names[99]], [100, "scratch", "test-99"]);
  assert.equal(p.on("containers-several-count", "x-text"), "100 selected, the most at one time");
  const why = "100 is the most at one time.";
  assert.deepEqual([p.inRow("test-130", ":disabled"), p.inRow("test-130", ":title")], [true, why]);
  assert.deepEqual([p.inRow("test-1", ":disabled"), p.inRow("test-1", ":title")], [false, ""]);
  assert.equal(p.ticks.isGroupOff(p.groups()[0].ticks), true);

  assert.deepEqual(p.group("Single containers"), { checked: false, indeterminate: false });
  p.click("test-1");
  p.click("test-130", true);
  assert.equal(p.names().length, 100);
});

test("a row that the list does not show any more loses its tick", async (t) => {
  const p = await manyPage(t, 2);
  for (const name of ["scratch", "test-1", "shop-db-1"]) p.click(name);
  p.page.tab.folded[p.groups()[1].key] = true;
  p.offer();
  assert.equal(p.names().length, 3, "a folded group keeps its ticks");
  p.page.tab.query = "test";
  p.offer();
  assert.deepEqual(p.names(), ["test-1"]);
  p.page.tab.query = "";
  p.offer();
  assert.deepEqual(p.names(), ["test-1"]);
});

test("only an unused volume or network of a daemon that removes them has a box", async (t) => {
  const page = await objectsPage(t);
  const engine = page.objects.volumes.daemons[0].engines[0];
  engine.volumes.push({ ...engine.volumes[0], name: "left", containers: [] });
  await page.show("volumes");
  const p = barOn(page, page.lists);
  const boxes = () => page.sections()[0].rows.filter((r) => r.tick !== "").map((r) => r.name);
  assert.deepEqual(boxes(), ["left", "eeee…eeeeee"]);
  p.click("left");
  p.click("eeee…eeeeee");
  assert.deepEqual([p.on("containers-several-count", "x-text"), p.labels()], ["2 selected", []]);

  engine.removing = { left: [{ kind: "volume", id: "left" }] };
  await page.lists.read("volumes");
  p.offer();
  assert.deepEqual([boxes(), p.names()], [["eeee…eeeeee"], ["eeee…eeeeee"]], "a row that goes has none");
  engine.removes = ["containers"];
  await page.lists.read("volumes");
  assert.deepEqual(boxes(), []);

  const networks = page.objects.networks.daemons[0].engines[0];
  networks.networks.push({ ...networks.networks[0], id: hex(5), name: "old", containers: [] });
  await page.show("networks");
  assert.deepEqual(boxes(), ["old"], "none for a network of the engine");
  await page.show("images");
  assert.deepEqual(boxes(), []);
});

test("the same container on two hosts has a tick for each", async (t) => {
  const p = await manyPage(t, 1);
  const [host] = p.page.list.daemons;
  p.page.list.daemons.push({ ...structuredClone(host), daemon: "01ARZ3NDEKTSV4RRFFQ69G5FB1" });
  await p.page.tab.load();
  await flush();
  p.offer();
  p.click("test-1");
  assert.deepEqual([p.names(), p.ticks.ticked()[0].daemon], [["test-1"], host.daemon]);
  assert.equal(valueIn(p.page.tab, "hosts()").length, 2);
  const shown = () => [valueIn(p.page.tab, binding(LIST, "containers-bar", "x-show")), p.on("containers-several", "x-show")];
  assert.deepEqual(shown(), [false, true], "the bar takes the place of the filters");
  runIn(p.bar, binding(BAR, "containers-several-clear", "@click"));
  assert.deepEqual([p.names(), shown()], [[], [true, false]]);
  p.click("cache", true);
  assert.deepEqual(p.names(), ["cache"], "after a clear no range starts");
});
