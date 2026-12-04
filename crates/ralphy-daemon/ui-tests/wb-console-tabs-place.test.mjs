// Consoles in their own tab: the console module moves the windows into the
// tab's pane and back, and the stage's rules leave a window in a tab alone.
import { afterEach, test } from "node:test";
import assert from "node:assert/strict";
import { fakeClassList, loadComponent, loadShell } from "./harness.mjs";
import { WBColumns } from "../assets/ui/wb-columns.ts";
import { createPlace } from "../assets/ui/wb-console-place.ts";
import { createStageWindow } from "../assets/ui/wb-stage-window.ts";
import { createDormancy } from "../assets/ui/wb-console-dormancy.ts";
import { createStack } from "../assets/ui/wb-stage-stack.ts";
import { idLookups } from "./fake-document.mjs";

// The store reaches `WBViewer` as a bare global: each test puts the real one back.
const realViewer = globalThis.WBViewer;
afterEach(() => {
  globalThis.WBViewer = realViewer;
});

// A small DOM: a parent keeps its children, and `append` moves a child.
function parent(name) {
  const el = {
    name,
    children: [],
    append(child) {
      const from = child.parentElement;
      if (from) from.children.splice(from.children.indexOf(child), 1);
      el.children.push(child);
      child.parentElement = el;
    },
    querySelectorAll: (sel) => el.children.filter((c) => "." + c.className === sel),
  };
  return el;
}

// An element `document.createElement` makes: the shadow and its parts.
function node() {
  const el = parent("node");
  const appendOne = el.append;
  Object.assign(el, {
    append: (...kids) => kids.forEach((k) => appendOne(k)),
    className: "",
    title: "",
    textContent: "",
    style: {},
    parentElement: null,
    listeners: {},
    addEventListener: (type, fn) => (el.listeners[type] = fn),
    querySelector: (sel) => el.children.find((c) => "." + c.className === sel) || null,
    remove() {
      const from = el.parentElement;
      if (from) from.children.splice(from.children.indexOf(el), 1);
      el.parentElement = null;
    },
  });
  return el;
}

const shadowsOf = (stage) => stage.children.filter((c) => c.className === "console-shadow");

function consoleWin(id, classes = []) {
  const vars = {};
  return {
    _deskId: id,
    parentElement: null,
    dataset: {},
    vars,
    style: {
      left: "40px",
      top: "50px",
      width: "600px",
      height: "400px",
      setProperty: (k, v) => (vars[k] = v),
      removeProperty: (k) => delete vars[k],
    },
    classList: fakeClassList(...classes),
  };
}

const rectOf = (w) => ({ left: w.style.left, top: w.style.top, width: w.style.width, height: w.style.height });

// The stage with the windows `ids`, and the pane of the console tabs.
function placePage(ids, paneWidth = 1280) {
  const stage = parent("stage");
  const pane = parent("pane");
  pane.clientWidth = paneWidth;
  const wins = ids.map((id) => consoleWin(id));
  for (const w of wins) stage.append(w);
  const sent = [];
  const focused = [];
  const moved = [];
  const place = createPlace({
    document: { dispatchEvent: (e) => sent.push([e.type, e.detail]), createElement: () => node() },
    stage: () => stage,
    tabsPane: () => pane,
    pageWindows: () => [...stage.children, ...pane.children].filter((w) => w._deskId),
    focusWin: (w) => focused.push(w._deskId),
    moved: (w) => moved.push(w._deskId),
  });
  const byId = Object.fromEntries(wins.map((w) => [w._deskId, w]));
  return { place, stage, pane, byId, sent, focused, moved };
}

test("a console's window moves into the tab's pane and back, with its rect and its classes", () => {
  const p = placePage(["w1", "w2"]);
  const w1 = p.byId.w1;
  w1.classList.toggle("maximized", true);
  p.place.placeTabs(["w1"], [["w1"]]);
  assert.equal(w1.parentElement, p.pane);
  assert.equal(p.byId.w2.parentElement, p.stage);
  assert.ok(w1.classList.contains("in-tab") && w1.classList.contains("tab-shown"));
  assert.deepEqual(p.focused, ["w1"]);
  assert.deepEqual(p.moved, ["w1"]);
  assert.deepEqual(p.sent, [["workbench:columns-leave", { ids: ["w1"] }]], "a column leaves the grid");

  p.moved.length = 0;
  p.place.placeTabs([], null);
  assert.equal(w1.parentElement, p.stage);
  assert.equal(w1.classList.contains("in-tab"), false);
  assert.equal(w1.classList.contains("tab-shown"), false);
  assert.ok(w1.classList.contains("maximized"), "the desk's maximize is the window's again");
  assert.deepEqual(rectOf(w1), { left: "40px", top: "50px", width: "600px", height: "400px" });
  assert.deepEqual(w1.vars, {}, "no box of the tab is left on the stage");
  assert.deepEqual(p.moved, ["w1"]);
  assert.equal(p.sent.length, 1, "going back to the stage sends nothing");
});

test("a console in its own tab leaves its shadow on the stage, at its rect and with its name", () => {
  const p = placePage(["w1", "w2"]);
  const w1 = p.byId.w1;
  w1._deskConsoleName = "api";
  w1._deskAgent = null;
  p.place.placeTabs(["w1"], [["w1"]]);
  p.place.placeTabs(["w1"], [["w1"]]);
  const [sh, ...more] = shadowsOf(p.stage);
  assert.equal(more.length, 0, "one shadow for one console");
  assert.equal(sh, w1._tabShadow);
  assert.deepEqual(rectOf(sh), rectOf(w1));
  assert.equal(sh.querySelector(".console-shadow-name").textContent, "api (console)");
  sh.listeners.click();
  assert.deepEqual(p.sent.at(-1), ["workbench:console-tab-show", { id: "w1" }]);

  p.place.placeTabs([], null);
  assert.deepEqual(shadowsOf(p.stage), [], "back on the stage, the console is its own place");
  assert.equal(w1._tabShadow, null);

  // A console that leaves the page while it is in a tab takes its shadow along.
  p.place.placeTabs(["w1"], [["w1"]]);
  p.pane.children.splice(p.pane.children.indexOf(w1), 1);
  p.place.placeTabs([], null);
  assert.deepEqual(shadowsOf(p.stage), []);
});

test("a click on a console's shadow shows that console's tab", () => {
  const listeners = {};
  const { state, window } = loadShell({
    document: { addEventListener: (type, fn) => (listeners[type] ||= []).push(fn) },
  });
  window.WBView = { patch() {}, read: () => null };
  window.Alpine.nextTick = (fn) => fn();
  globalThis.WBViewer = { setActive() {}, width: () => 1280, close() {} };
  window.WBConsole = {
    placeTabs() {},
    list: () => [{ id: "w1", name: "", agent: "codex" }],
    isRelaunching: () => false,
    refitAll() {},
  };
  const tabs = state.$store.tabs;
  tabs.init();
  tabs.openConsoleTab("w1", "codex");
  tabs.activate("consoles");
  const show = (id) => (listeners["workbench:console-tab-show"] || []).forEach((fn) => fn({ detail: { id } }));
  show("w1");
  assert.equal(tabs.active, "console:w1");
  tabs.activate("consoles");
  show("w9");
  assert.equal(tabs.active, "consoles", "a console with no tab changes nothing");
});

test("only the active tab's window is shown, and a second call moves nothing", () => {
  const p = placePage(["w1", "w2", "w3"]);
  p.place.placeTabs(["w1", "w2", "w9"], [["w2"]]);
  assert.equal(p.byId.w1.classList.contains("tab-shown"), false);
  assert.ok(p.byId.w2.classList.contains("tab-shown"));
  assert.equal(p.byId.w3.parentElement, p.stage);
  p.moved.length = 0;
  p.place.placeTabs(["w1", "w2"], [["w2"]]);
  assert.deepEqual(p.moved, []);
  p.place.placeTabs(["w1", "w2"], [["w1"]]);
  assert.deepEqual(p.moved, ["w1", "w2"], "the shown window changes, nothing moves");
  assert.equal(p.sent.length, 1);
});

test("a tab's grid gives each window its box, and a phone width paints only the first", () => {
  const p = placePage(["w1", "w2", "w3"]);
  p.place.placeTabs(["w1", "w2", "w3"], [["w1"], ["w2", "w3"]]);
  const { w1, w2, w3 } = p.byId;
  assert.deepEqual(w1.vars, {
    "--tab-col-index": "0",
    "--tab-col-count": "2",
    "--tab-row-index": "0",
    "--tab-row-count": "1",
  });
  assert.deepEqual(w3.vars, {
    "--tab-col-index": "1",
    "--tab-col-count": "2",
    "--tab-row-index": "1",
    "--tab-row-count": "2",
  });
  assert.ok([w1, w2, w3].every((w) => w.classList.contains("tab-shown") && w.classList.contains("tab-grid")));
  assert.deepEqual(p.focused, ["w1"], "the first console of the tab takes the focus mark");

  const phone = placePage(["w1", "w2"], 400);
  phone.place.placeTabs(["w1", "w2"], [["w1"], ["w2"]]);
  assert.ok(phone.byId.w1.classList.contains("tab-shown"));
  assert.equal(phone.byId.w2.classList.contains("tab-shown"), false);
  assert.equal(phone.byId.w1.vars["--tab-col-count"], "1");
  assert.ok(phone.byId.w1.classList.contains("tab-grid"), "Restore still shows: the tab holds two consoles");

  const lone = placePage(["w1"]);
  lone.place.placeTabs(["w1"], [["w1"]]);
  assert.equal(lone.byId.w1.classList.contains("tab-grid"), false, "a tab of one console has no Restore");
});

// A window that measures, with the classes `classes`.
function measuredWin(classes) {
  return {
    offsetLeft: 0,
    offsetTop: 0,
    offsetWidth: 1280,
    offsetHeight: 700,
    style: { left: "40px", top: "50px", width: "600px", height: "400px" },
    classList: fakeClassList(...classes),
  };
}

test("the rect of a console in its tab is its stage rect, never the pane's box", () => {
  const sw = createStageWindow({
    document: { fullscreenElement: null },
    workspace: () => null,
    stage: () => null,
    focusWin() {},
    setWin() {},
    heldByFence: () => false,
    refreshCover() {},
  });
  assert.deepEqual(sw.restoreRect(measuredWin(["in-tab"])), { left: 40, top: 50, width: 600, height: 400 });
  assert.deepEqual(sw.restoreRect(measuredWin([])), { left: 0, top: 0, width: 1280, height: 700 });
});

// The dormancy of the windows `wins`, each `[classes, visible]`.
function dormancyOf(wins) {
  const els = wins.map(([classes, visible]) => {
    return { _visible: visible, classList: fakeClassList(...classes) };
  });
  const d = createDormancy({
    window: { addEventListener() {} },
    document: { addEventListener() {} },
    wins: new Set(els),
    stack: { setFocusHook() {} },
    sync: { hasPending: () => false },
    applyKeyBar() {},
    budget: () => ({ scheduleGpu() {} }),
    fillsViewport: (w) => w.classList.contains("maximized"),
    isFull: () => false,
    windowShown: () => true,
    attachTerminal: () => null,
    scheduleDeskFlush() {},
    revivePlaceholders: async () => {},
  });
  return { d, els };
}

test("a console in its tab covers no window of the stage, and none covers it", () => {
  const { d, els } = dormancyOf([
    [["in-tab", "tab-shown", "maximized"], true],
    [[], true],
    [["maximized"], true],
  ]);
  const [tabbed, floating] = els;
  assert.equal(d.isCovered(tabbed), false, "the stage's maximize does not cover the tab");
  assert.equal(d.isCovered(floating), true, "the stage's own maximize still covers");
  const alone = dormancyOf([
    [["in-tab", "tab-shown", "maximized"], true],
    [[], true],
  ]);
  assert.equal(alone.d.isCovered(alone.els[1]), false, "the tab's window covers nothing on the stage");
});

test("the console of the active tab stays awake though the stage's observer calls it outside", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { d, els } = dormancyOf([[["in-tab", "tab-shown"], false]]);
  const [win] = els;
  win._term = { sessionId: 7 };
  assert.equal(d.applyDormancy(win), "hold");
  t.mock.timers.tick(60000);
  assert.notEqual(win._dormant, true);
});

test("a console in its own tab cannot be opened as a column, and its row says why", () => {
  const groups = WBColumns.listFold({
    rows: [
      { id: "w1", agent: "codex", kind: "agent" },
      { id: "w2", agent: "claude", kind: "agent" },
    ],
    columns: [],
    from: null,
    tabbed: ["w2"],
  });
  const [w1, w2] = groups[0].rows;
  assert.equal(w1.enabled, true);
  assert.equal(w2.enabled, false);
  assert.equal(w2.swappable, false, "Switch does not take it out of its tab");
  assert.equal(w2.reason, WBColumns.REASON_TAB);
});

test("the + and Go-to show the tab of a console that has one", () => {
  const { scope: menu, shell } = loadComponent("wbConsoleTabMenu");
  globalThis.WBViewer = { setActive() {}, width: () => 1280, close() {} };
  const tabs = shell.$store.tabs;
  const realConsole = globalThis.WBConsole;
  globalThis.WBConsole = { ...realConsole, placeTabs: () => [], refitAll() {} };
  try {
    tabs.openConsoleTab("w2", "claude");
    tabs.setTabGrid("console:w2", [["w2"], ["w3"]]);
    tabs.activate("consoles");
    const row = { id: "w3", enabled: false, reason: WBColumns.REASON_TAB };
    assert.equal(menu.rowOff(row), false);
    menu.pick(row);
    assert.equal(tabs.active, "console:w2");
    assert.deepEqual(
      tabs.tabs.map((t) => t.id),
      ["consoles", "console:w2"],
    );

    tabs.activate("consoles");
    const { scope: menus } = loadComponent("wbConsoleMenus", {
      from: { state: shell, window: globalThis.window, document: globalThis.document },
    });
    menus.revealWindow("w3");
    assert.equal(tabs.active, "console:w2");
  } finally {
    globalThis.WBConsole = realConsole;
  }
});

const matches = (el, sel) =>
  sel.split(",").some((p) =>
    p
      .trim()
      .split(".")
      .filter(Boolean)
      .every((c) => el.classList.contains(c)),
  );

const root = (els) => ({ querySelectorAll: (sel) => els.filter((el) => matches(el, sel)) });

// A document whose `#workspace` and `#console-tabs-pane` answer the selector
// of the focus mark.
function stackPage(onStage, inPane) {
  const ids = { workspace: root(onStage), "console-tabs-pane": root(inPane) };
  return { ...idLookups((id) => ids[id] ?? null) };
}

function surface() {
  return {
    style: { zIndex: "" },
    classList: fakeClassList("session-window"),
  };
}

test("one focus mark on the page: focusing a window clears the mark of a window in a tab", () => {
  const onStage = surface();
  const tabbed = surface();
  const stack = createStack(stackPage([onStage], [tabbed]));
  stack.focusWin(tabbed);
  stack.focusWin(onStage);
  assert.equal(tabbed.classList.contains("focused"), false);
  stack.focusWin(tabbed);
  assert.equal(onStage.classList.contains("focused"), false);
});

// The column list of a console in a tab works on the tab's grid.
function sliceShell() {
  const { scope: state, shell } = loadComponent("wbColumns", { magics: { $nextTick: () => {}, $refs: {} } });
  globalThis.WBViewer = { setActive() {}, width: () => 1280, close() {} };
  const tabs = shell.$store.tabs;
  const calls = [];
  const realConsole = globalThis.WBConsole;
  const rows = ["w1", "w2", "w3", "w4"].map((id) => ({ id, agent: "codex", kind: "agent", name: null }));
  globalThis.WBConsole = {
    ...realConsole,
    placeTabs: (held, grid) => calls.push(["place", grid]),
    applyColumns: () => calls.push(["stage"]),
    columnRoster: () => ({ rows, fences: [], membership: {}, detached: {} }),
    columnMeasure: () => ({ viewport: 1920 }),
    focusColumn: (id) => calls.push(["focus", id]),
    focusedId: () => "w1",
    list: () => rows,
    isRelaunching: () => false,
    refitAll() {},
  };
  return { state, tabs, calls, restore: () => (globalThis.WBConsole = realConsole) };
}

test("Slice in a tab opens and swaps in the tab's grid, and never paints the stage", () => {
  const { state, tabs, calls, restore } = sliceShell();
  try {
    tabs.openConsoleTab("w1", "codex");
    tabs.openConsoleTab("w4", "codex");
    tabs.activate("console:w1");
    state.toggleColumnMenu("w1");
    const rows = Object.fromEntries(state.columnGroups.flatMap((g) => g.rows).map((r) => [r.id, r]));
    assert.equal(rows.w2.enabled, true);
    assert.equal(rows.w4.enabled, false, "a console of another tab is not opened here");
    calls.length = 0;
    state.openColumn("w2");
    assert.deepEqual(tabs.tabOf("w2").grid, [["w1"], ["w2"]]);
    state.columnFrom = "w2";
    state.swapColumn("w3");
    assert.deepEqual(tabs.tabOf("w3").grid, [["w1"], ["w3"]]);
    assert.equal(tabs.holds("w2"), false, "the console swapped out goes back to the stage");
    assert.equal(calls.filter(([k]) => k === "stage").length, 0, "the stage's columns are not painted");
    assert.deepEqual(state.columns, [], "the stage's grid does not change");
  } finally {
    restore();
  }
});

test("Alt+Shift+arrows walk the grid of the active console tab", () => {
  const { state, tabs, calls, restore } = sliceShell();
  try {
    tabs.openConsoleTab("w1", "codex");
    tabs.setTabGrid("console:w1", [["w1"], ["w2"]]);
    calls.length = 0;
    assert.equal(state.arrowStep("x", 1), true);
    assert.deepEqual(
      calls.filter(([k]) => k === "focus"),
      [["focus", "w2"]],
    );
  } finally {
    restore();
  }
});

test("the + menu shows a reason on a console it cannot pick, and none on one it can", () => {
  const { scope: state } = loadComponent("wbConsoleTabMenu");
  assert.equal(state.rowTitle({ enabled: true, reason: "x" }), "");
  assert.equal(state.rowTitle({ enabled: false, reason: "busy" }), "busy");
  assert.equal(state.rowTitle({ enabled: false }), "");
  assert.equal(state.groupKey({ fence: { id: "f" } }), "f");
  assert.equal(state.groupKey({ fence: null }), "-loose");
  state.menuAt = { top: 5, left: 7 };
  assert.equal(state.menuStyle(), "top: 5px; left: 7px");
});

test("the + menu keeps its anchor when it fits and clamps its rendered width to the viewport", async () => {
  const realConsole = globalThis.WBConsole;
  try {
    for (const { viewport, width, anchor, left } of [
      { viewport: 1440, width: 380, anchor: 200, left: 200 },
      { viewport: 960, width: 380, anchor: 850, left: 572 },
      { viewport: 320, width: 304, anchor: 290, left: 8 },
      { viewport: 240, width: 224, anchor: 210, left: 8 },
    ]) {
      let render;
      const { scope: state, window } = loadComponent("wbConsoleTabMenu", {
        magics: {
          $nextTick: () => new Promise((resolve) => { render = resolve; }),
          $refs: { menu: { getBoundingClientRect: () => ({ width }) } },
        },
      });
      window.innerWidth = viewport;
      globalThis.WBConsole = {
        ...realConsole,
        columnRoster: () => ({ rows: [], fences: [], membership: {}, detached: {} }),
      };
      const opened = state.toggle({ left: anchor, bottom: 30 });
      assert.equal(state.open, true);
      assert.deepEqual(state.menuAt, { top: 34, left: anchor }, "measure after render");
      render();
      await opened;
      assert.deepEqual(state.menuAt, { top: 34, left });
      assert.equal(state.menuStyle(), `top: 34px; left: ${left}px`);
    }
  } finally {
    globalThis.WBConsole = realConsole;
  }
});
