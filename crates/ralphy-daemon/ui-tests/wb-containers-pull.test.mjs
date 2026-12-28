// The pull dialog of the Containers tab (assets/ui/wb-containers-pull.ts) and the console that runs
// the pull, on the real markup.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createEphemeral } from "../assets/ui/wb-console-ephemeral.ts";
import { isImageReference } from "../assets/ui/wb-containers-pull.ts";
import { fakeClassList, fixture, loadComponent, partMarkup, runIn, valueIn } from "./harness.mjs";
import { OBJECTS, binding, listen, objectsPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const PART = partMarkup("wb-containers-pull.part.html");

// The events of the page's document, which the harness drops.
function heard(document) {
  const bus = new EventTarget();
  document.addEventListener = bus.addEventListener.bind(bus);
  document.dispatchEvent = bus.dispatchEvent.bind(bus);
  return document;
}

// The Images list with the dialog open from its button. `pulls` has what was asked of a console.
async function dialogPage(t) {
  const page = await objectsPage(t, "images");
  const magics = { $nextTick: () => Promise.resolve(), $refs: {} };
  const pull = loadComponent("wbContainersPull", { from: page.shell, magics }).scope;
  listen(page.window, PART.split('class="modal-scrim"')[0], pull);
  const pulls = [];
  heard(globalThis.document).addEventListener("workbench:containers-pull", (e) => pulls.push(e.detail));
  // The containers were read before the dialog, as on the page, on a computer with the program.
  const daemons = structuredClone(page.list.daemons);
  for (const engine of daemons.flatMap((row) => row.engines)) engine.shell = { state: "ready" };
  runIn(pull, `listed({ daemons: ${JSON.stringify(daemons)} })`);
  runIn(page.lists, binding(OBJECTS, "containers-pull-image", "@click"));
  const type = (text) => runIn(pull, `reference = ${JSON.stringify(text)}`);
  const on = (cls, attr) => valueIn(pull, binding(PART, cls, attr));
  const go = () => runIn(pull, binding(PART, "containers-pull-go", "@click"));
  return { page, pull, pulls, type, on, go };
}

test("a mistyped reference is refused in the dialog", async (t) => {
  const { pull, pulls, type, on, go } = await dialogPage(t);
  assert.equal(valueIn(pull, "pullOpen"), true);
  type("ghcr.io/owner/App");
  assert.deepEqual([on("containers-pull-refused", "x-show"), on("containers-pull-go", ":disabled")], [true, true]);
  go();
  runIn(pull, binding(PART, "containers-pull-reference", "@keydown.enter"));
  assert.deepEqual(pulls, [], "no console was asked");

  type("ghcr.io/owner/app:1.0");
  assert.deepEqual([on("containers-pull-refused", "x-show"), on("containers-pull-go", ":disabled")], [false, false]);
  go();
  const [{ daemon, engine, reference }] = pulls;
  const [first] = valueIn(pull, "engines()");
  assert.deepEqual({ daemon, engine, reference }, { daemon: first.daemon, engine: first.engine, reference: "ghcr.io/owner/app:1.0" });
  assert.equal(valueIn(pull, "pullOpen"), false);
});

test("the pull goes to the engine that the operator chose", async (t) => {
  const { page, pull, pulls, type, on, go } = await dialogPage(t);
  const [first, second] = valueIn(pull, "engines()");
  type("  alpine:3\n");
  assert.equal(on("containers-pull-refused", "x-show"), false, "the spaces around a name do not count");
  runIn(withLocals(pull, { $event: { target: { value: second.key } } }), binding(PART, "containers-pull-engine", "@change"));

  // The engine leaves the list for one read: nothing goes to another one.
  const hear = (daemons) => runIn(withLocals(pull, { daemons }), "listed({ daemons })");
  const all = valueIn(pull, "daemons");
  hear(all.map((row) => (row.daemon === second.daemon ? { ...row, engines: [] } : row)));
  assert.equal(on("containers-pull-engine", ":value"), second.key);
  assert.deepEqual([on("containers-pull-go", ":disabled"), on("containers-pull-missing", "x-text")], [true, "This engine does not answer."]);
  assert.ok(valueIn(pull, "engines()").some((one) => one.key === second.key), "the select still has it");
  go();
  assert.deepEqual(pulls, []);

  hear(all);
  assert.deepEqual([on("containers-pull-go", ":disabled"), on("containers-pull-missing", "x-text")], [false, ""]);
  go();
  assert.deepEqual(pulls, [{ daemon: second.daemon, engine: second.engine, reference: "alpine:3" }]);

  // A dialog that opened before the first list has its engine with that list.
  hear([]);
  const early = loadComponent("wbContainersPull", { from: page.shell, magics: { $nextTick: () => Promise.resolve(), $refs: {} } }).scope;
  assert.equal(valueIn(early, binding(PART, "containers-pull-missing", "x-text")), "No engine answers.");
  runIn(withLocals(early, { daemons: all }), "listed({ daemons })");
  assert.equal(valueIn(early, binding(PART, "containers-pull-engine", ":value")), first.key);

  // With no choice, the first engine is the one that the select shows, and it stays too.
  const other = await dialogPage(t);
  other.type("alpine:3");
  const left = valueIn(other.pull, "daemons").map((row) => (row.daemon === first.daemon ? { ...row, engines: [] } : row));
  runIn(withLocals(other.pull, { daemons: left }), "listed({ daemons })");
  assert.deepEqual([other.on("containers-pull-engine", ":value"), other.on("containers-pull-go", ":disabled")], [first.key, true]);
  assert.ok(page !== other.page);
});

test("the page takes the image names that the daemon takes", () => {
  const { good, bad } = fixture("containers/image-references");
  assert.deepEqual(good.filter((name) => !isImageReference(name)), []);
  assert.deepEqual(bad.filter((name) => isImageReference(name)), []);
});

test("the images are read again when a pull ends", async (t) => {
  const page = await objectsPage(t, "images");
  const opened = [];
  const win = { classList: fakeClassList(), querySelector: () => null, querySelectorAll: () => [] };
  const shells = createEphemeral({
    document: heard(globalThis.document),
    wins: new Set(),
    changed: () => {},
    toast: () => {},
    spawnWindow: (asked) => {
      opened.push(asked);
      return Object.assign(win, { _deskId: "d1" });
    },
  });
  shells.hearPulls();
  const detail = { daemon: null, engine: "e1", reference: "alpine:3" };
  // The store of the tabs reaches it as a bare global.
  const viewer = globalThis.WBViewer;
  globalThis.WBViewer = { width: () => 1000, setActive: () => {} };
  t.after(() => {
    globalThis.WBViewer = viewer;
  });
  globalThis.document.dispatchEvent(new CustomEvent("workbench:containers-pull", { detail }));
  assert.deepEqual(opened[0].enginePull, { engine: "e1", reference: "alpine:3" });
  const before = page.asked.length;
  opened[0].onEnded(null, null, null);
  await flush();
  assert.deepEqual(page.asked.slice(before), [], "nobody sees the list");
  const { tabs } = page.shell.state.$store;
  assert.notEqual(tabs.active, "containers", "the console of the pull is in front");
  tabs.active = "containers";
  await page.tab.load();
  await flush();
  assert.deepEqual(page.asked.slice(before), ["images"], "the operator comes back");

  // The view is in front when the next one ends.
  opened[0].onEnded(null, null, null);
  await flush();
  assert.deepEqual(page.asked.slice(before), ["images", "images"]);
});
