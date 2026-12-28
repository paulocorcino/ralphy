// The pane of an image, a volume or a network (assets/ui/wb-containers-object-detail.ts,
// -object-pane.ts), over the golden replies of the daemon. The bindings run from
// wb-containers-object-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, valueIn } from "./harness.mjs";
import { OBJECT_PANE, binding, objectsPage } from "./wb-containers-page.mjs";

test("an image shows its layers and what uses it", async (t) => {
  const page = await objectsPage(t, "images");
  page.detail = fixture("api-containers-detail--image");
  await page.choose("shop-api:dev");

  const layers = valueIn(page.paned, "layers()").map((l) => [l.size, l.text]);
  assert.deepEqual(layers, [
    ["0 B", 'CMD ["node", •••]'],
    ["0 B", "ENV API_TOKEN=•••"],
    ["184 MB", "FROM node:22-slim"],
  ]);
  assert.deepEqual(page.table("Used by"), [["shop-api-1", "Running", "Up 2 hours"]]);
  assert.equal(valueIn(page.paned, binding(OBJECT_PANE, "containers-object-used", "x-text")), "Used by 1 container");
  assert.equal(Boolean(valueIn(page.paned, binding(OBJECT_PANE, "containers-object-detail", "x-show"))), true);
});

test("a network shows each container's address", async (t) => {
  const page = await objectsPage(t, "networks");
  page.detail = fixture("api-containers-detail--network");
  await page.choose("shop_default");

  assert.deepEqual(page.table("Containers on this network"), [
    ["restore", "—", "—", "—"],
    ["shop-api-1", "172.20.0.3", "api", "—"],
    ["shop-db-1", "172.20.0.2", "db, shop-db-1", "—"],
  ]);
  // A phone shows each container as a card with the same four facts.
  const [members, ...others] = valueIn(page.paned, "tables()");
  const card = members.cards.at(-1);
  assert.deepEqual([card.name, ...card.fields.map((f) => [f.label, f.text])], [
    "shop-db-1",
    ["IP", "172.20.0.2"],
    ["Aliases", "db, shop-db-1"],
    ["Published", "—"],
  ]);
  assert.ok(others.every((one) => one.cards.length === 0));
});
