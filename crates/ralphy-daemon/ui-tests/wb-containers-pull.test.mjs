// The pull dialog of the Containers tab (assets/ui/wb-containers-pull.ts) and the console that runs
// the pull, on the real markup.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createEphemeral } from "../assets/ui/wb-console-ephemeral.ts";
import { isImageReference } from "../assets/ui/wb-containers-pull.ts";
import { fakeClassList, fixture, loadComponent, partMarkup, runIn, valueIn } from "./harness.mjs";
import { OBJECTS, binding, listen, objectsPage } from "./wb-containers-page.mjs";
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
  globalThis.document.dispatchEvent(new CustomEvent("workbench:containers-pull", { detail }));
  assert.deepEqual(opened[0].enginePull, { engine: "e1", reference: "alpine:3" });
  const before = page.asked.length;
  opened[0].onEnded(null, null, null);
  await flush();
  assert.deepEqual(page.asked.slice(before), ["images"]);
});
