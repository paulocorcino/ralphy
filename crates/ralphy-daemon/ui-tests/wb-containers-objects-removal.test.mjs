// The removal of a volume and of a network from its pane, and the dialog with many objects
// (assets/ui/wb-containers-object-detail.ts, wb-containers-removal-fold.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, runIn, valueIn } from "./harness.mjs";
import { OBJECT_PANE, binding, objectsPage, withLocals } from "./wb-containers-page.mjs";
import { buttonOf, containerPlan, dialogOn, planned, targetOf } from "./wb-containers-removal-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const BUTTON = "containers-remove-object";
const hex = (n) => `${n}`.repeat(64);
const MADE = "2026-10-20T06:00:00Z";

// The pane of the object `name` of the list `kind`, whose detail is `detail`, and the dialog.
async function openPane(t, kind, name, detail) {
  const page = await objectsPage(t, kind);
  const dialog = dialogOn(page);
  page.detail = detail;
  await page.choose(name);
  const on = (attr) => valueIn(page.paned, binding(OBJECT_PANE, BUTTON, attr));
  const remove = async () => {
    runIn(withLocals(page.paned, { $el: buttonOf() }), binding(OBJECT_PANE, BUTTON, "@click"));
    await flush();
  };
  return { ...dialog, page, button: on, remove };
}

const unusedDetail = (kind) => {
  const detail = fixture(`api-containers-detail--${kind}`);
  detail[kind].containers = [];
  return detail;
};

test("a volume that nothing uses is removed from its pane", async (t) => {
  const used = await openPane(t, "volumes", "kc-data", fixture("api-containers-detail--volume"));
  assert.deepEqual([used.button(":disabled"), used.button(":title")], [true, "Used by keycloak"]);

  const d = await openPane(t, "volumes", "kc-data", unusedDetail("volume"));
  d.page.plan = { state: "ready", items: [planned("volume", "kc-data", "kc-data", { selected: true, created: MADE })] };
  assert.deepEqual([d.button(":disabled"), d.button(":title")], [false, "Remove…"]);
  await d.remove();
  assert.match(d.page.planned.at(-1), /target=volumes$/u);
  assert.equal(valueIn(d.removal, "title()"), "Remove volume kc-data");
  assert.deepEqual([d.rows(), d.rows("dataRows()").length], [[], 1], "it is in the red box");
  assert.match(d.rows("dataRows()")[0], /^\[x\]! Volume kc-data · .* ago$/u);
  assert.equal(d.summary(), "volume kc-data.");
  d.page.answer = fixture("engine.volumes.remove");
  await d.click("containers-removal-confirm");
  const [{ verb, payload }] = d.sent.filter((one) => one.verb !== "engine.volume.size");
  assert.deepEqual([verb, payload.target, payload.items], ["engine.volumes.remove", "kc-data", [{ kind: "volume", id: "kc-data", created: MADE }]]);
  assert.equal(valueIn(d.removal, "removalOpen"), false);
});

test("a network of the engine has no Remove, and an older daemon says why it has none", async (t) => {
  const host = await openPane(t, "networks", "host", unusedDetail("network"));
  assert.equal(host.button("x-show"), false);

  const d = await openPane(t, "networks", "lab", unusedDetail("network"));
  assert.deepEqual([d.button("x-show"), d.button(":disabled")], [true, false]);
  d.page.answer = fixture("engine.networks.remove");
  await d.remove();
  assert.equal(valueIn(d.removal, "lead()"), "Compose makes it again when the project starts.");
  const daemons = d.page.list.daemons;
  for (const row of daemons) for (const engine of row.engines) delete engine.removes;
  await d.page.tab.load();
  await flush();
  assert.deepEqual([d.button(":disabled"), d.button(":title")], [true, "Update Ralphy on this computer to remove this."]);
  for (const row of daemons) row.engines = [];
  await d.page.tab.load();
  await flush();
  assert.deepEqual([d.button(":disabled"), d.button(":title")], [true, "This engine is no longer here."]);
});

test("more than five objects of one kind are one line, and what stays is first", async (t) => {
  const page = await objectsPage(t);
  const d = dialogOn(page);
  const target = targetOf("c");
  const nameless = [1, 2, 3, 4, 5, 6].map((n) => planned("volume", hex(n), hex(n), { selected: true }));
  const { items } = containerPlan(target.id);
  const named = [1, 2, 3, 4, 5, 6].map((n) => planned("volume", `data-${n}`, `data-${n}`));
  page.plan = { state: "ready", items: [items[0], ...nameless.slice(0, 5), items[1], ...named] };
  await d.open(target);
  assert.equal(d.rows().length, 7, "five have a line each");
  assert.equal(d.rows("dataRows()").length, 7, "a volume with a name always has its own");

  // Who made these is not known, so each one has its row, which says so.
  const doubtful = nameless.map((item) => ({ ...item, selected: false }));
  page.plan = { state: "ready", items: [items[0], ...doubtful] };
  await d.open(target);
  assert.equal(d.rows("dataRows()").filter((text) => text.endsWith("Who made it is not known.")).length, 6);

  page.plan = { state: "ready", items: [items[0], ...nameless, items[1]] };
  await d.open(target);
  const all = "6 volumes with no name";
  assert.deepEqual(d.rows(), [
    "[ ]! Network shop_default · Stays: used by shop-api-1",
    `[x] ${all} · Their data is lost.`,
    "[x]! Container web-c",
  ].map((text) => text.replace("web-c", "shop-db-1")));
  const line = () => valueIn(d.removal, "rows()").find((r) => r.label === all);
  const box = {};
  const draw = () => runIn(withLocals(d.removal, { row: line(), $el: box }), "drawBox($el, row)");
  runIn(withLocals(d.removal, { row: line() }), "unfold(row)");
  assert.deepEqual([d.rows().length, line().fold], [9, "Show less"]);
  d.tick("Volume 2222…222222");
  draw();
  assert.deepEqual([line().ticked, box.indeterminate, d.summary()], [false, true, "container shop-db-1, 5 anonymous volumes."]);
  d.tick(all);
  draw();
  assert.deepEqual([line().ticked, box.indeterminate], [true, false]);
  d.tick(all);
  assert.equal(d.summary(), "container shop-db-1.");
  assert.equal(line().note, "");
});
