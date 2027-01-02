// The groups and the filter of the Volumes and Networks lists of the Containers tab
// (assets/ui/wb-containers-objects-groups.ts), over the golden replies of the daemon.
import { test } from "node:test";
import assert from "node:assert/strict";
import { runIn, valueIn } from "./harness.mjs";
import { LIST, OBJECTS, binding, objectsPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const uses = (page) => valueIn(page.tab, "useParts()").map((u) => u.label);
const keep = async (page, use) => {
  const button = LIST.split("<").find((tag) => tag.includes('@click="setUse('));
  runIn(withLocals(page.tab, { u: { use } }), button.match(/@click="([^"]*)"/u)[1]);
  await flush();
};
const groups = (page) => page.sections()[0].groups.map((g) => [g.label, g.rows.map((r) => r.name)]);
const engineOf = (page, list) => page.objects[list].daemons[0].engines[0];
const day = (n) => 1_790_000_000 + n * 86_400;
const made = (row, more) => ({ ...row, containers: [], project: null, ...more });

test("the filter keeps what a container uses, or what none uses", async (t) => {
  const page = await objectsPage(t, "images");
  assert.deepEqual(uses(page), ["All 10", "Unused 4"], "an image that others are built on is not in use");
  await keep(page, "unused");
  assert.deepEqual(page.rows().map((row) => [row[0], row[3]]), [["<none>", "Unused"], ["node:22-slim", "Base of 1 image"]]);

  await page.show("volumes");
  assert.deepEqual([uses(page), page.rows().length], [["All 6", "In use 4", "Unused 2"], 3], "a list that is shown anew has All");
  await keep(page, "unused");
  assert.deepEqual(page.rows().map((row) => row[0]), ["eeee…eeeeee"]);
  await keep(page, "in-use");
  assert.deepEqual(page.rows().map((row) => row[0]), ["kc-data", "shop_data"]);

  await page.show("networks");
  assert.deepEqual(uses(page), ["All 6", "In use 4", "Unused 0"], "a network of the engine is not unused");
});

test("the volumes are in groups, and the oldest is first", async (t) => {
  const page = await objectsPage(t);
  const engine = engineOf(page, "volumes");
  const [row] = engine.volumes;
  engine.volumes.push(
    made(row, { name: "new", created: day(9) }),
    made(row, { name: "old", created: day(1), project: "shop" }),
    made(row, { name: "timeless", created: null }),
  );
  await page.show("volumes");
  assert.deepEqual(groups(page), [
    ["In use", ["kc-data", "shop_data"]],
    ["Unused, with a name", ["old", "new", "timeless"]],
    ["Unused, no name", ["eeee…eeeeee"]],
  ]);
  const old = page.sections()[0].rows.find((r) => r.name === "old");
  assert.deepEqual([old.tags, old.cells[1].badge, old.tone], [["shop", "guest"], "Unused", "muted"]);

  // A folded group shows no row, and a search shows what it found.
  const g = page.sections()[0].groups[1];
  const scope = withLocals(page.lists, { g });
  const shown = () => valueIn(scope, binding(OBJECTS, "containers-object-group", ":aria-expanded"));
  runIn(scope, binding(OBJECTS, "containers-object-group", "@click"));
  assert.equal(shown(), false);
  page.lists.query = "old";
  assert.deepEqual([shown(), groups(page)], [true, [["Unused, with a name", ["old"]]]]);
});

test("the networks of the engine are apart, and an older daemon does not say which they are", async (t) => {
  const page = await objectsPage(t);
  const engine = engineOf(page, "networks");
  engine.networks.push(made(engine.networks[0], { id: "5".repeat(64), name: "left" }));
  await page.show("networks");
  assert.deepEqual(groups(page), [
    ["In use", ["lab", "shop_default"]],
    ["Unused", ["left"]],
    ["Made by the engine", ["host"]],
  ]);
  for (const row of engine.networks) delete row.built_in;
  await page.lists.read("networks");
  assert.deepEqual(groups(page).slice(1), [["Not in use, or made by the engine", ["host", "left"]]]);
  assert.equal(uses(page)[2], "Unused", "a number would say that it is known");
  await keep(page, "unused");
  assert.equal(page.sections()[0].reason, "Update Ralphy on this computer.");
});
