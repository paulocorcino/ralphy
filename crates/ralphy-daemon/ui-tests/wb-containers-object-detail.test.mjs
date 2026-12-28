// The pane of an image, a volume or a network (assets/ui/wb-containers-object-detail.ts,
// -object-pane.ts), over the golden replies of the daemon. The bindings run from
// wb-containers-object-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, valueIn } from "./harness.mjs";
import { OBJECT_PANE, binding, objectsPage } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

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

test("a late reply about another object is not shown", async (t) => {
  const page = await objectsPage(t, "images");
  const first = fixture("api-containers-detail--image");
  const second = { ...first, image: { ...first.image, id: "2".repeat(64), tags: ["other:1"], containers: [] } };
  let arrive;
  page.detail = new Promise((done) => {
    arrive = () => done(first);
  });
  await page.choose("shop-api:dev");
  // More of its reads wait: none of them is asked about after the next choice.
  await page.tab.load();
  page.detail = second;
  const before = page.sent.length;
  await page.choose("node:22-slim");
  const name = () => valueIn(page.paned, "name()");
  assert.equal(name(), "other:1", "it does not wait for the slow one");
  arrive();
  await flush();
  assert.equal(name(), "other:1");
  assert.equal(page.sent.length, before + 1);
});

test("a slow object shows, whatever is asked while it is read", async (t) => {
  const page = await objectsPage(t, "images");
  let arrive;
  page.detail = new Promise((done) => {
    arrive = () => done(fixture("api-containers-detail--image"));
  });
  await page.choose("shop-api:dev");
  await page.tab.load();
  await page.tab.load();
  await flush();
  assert.equal(page.sent.length, 1, "one read at a time");
  arrive();
  await flush();
  assert.equal(valueIn(page.paned, "name()"), "shop-api:dev");
  assert.equal(page.sent.length, 2, "one more read after it");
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
