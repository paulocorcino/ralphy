// How a removal ends, and what the dialog does while two of them meet
// (assets/ui/wb-containers-removal.ts), on the real markup of the part.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, runIn, valueIn } from "./harness.mjs";
import { LIST, binding, openPage, withLocals } from "./wb-containers-page.mjs";
import { HEX, IMAGE, PART, anchorAt, containerPlan, dialogOn, openOnContainer, planned, targetOf } from "./wb-containers-removal-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const planOf = (target) => ({ state: "ready", items: [planned("container", target.id, target.name, { selected: true })] });
const pending = () => {
  let arrive;
  const waits = new Promise((done) => {
    arrive = done;
  });
  return { waits, arrive };
};
const labels = (d) => valueIn(d.removal, "rows()").map((r) => r.label);

test("a late plan of another container is not shown", async (t) => {
  const page = await openPage(t);
  const d = dialogOn(page);
  const [a, b] = [targetOf("a"), targetOf("b")];
  const late = pending();
  page.plan = late.waits;
  await d.open(a);
  page.plan = planOf(b);
  await d.open(b);
  late.arrive(planOf(a));
  await flush();
  assert.deepEqual([valueIn(d.removal, "title()"), labels(d)], ["Remove web-b", ["Container web-b"]]);

  // The removal of b runs, and the dialog comes back to it while a plan of a is read.
  const reply = pending();
  page.answer = reply.waits;
  await d.click("containers-removal-confirm");
  const later = pending();
  page.plan = later.waits;
  await d.open(a);
  await d.open(b);
  later.arrive(planOf(a));
  await flush();
  assert.deepEqual([valueIn(d.removal, "running"), labels(d)], [true, ["Container web-b"]]);
  reply.arrive({ status: "ok" });
  await flush();
});

test("a removal that ends under another dialog is only a toast", async (t) => {
  const page = await openPage(t);
  const d = dialogOn(page);
  const [a, b] = [targetOf("a"), targetOf("b")];
  const reply = pending();
  page.plan = planOf(a);
  await d.open(a);
  page.answer = reply.waits;
  await d.click("containers-removal-confirm");
  page.plan = planOf(b);
  await d.open(b);
  reply.arrive({ status: "ok", removed: [], kept: [{ kind: "container", id: a.id, why: "refused" }], unknown: [] });
  await flush();
  assert.deepEqual(d.toasts, ["web-a: 1 kept."]);
  assert.deepEqual([valueIn(d.removal, "removalOpen"), valueIn(d.removal, "outcome"), d.confirmOff()], [true, null, false]);
  assert.deepEqual(labels(d), ["Container web-b"]);
});

test("the ticks stay as they were confirmed while a removal runs", async (t) => {
  const d = await openOnContainer(t);
  await d.more();
  const [free] = valueIn(d.removal, "rows()").filter((r) => !r.locked);
  const isOff = () => valueIn(withLocals(d.removal, { row: free }), "rowOff(row)");
  assert.equal(isOff(), false);
  assert.equal([...PART.matchAll(/:disabled="rowOff\(row\)"/gu)].length, 2, "both lists have the lock");
  const reply = pending();
  d.page.answer = reply.waits;
  await d.click("containers-removal-confirm");
  const before = d.rows();
  assert.equal(isOff(), true);
  runIn(withLocals(d.removal, { row: free }), "toggle(row)");
  assert.deepEqual(d.rows(), before);
  reply.arrive({ status: "ok" });
  await flush();
});

test("a removal that failed offers a new plan, and promises nothing", async (t) => {
  const lost = "No answer came, so it may be gone.";
  for (const [answer, said] of [
    [new Error("the socket is gone"), lost],
    [{ status: "error", reason: "the engine is not here" }, "Could not remove it: the engine is not here."],
  ]) {
    const d = await openOnContainer(t);
    await d.more();
    d.page.answer = answer;
    assert.notEqual(d.summary(), "");
    await d.click("containers-removal-confirm");
    const failure = valueIn(d.removal, binding(PART, "containers-removal-failure", "x-text"));
    assert.ok(failure.startsWith(said), failure);
    assert.deepEqual([valueIn(d.removal, "removalOpen"), d.summary(), valueIn(d.removal, "confirmShown()")], [true, "", false]);
    const [row] = valueIn(d.removal, "rows()").filter((r) => !r.locked);
    assert.equal(valueIn(withLocals(d.removal, { row }), "rowOff(row)"), true);
    assert.equal(valueIn(d.removal, binding(PART, "containers-removal-again", "x-show")), true);
    await d.click("containers-removal-again");
    assert.deepEqual([d.page.planned.length, valueIn(d.removal, "failure"), d.confirmOff()], [2, "", false]);
  }
});

test("a removal is not called nothing while something may be gone", async (t) => {
  const item = { kind: "image", id: IMAGE };
  for (const [more, said] of [
    [{ unknown: [item] }, ""],
    [{ kept: [{ ...item, why: "refused", tags_gone: ["app:1"] }] }, ""],
    [{ kept: [{ ...item, why: "refused" }], gone_too: ["app_data"] }, ""],
    [{ kept: [{ ...item, why: "refused" }], alike_unchecked: true }, ""],
    [{ kept: [{ ...item, why: "refused" }] }, "Nothing was removed."],
  ]) {
    const d = await openOnContainer(t);
    await d.more();
    d.page.answer = { status: "ok", removed: [], kept: [], unknown: [], ...more };
    await d.click("containers-removal-confirm");
    assert.equal(valueIn(d.removal, binding(PART, "containers-removal-gone", "x-text")), said);
  }
});

test("a volume that is gone too is told", async (t) => {
  const d = await openOnContainer(t);
  const answer = fixture("engine.compose.remove--gone-too");
  await d.more();
  d.page.answer = answer;
  const before = d.focused.length;
  await d.click("containers-removal-confirm");
  assert.equal(valueIn(d.removal, "removalOpen"), true, "the dialog stays for it");
  assert.deepEqual(valueIn(d.removal, "lost()"), ["Volume shop_data_backup is gone too."]);
  assert.equal(valueIn(d.removal, "unchecked()"), "", "they were looked for");
  assert.deepEqual(d.focused.slice(before), ["cancel"], "Remove is gone, so Close has the focus");

  await d.click("containers-removal-cancel");
  await d.more();
  const reply = pending();
  d.page.answer = reply.waits;
  await d.click("containers-removal-confirm");
  await d.click("containers-removal-cancel");
  reply.arrive(answer);
  await flush();
  assert.deepEqual(d.toasts, ["shop-db-1: 1 removed. Volume shop_data_backup is gone too."]);
});

test("volumes that could not be looked for are told", async (t) => {
  const d = await openOnContainer(t);
  const answer = fixture("engine.compose.remove--alike-unchecked");
  await d.more();
  d.page.answer = answer;
  await d.click("containers-removal-confirm");
  const line = "Could not check the volumes with a similar name.";
  assert.equal(valueIn(d.removal, "removalOpen"), true, "the dialog stays for it");
  assert.equal(valueIn(d.removal, binding(PART, "containers-removal-unchecked", "x-text")), line);

  await d.click("containers-removal-cancel");
  await d.more();
  const reply = pending();
  d.page.answer = reply.waits;
  await d.click("containers-removal-confirm");
  await d.click("containers-removal-cancel");
  reply.arrive(answer);
  await flush();
  assert.deepEqual(d.toasts, [`shop-db-1: 1 removed. ${line}`]);
});

test("a container that cannot be read is named", async (t) => {
  const d = await openOnContainer(t, fixture("api-containers-removal--unread"));
  await d.more();
  assert.equal(valueIn(d.removal, "notice"), "Could not read container web.");
  d.page.plan = containerPlan(d.id);
  await d.click("containers-removal-cancel");
  await d.more();
  d.page.answer = fixture("engine.compose.remove--unread");
  await d.click("containers-removal-confirm");
  const failure = valueIn(d.removal, "failure");
  assert.ok(failure.startsWith("Could not remove it: ") && failure.endsWith(". Could not read container web."), failure);

  const kept = { kind: "volume", id: "shop_data", why: "not-read" };
  for (const [more, said] of [
    [{ used_by: ["late"] }, "container late could not be read"],
    [{}, "the engine could not be read"],
  ]) {
    await d.click("containers-removal-cancel");
    await d.more();
    d.page.answer = { status: "ok", removed: [], kept: [{ ...kept, ...more }] };
    await d.click("containers-removal-confirm");
    assert.equal(valueIn(d.removal, "kept()")[0].text, `Volume shop_data was kept: ${said}.`);
  }
});

test("a kind or a reason that the page does not know is never sent", async (t) => {
  const { id } = targetOf("c");
  const [own] = containerPlan(id).items;
  const later = planned("network", HEX, "net", { offered: false, why: "of-later" });
  const plan = (more) => ({ state: "ready", items: [own, later, planned("secret", "s1", "s1", more)] });
  const page = await openPage(t);
  const d = dialogOn(page);
  page.plan = plan({ selected: false });
  await d.open(targetOf("c"));
  assert.deepEqual(d.rows(), [
    "[x]! Container shop-db-1",
    "[ ]! Network net · Stays: the reason is not known",
    "[ ]! Object s1 · this page cannot remove it",
  ]);
  page.answer = { status: "ok", removed: [], kept: [{ kind: "container", id, why: "of-later" }] };
  await d.click("containers-removal-confirm");
  assert.deepEqual(d.sent[0].payload.items, [{ kind: "container", id }]);
  assert.equal(valueIn(d.removal, "kept()")[0].text, "Container shop-db-1 was kept: the reason is not known.");

  page.plan = plan({ selected: true });
  await d.open(targetOf("c"));
  assert.deepEqual([d.confirmOff(), d.summary()], [true, ""]);
  assert.equal(d.rows()[2], "[ ]! Object s1 · this page cannot remove it");
  const update = "Update Ralphy on this computer to remove this.";
  assert.equal(valueIn(d.removal, "refused()"), update);

  // One that goes along with the container goes only when that one does.
  for (const [taker, off, said] of [
    [id, true, update],
    [HEX, false, ""],
  ]) {
    page.plan = plan({ offered: false, why: "goes-with-container", goes_with: taker });
    await d.open(targetOf("c"));
    assert.deepEqual([d.confirmOff(), valueIn(d.removal, "refused()")], [off, said]);
    assert.equal(d.rows()[2], "[ ]! Object s1 · this page cannot remove it");
  }
});

test("a volume whose maker is not known is with the named ones", async (t) => {
  const [web] = containerPlan(targetOf("c").id).items;
  const page = await openPage(t);
  const d = dialogOn(page);
  const named = ["d1", "d2", "d3", "d4"].map((name) => planned("volume", name, name));
  page.plan = { state: "ready", items: [web, planned("volume", HEX, HEX), ...named] };
  await d.open(targetOf("c"));
  assert.equal(d.rows("dataRows()")[0], "[ ] Volume aaaa…aaaaaa · No name. Who made it is not known.");
  for (const { label } of valueIn(d.removal, "dataRows()")) d.tick(label);
  assert.equal(d.summary(), "container shop-db-1, 5 named volumes (aaaa…aaaaaa, d1, d2 and 2 more).");
});

test("the menu takes the focus, gives it back, and stays on the screen", async (t) => {
  const page = await openPage(t);
  const d = dialogOn(page);
  const [{ h, e, g }] = valueIn(page.tab, "hosts()").flatMap((host) =>
    host.engines.flatMap((engine) => engine.groups.filter((one) => one.compose).map((one) => ({ h: host, e: engine, g: one }))),
  );
  const click = async (anchor) => {
    runIn(withLocals(page.tab, { h, e, g, $el: anchor }), binding(LIST, "container-group-more", "@click.stop"));
    await flush();
    const { top, bottom } = valueIn(d.removal, "menuPlace()");
    return { top, bottom };
  };
  // The page of the harness is 900 px high.
  const middle = anchorAt(400);
  assert.deepEqual(await click(middle), { top: "404px", bottom: "auto" });
  assert.deepEqual([middle.focused, d.focused], [1, ["menu"]]);
  assert.deepEqual(await click(anchorAt(852)), { top: "856px", bottom: "auto" });
  const last = anchorAt(853);
  assert.deepEqual(await click(last), { top: "auto", bottom: "75px" });
  await d.click("containers-menu-remove");
  assert.equal(last.focused, 2, "the dialog closes to the button, not to the hidden menu");
});
