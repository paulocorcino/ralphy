// Unit tests for the reveal of the Consoles view: a double click or Enter on a
// row shows the console and focuses its terminal. The tests drive the component
// with a fake tabs store and a fake `WBConsole`, and read what the bindings read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup } from "./harness.mjs";
import { wbConsolesView } from "../assets/ui/wb-consoles-view.ts";

const REPO = "acme/app";

function win(id) {
  return { id, agent: "codex", name: id, tooltip: "", repo: REPO, kind: "agent", running: true };
}

// The component on a page with a fake tabs store: `active` is the active tab,
// `owned` maps a desk id to its own tab. `log` records, in order, each call.
// `stage` lists the windows on the stage as `[deskId, ...classes]`.
function page(t, { active = "consoles", owned = {}, ids = ["a", "b"], stage = [] } = {}) {
  const names = ["WBConsole", "document", "localStorage"];
  const saved = names.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  const log = [];
  globalThis.WBConsole = {
    list: () => ids.map((id) => win(id)),
    reveal: (id) => {
      log.push(`reveal ${id}`);
      return { _term: { term: { focus: () => log.push(`focus ${id}`) } } };
    },
  };
  const wins = stage.map(([id, ...cls]) => ({
    _deskId: id,
    classList: { contains: (c) => cls.includes(c) },
    _term: { term: { focus: () => log.push(`focus ${id}`) } },
  }));
  globalThis.document = { addEventListener: () => {}, querySelectorAll: () => wins };
  globalThis.localStorage = { getItem: () => null, setItem: () => {} };
  const tabs = {
    active,
    openConsoleTab(id, title) {
      log.push(`tab ${id} ${title}`);
    },
    tabOf: (id) => (owned[id] ? { id: owned[id] } : undefined),
    activate(tab) {
      log.push(`activate ${tab}`);
      this.active = tab;
    },
  };
  const data = wbConsolesView();
  data.$store = { projects: { liveSessions: [], openSlug: REPO }, tabs };
  data.$nextTick = (fn) => {
    log.push("nextTick");
    fn();
    return Promise.resolve();
  };
  data.init();
  return { data, log };
}

test("double click reveals the console", (t) => {
  const { data, log } = page(t);
  data.reveal({ id: "b" });
  assert.deepEqual(log, ["nextTick", "reveal b", "focus b"]);
  assert.match(partMarkup("wb-consoles-view.part.html"), /@dblclick="reveal\(r\)"/u);
});

test("reveal shows the Consoles tab first", (t) => {
  const { data, log } = page(t, { active: "file:x" });
  data.reveal({ id: "a" });
  assert.deepEqual(log, ["activate consoles", "nextTick", "reveal a", "focus a"]);
});

test("reveal opens the console's own tab", (t) => {
  const { data, log } = page(t, { active: "consoles", owned: { a: "console:a" } });
  data.reveal({ id: "a" });
  assert.deepEqual(log, ["activate console:a"]);
});

test("enter reveals the selected row", (t) => {
  const { data, log } = page(t);
  data.revealSelected();
  assert.deepEqual(log, []);
  data.select({ id: "b" });
  assert.equal(data.isSelected({ id: "b" }), true);
  assert.equal(data.isSelected({ id: "a" }), false);
  data.revealSelected();
  assert.deepEqual(log, ["nextTick", "reveal b", "focus b"]);
  assert.match(partMarkup("wb-consoles-view.part.html"), /@keydown\.enter="revealSelected\(\)"/u);
});

test("under a maximized console, reveal opens the console in its own tab", (t) => {
  const { data, log } = page(t, { stage: [["a", "maximized"], ["b"]] });
  data.reveal({ id: "b" });
  assert.deepEqual(log, ["tab b b (codex)", "nextTick", "focus b"]);
});

test("reveal of the maximized console or of a column beside it stays on the canvas", (t) => {
  const { data, log } = page(t, { stage: [["a", "maximized"], ["b", "column"]] });
  data.reveal({ id: "a" });
  data.reveal({ id: "b" });
  assert.deepEqual(log, ["nextTick", "reveal a", "focus a", "nextTick", "reveal b", "focus b"]);
});
