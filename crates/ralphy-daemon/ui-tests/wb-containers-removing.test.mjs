// A removal that the daemon runs (assets/ui/wb-containers-removing.ts): what each page shows of it
// from the list, on the real markup of the tab, its panes and the dialog.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, runIn, valueIn } from "./harness.mjs";
import { LIST, OBJECT_PANE, PANE, binding, listen, openPage, withLocals } from "./wb-containers-page.mjs";
import { buttonOf, dialogOn, planned } from "./wb-containers-removal-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const NUMBER = "01MBAQG2Q5XCER2FJX1JF046BT";
const LINES = `<div ${LIST.split("containers-removals")[1].split("<template")[0]}`;

// The page with its pane, its dialog and the lines of the removals. `web` is a container of the
// second engine of the list, and `list` gives that engine `more` fields and reads the list again.
async function openRemoving(t) {
  const page = await openPage(t);
  const dialog = dialogOn(page);
  const lines = loadComponent("wbContainersRemoving", { from: page.shell }).scope;
  listen(page.window, LINES, lines);
  const engine = () => page.list.daemons[0].engines[1];
  const web = engine().containers[0];
  const list = async (more) => {
    page.list = fixture("api-containers");
    Object.assign(engine(), more);
    await page.tab.load();
    await flush();
  };
  await list({});
  const named = (reply) => JSON.parse(JSON.stringify(reply).replaceAll("c".repeat(64), web.id));
  const removing = { ...named(fixture("api-containers--removing")), number: NUMBER };
  const removed = { ...named(fixture("api-containers--removed")), number: NUMBER };
  const texts = (name) => valueIn(lines, name).map((line) => line.text);
  const press = async (name, cls) => {
    const key = name === "running()" ? "r" : "l";
    const scope = withLocals(lines, { [key]: valueIn(lines, name)[0], $el: buttonOf() });
    runIn(scope, binding(LIST, cls, "@click"));
    await flush();
  };
  const row = () =>
    valueIn(page.tab, "hosts()")[0]
      .engines[1].groups.flatMap((g) => g.rows)
      .find((r) => r.key === web.id);
  return { page, dialog, lines, list, web, removing, removed, texts, press, row };
}

test("the dialog closes when the daemon begins, and the page tells the end", async (t) => {
  const p = await openRemoving(t);
  const { daemon, engines } = p.page.list.daemons[0];
  const target = { kind: "container", daemon, engine: engines[1].id, id: p.web.id, name: "web", place: "" };
  p.page.plan = { state: "ready", items: [planned("container", p.web.id, "web", { selected: true })] };
  p.page.answer = { ...fixture("engine.containers.remove"), started: NUMBER };
  await p.dialog.open(target);
  await p.dialog.click("containers-removal-confirm");
  const [{ verb, payload }] = p.dialog.sent;
  assert.deepEqual([verb, payload.target], ["engine.containers.remove", p.web.id]);
  assert.equal(valueIn(p.dialog.removal, "removalOpen"), false);

  // A list that was asked before the removal began does not end it.
  await p.list({});
  assert.deepEqual(p.dialog.toasts, []);
  await p.list({ removing: p.removing });
  assert.deepEqual(p.texts("running()"), ["WSL containers Linux · Removing web · 1 left"]);
  await p.list({ removed: { ...p.removed, kept: [] } });
  assert.deepEqual([p.dialog.toasts, p.texts("left()"), p.texts("running()")], [["Removed web."], [], []]);
  await p.list({ removed: { ...p.removed, kept: [] } });
  assert.equal(p.dialog.toasts.length, 1, "the end is told once");
});

test("while a removal runs its rows say so and the engine offers no other one", async (t) => {
  const p = await openRemoving(t);
  const pane = (attr) => valueIn(p.page.pane, binding(PANE, "containers-remove", attr));
  const group = (attr) => {
    const e = valueIn(p.page.tab, "hosts()")[0].engines[1];
    return valueIn(withLocals(p.page.tab, { e }), binding(LIST, "container-group-remove", attr));
  };
  await p.page.select(p.web.name);
  assert.deepEqual([pane(":disabled"), group(":disabled"), valueIn(p.page.pane, "working()")], [false, false, false]);
  await p.list({ removing: p.removing });
  assert.deepEqual([p.row().status, p.row().going], ["Removing…", true]);
  assert.deepEqual([pane(":disabled"), group(":disabled"), valueIn(p.page.pane, "working()")], [true, true, true]);
  const why = "A removal is running on this engine.";
  assert.deepEqual([pane(":title"), group(":title")], [why, why]);

  // The container that is gone from `left` is not marked, but the engine still has its removal.
  await p.list({ removing: { ...p.removing, left: [p.removing.left[1]] } });
  assert.deepEqual([p.row().going, pane(":disabled")], [false, true]);
  assert.deepEqual(p.texts("running()"), ["WSL containers Linux · Removing web · 1 other object left"]);
  assert.match(binding(OBJECT_PANE, "containers-remove-object", ":disabled"), /removeOff/u);
});

test("a removal is stopped once", async (t) => {
  const p = await openRemoving(t);
  await p.list({ removing: p.removing });
  p.page.answer = fixture("engine.removal.cancel");
  await p.press("running()", "containers-removing-stop");
  assert.deepEqual(p.dialog.toasts, []);
  const { daemon, engines } = p.page.list.daemons[0];
  const [{ verb, payload }] = p.dialog.sent;
  assert.deepEqual({ verb, payload }, { verb: "engine.removal.cancel", payload: { daemon, engine: engines[1].id, number: NUMBER } });
  await p.list({ removing: { ...p.removing, cancelled: true } });
  const [line] = valueIn(p.lines, "running()");
  assert.deepEqual([line.stop, line.cancelled], ["Stopping…", true]);
});

test("what a removal left stays on every page until it is closed", async (t) => {
  const p = await openRemoving(t);
  await p.list({ removed: p.removed });
  assert.deepEqual(p.dialog.toasts, [], "this page did not see the removal");
  assert.deepEqual(p.texts("left()"), ["WSL containers Linux · 1 removed, 1 kept"]);
  await p.press("left()", "containers-left-show");
  const shown = (name) => valueIn(p.dialog.removal, name);
  assert.deepEqual([shown("removalOpen"), shown("title()"), shown("gone()")], [true, "What the removal left", "Removed: Container web."]);
  assert.deepEqual(shown("kept()").map((k) => k.text), ["Volume shop_data was kept: it changed."]);
  assert.deepEqual([shown("confirmShown()"), shown("againShown()")], [false, false]);

  p.page.answer = fixture("engine.removal.close");
  await p.press("left()", "containers-left-close");
  assert.deepEqual(p.dialog.toasts, []);
  p.page.answer = new Error("no connection");
  await p.press("left()", "containers-left-close");
  assert.deepEqual([p.dialog.sent.at(-1).verb, p.dialog.toasts], ["engine.removal.close", ["Could not close the result."]]);
});

test("an end whose result is gone is told", async (t) => {
  const p = await openRemoving(t);
  await p.list({ removing: p.removing });
  await p.list({});
  assert.deepEqual(p.dialog.toasts, ["A removal ended. Its result is not here any more."]);
  // The page that asked for the removal of a project gets its end as an answer.
  await p.list({ removing: { ...p.removing, target: "project", name: "shop" } });
  assert.deepEqual(p.texts("running()"), ["WSL containers Linux · Removing project shop · 1 left"]);
  await p.list({});
  assert.equal(p.dialog.toasts.length, 1);
});
