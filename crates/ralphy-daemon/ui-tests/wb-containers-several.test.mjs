// What the bar of the Containers tab does to the ticked rows (assets/ui/wb-containers-several.ts), on
// the real markup of the bar, the lists and the removal dialog.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, valueIn } from "./harness.mjs";
import { objectsPage } from "./wb-containers-page.mjs";
import { dialogOn, planned } from "./wb-containers-removal-page.mjs";
import { barOn, hex, manyPage, removedOf } from "./wb-containers-several-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const NUMBER = "01MBAQG2Q5XCER2FJX1JF046BT";
const REMOVE = "containers-several-remove";
const ACT = "containers-several-act";
const keep = (n, why) => ({ kind: "container", id: hex(n), why });
const own = (n, more) => planned("container", hex(n), `test-${n}`, { selected: true, ...more });

test("each operation is for the ticked containers whose state offers it", async (t) => {
  const p = await manyPage(t, 6);
  const sent = [];
  const waits = [];
  p.page.command = ({ verb, payload }) => {
    sent.push([verb, payload.id]);
    const { promise, resolve } = Promise.withResolvers();
    waits.push(resolve);
    return promise;
  };
  p.group("Single containers");
  p.click("shop-db-1");
  assert.deepEqual(p.labels(), ["Start 7", "Stop 1", "Restart 1"]);
  await p.press(ACT, "Start 7");
  assert.deepEqual([sent.length, sent[0][0]], [4, "engine.container.start"], "four at a time");
  const progress = () => p.on("containers-removing-text", "x-text");
  assert.deepEqual([progress(), p.on(REMOVE, ":disabled")], ["Starting 0 of 7… Keep this page open.", true]);
  await p.press(ACT, "Stop 1");
  assert.equal(sent.length, 4, "one operation at a time");

  waits[0]({ status: "error", message: "containers-refused", engine_text: "no space" });
  for (let n = 1; n < 7; n += 1) {
    waits[n]?.({ status: "ok" });
    await flush();
  }
  assert.deepEqual([sent.length, progress(), p.names()], [7, "", ["shop-db-1", "scratch"]]);
  const [failure] = valueIn(p.bar, "failures");
  assert.match(failure.text, /^scratch: Could not start the container/u);
  assert.equal(failure.engineText, "no space");
});

test("Stop of several asks first, and of one does not", async (t) => {
  const p = await manyPage(t, 0);
  const sent = [];
  p.page.command = ({ verb }) => sent.push(verb) && { status: "ok" };
  const { modals } = p.page.shell.state.$store;
  const asked = [];
  modals.askConfirm = (ask) => {
    asked.push(ask);
    return Promise.resolve(false);
  };
  p.click("shop-db-1");
  p.click("cache");
  await p.press(ACT, "Stop 2");
  const ask = { title: "Stop 2 containers?", message: "shop-db-1, cache. Where: Windows 11 · WSL containers Linux, Windows 11 · Podman Linux.", confirmLabel: "Stop 2" };
  assert.deepEqual([asked, sent, p.names()], [[ask], [], ["shop-db-1", "cache"]]);
  p.click("cache");
  await p.press(ACT, "Stop 1");
  assert.deepEqual([asked.length, sent], [1, ["engine.container.stop"]]);
});

test("a container that changed after the question is left out", async (t) => {
  const p = await manyPage(t, 0);
  const sent = [];
  p.page.command = ({ payload }) => sent.push(payload.id) && { status: "ok" };
  p.click("shop-db-1");
  p.click("cache");
  p.page.shell.state.$store.modals.askConfirm = async () => {
    p.engine.containers[0].state = "exited";
    await p.page.tab.load();
    p.offer();
    return true;
  };
  const cache = p.rowOf("cache").key;
  await p.press(ACT, "Restart 2");
  await flush();
  assert.deepEqual([sent, p.names()], [[cache], ["shop-db-1"]]);
  assert.deepEqual(valueIn(p.bar, "failures").map((f) => f.text), ["shop-db-1: Left out: its tick or its state changed."]);
});

test("several containers are one plan and one removal", async (t) => {
  const p = await manyPage(t, 3);
  const d = dialogOn(p.page);
  for (const name of ["test-1", "test-2", "test-3"]) p.click(name);
  const needed = own(3, { selected: false, offered: false, why: "needed-by", used_by: ["app"] });
  const volumes = ["a", "b"].map((name) => planned("volume", name, name));
  p.page.plan = { state: "ready", items: [own(1), own(2), needed, ...volumes] };
  p.page.answer = { ...fixture("engine.containers.remove"), started: NUMBER };
  await p.press(REMOVE);
  const ids = [1, 2, 3].map((n) => hex(n)).join(",");
  const query = new URL(p.page.planned.at(-1), "http://page").searchParams;
  assert.deepEqual([query.get("target"), query.get("id")], ["containers", ids]);
  assert.equal(d.on("modal-title", "x-text"), "Remove 3 containers");
  assert.equal(d.summary(), "2 containers. 1 container will stay.");
  assert.deepEqual(d.rows("dataRows()")[0], "[ ] Remove all 2 named volumes");
  await d.click("containers-removal-confirm");
  const [{ verb, payload }] = d.sent;
  assert.deepEqual([verb, payload.target], ["engine.containers.remove", ids]);
  assert.deepEqual(payload.items.map((item) => item.id), [hex(1), hex(2)], "no volume before its tick");
  assert.deepEqual(p.names(), [], "the daemon has them now");
});

test("what a removal kept is ticked again, unless the operator stopped it", async (t) => {
  const p = await manyPage(t, 3);
  const d = dialogOn(p.page);
  const list = async (more) => {
    Object.assign(p.engine, more);
    await p.page.tab.load();
    await flush();
    p.offer();
  };
  const remove = async () => {
    for (const name of ["test-1", "test-2"]) p.click(name);
    p.page.plan = { state: "ready", items: [1, 2].map((n) => planned("container", hex(n), `test-${n}`, { selected: true })) };
    p.page.answer = { ...fixture("engine.containers.remove"), started: NUMBER };
    await p.press(REMOVE);
    await d.click("containers-removal-confirm");
    await list({ removing: { ...fixture("api-containers--removing"), number: NUMBER }, removed: undefined });
  };
  const end = (kept) => list({ removing: undefined, removed: removedOf(NUMBER, kept) });
  await remove();
  p.click("test-3");
  await end([keep(2, "refused"), { kind: "volume", id: hex(3), why: "changed" }]);
  assert.deepEqual(p.names(), ["test-2", "test-3"]);
  p.ticks.clear();
  await remove();
  await end([keep(1, "refused"), keep(2, "cancelled")]);
  assert.deepEqual(p.names(), []);
});

test("Remove is off for two engines, for an older daemon and while a removal runs", async (t) => {
  const p = await manyPage(t, 1);
  const state = () => [p.on(REMOVE, ":disabled"), p.on(REMOVE, ":title")];
  const read = async () => {
    await p.page.tab.load();
    await flush();
    p.offer();
  };
  p.click("test-1");
  assert.deepEqual(state(), [false, ""]);
  p.click("cache");
  assert.deepEqual(state(), [true, "Select rows of one engine to remove them."]);
  p.click("cache");
  p.engine.removing = { ...fixture("api-containers--removing"), left: [] };
  await read();
  assert.deepEqual(state(), [true, "A removal is running on this engine."]);
  delete p.engine.removing;
  delete p.engine.removes;
  await read();
  assert.deepEqual(state(), [true, "Update Ralphy on the computer of these containers to remove them."]);
  assert.deepEqual(p.labels(), ["Start 1"], "an older daemon starts it");
});

test("several volumes go together, with their sizes", async (t) => {
  const page = await objectsPage(t);
  const engine = page.objects.volumes.daemons[0].engines[0];
  const made = (name) => ({ ...engine.volumes[0], name, containers: [] });
  engine.volumes.push(made("one"), made("two"));
  page.command = () => ({ status: "ok", sizes: [{ name: "one", size: 1_048_576 }, { name: "two", size: 2_097_152 }] });
  await page.show("volumes");
  await flush();
  const p = barOn(page, page.lists);
  p.click("one");
  p.click("two");
  assert.equal(p.on("containers-several-count", "x-text"), "2 selected · 3 MB");
  const d = dialogOn(page);
  page.plan = { state: "ready", items: ["one", "two"].map((name) => planned("volume", name, name, { selected: true })) };
  await p.press(REMOVE);
  assert.equal(d.on("modal-title", "x-text"), "Remove 2 volumes");
  assert.deepEqual(d.rows("dataRows()"), ["[x]! Volume one · 1 MB", "[x]! Volume two · 2 MB"]);
  assert.equal(d.summary(), "2 volumes.");
});
