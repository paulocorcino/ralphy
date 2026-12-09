// Unit tests for assets/ui/wb-consoles-tab-menus.ts, the Alpine component
// `wbConsoleMenus` on the toolbar of the Consoles tab: its Fence and Note
// menus. The Consoles menu is tested in wb-console-menu.test.mjs. The tests
// that drive it together with `wbColumns` are in wb-consoles-tab.test.mjs. Each is built with `loadComponent`, so every test
// here also fails when the component reads a shell() name it does not list in
// `uses`, or assigns a shell() field (ADR-0073 D4).
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent } from "./harness.mjs";

test("the Note menu keeps a card on top, puts it back, and refuses a card in a popup", () => {
  const { scope: state, shell, window } = loadComponent("wbConsoleMenus");
  const calls = [];
  window.WBNotes = {
    putBack: () => calls.push("putBack"),
    keepOnTop: (id) => calls.push("keepOnTop:" + id),
    list: () => [{ id: "a", onTop: false, away: false }],
  };
  state.$nextTick = (fn) => fn();
  shell.$store.tabs.active = "consoles";
  state.noteMenu = true;

  // Putting back keeps the menu open and redraws the rows.
  state.toggleOnTop({ id: "a", onTop: true, away: false });
  assert.deepEqual(calls, ["putBack"]);
  assert.equal(state.noteMenu, true);
  assert.deepEqual(state.noteItems, [{ id: "a", onTop: false, away: false }]);

  // Keeping on top closes the menu, so the card is in view.
  state.toggleOnTop({ id: "a", onTop: false, away: false });
  assert.deepEqual(calls, ["putBack", "keepOnTop:a"]);
  assert.equal(state.noteMenu, false);

  // A card in a detached popup: nothing happens.
  state.toggleOnTop({ id: "b", onTop: false, away: true });
  assert.equal(calls.length, 2);
});

test("keeping a card on top from another tab opens the Consoles tab first", () => {
  const { scope: state, shell, window } = loadComponent("wbConsoleMenus");
  const calls = [];
  window.WBNotes = { keepOnTop: (id) => calls.push("keepOnTop:" + id) };
  const ticks = [];
  state.$nextTick = (fn) => ticks.push(fn);
  shell.$store.tabs.activate = (tab) => {
    calls.push("activate:" + tab);
    shell.$store.tabs.active = tab;
  };
  shell.$store.tabs.active = "code";

  state.toggleOnTop({ id: "a", onTop: false, away: false });
  // The card is placed only after the tab is shown: a hidden tab measures 0×0.
  assert.deepEqual(calls, ["activate:consoles"]);
  ticks.forEach((fn) => fn());
  assert.deepEqual(calls, ["activate:consoles", "keepOnTop:a"]);
});

test("a note's keep-on-top control says what a click does, and a popup card says why not", () => {
  const { scope: state } = loadComponent("wbConsoleMenus");
  assert.equal(state.noteTopTitle({ onTop: false, away: false }), "Keep on top");
  assert.equal(state.noteTopTitle({ onTop: true, away: false }), "Put back");
  assert.equal(state.noteTopTitle({ onTop: true, away: true }), "This note is in a detached window");
  assert.equal(state.noteTopIcon({ onTop: true }), "bi-pin-fill");
  assert.equal(state.noteTopIcon({ onTop: false }), "bi-pin-angle");
});
