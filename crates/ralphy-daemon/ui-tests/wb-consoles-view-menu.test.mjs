// Unit tests for the context menu of a row of the Consoles view. The page is a
// fake: windows with buttons that log their clicks, a tabs store that records
// the menu it renders, and a document that collects listeners.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup } from "./harness.mjs";
import { wbConsolesView } from "../assets/ui/wb-consoles-view.ts";
import { wireContextMenu } from "../assets/ui/wb-context-menu-touch.ts";

const NAMES = ["WBConsole", "document", "localStorage", "Element", "MouseEvent"];

function FakeEvent(type) {
  this.type = type;
}

function FakeElement() {}

function restore(t) {
  const saved = NAMES.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
}

function fakeWindow(id, log, cls = []) {
  const button = (name) => ({ click: () => log.push(`${name} ${id}`) });
  const buttons = { ".session-close": button("close") };
  const name = {
    dispatchEvent: (ev) => log.push(`${ev.type} ${id}`),
  };
  const win = {
    _deskId: id,
    _deskKind: "agent",
    _restart: () => log.push(`restart ${id}`),
    classList: { contains: (c) => cls.includes(c) },
    _term: { term: { focus: () => log.push(`focus ${id}`) } },
    querySelector: (sel) => (sel === ".session-name" ? name : (buttons[sel] ?? null)),
  };
  return win;
}

function page(t, ids, maximized = null) {
  restore(t);
  const log = [];
  const wins = ids.map((id) => fakeWindow(id, log, id === maximized ? ["maximized"] : []));
  globalThis.WBConsole = {
    list: () =>
      ids.map((id) => ({
        id,
        agent: "codex",
        name: id,
        tooltip: "",
        repo: "acme/app",
        kind: "agent",
        running: true,
      })),
    reveal: (id) => {
      log.push(`reveal ${id}`);
      return wins.find((w) => w._deskId === id) ?? null;
    },
  };
  globalThis.document = {
    addEventListener: () => {},
    querySelectorAll: () => wins,
  };
  globalThis.MouseEvent = FakeEvent;
  globalThis.localStorage = { getItem: () => null, setItem: () => {} };
  const menus = [];
  const tabs = {
    active: "consoles",
    renderMenu: (x, y, items) => menus.push({ x, y, items }),
    openConsoleTab: (id, title) => log.push(`tab ${id} ${title}`),
  };
  const data = wbConsolesView();
  data.$store = { projects: { liveSessions: [], openSlug: "acme/app" }, tabs };
  data.$nextTick = (fn) => {
    fn();
    return Promise.resolve();
  };
  data.init();
  return { data, log, menus, wins };
}

const AT = { clientX: 40, clientY: 60 };

test("the row menu lists its actions", (t) => {
  const { data, menus } = page(t, ["a"]);
  data.contextMenu({ id: "a" }, AT);
  assert.equal(menus.length, 1);
  assert.equal(menus[0].x, 40);
  assert.equal(menus[0].y, 60);
  assert.deepEqual(
    menus[0].items.map((it) => it.label),
    ["Show on canvas", "Open in tab", "Rename…", "New conversation…", "Close…"],
  );
  assert.match(
    partMarkup("wb-consoles-view.part.html"),
    /@contextmenu\.prevent="contextMenu\(r, \$event\)"/u,
  );
});

test("an agent console lists sleep before close, and its switch paints the menu again", (t) => {
  const { data, menus, wins, log } = page(t, ["a"]);
  let on = false;
  wins[0]._sleepItem = () => ({
    label: "Sleep",
    icon: "bi-moon",
    run: () => log.push("deactivate a"),
    disabled: on,
    toggle: { label: "Always on", on, disabled: false, title: "", set: (next) => (on = next) },
  });
  data.contextMenu({ id: "a" }, AT);
  const labels = menus[0].items.map((it) => it.label);
  assert.deepEqual(labels.slice(-3), ["New conversation…", "Sleep", "Close…"]);
  menus[0].items.at(-2).run();
  assert.deepEqual(log.slice(-1), ["deactivate a"]);
  menus[0].items.at(-2).toggle.set(true);
  assert.equal(menus.length, 2);
  assert.deepEqual([menus[1].x, menus[1].y], [40, 60]);
  assert.equal(menus[1].items.at(-2).disabled, true, "sleep follows Always on");
});

test("a stopped console with nothing to leave lists Start alone", (t) => {
  const { data, menus, wins } = page(t, ["a"]);
  wins[0]._restart = null;
  wins[0]._sleepItem = () => ({ label: "Start", icon: "bi-play-fill", run: () => {} });
  data.contextMenu({ id: "a" }, AT);
  assert.deepEqual(
    menus[0].items.map((it) => it.label),
    ["Show on canvas", "Open in tab", "Rename…", "Start", "Close…"],
  );
});

test("a long press opens the row menu", (t) => {
  restore(t);
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const listeners = {};
  const sent = [];
  const row = {
    dispatchEvent: (ev) => sent.push(ev),
    isConnected: true,
  };
  globalThis.Element = FakeElement;
  globalThis.MouseEvent = FakeEvent;
  const target = Object.assign(new FakeElement(), row, {
    closest: (sel) => (sel.includes(".console-row") ? target : null),
  });
  globalThis.document = {
    addEventListener: (name, fn) => {
      (listeners[name] ??= []).push(fn);
    },
    removeEventListener: () => {},
    querySelector: () => null,
    elementFromPoint: () => target,
  };
  const win = { addEventListener: () => {}, removeEventListener: () => {} };
  wireContextMenu(win, globalThis.document);
  const press = { pointerType: "touch", isPrimary: true, target, clientX: 5, clientY: 6 };
  for (const fn of listeners.pointerdown) fn(press);
  t.mock.timers.tick(600);
  assert.deepEqual(
    sent.map((ev) => ev.type),
    ["contextmenu"],
  );
});

test("restart from the consoles view restarts the console", (t) => {
  const { data, menus, log } = page(t, ["a"]);
  data.contextMenu({ id: "a" }, AT);
  const [, , , restart, close] = menus[0].items;
  restart.run();
  assert.deepEqual(log, ["restart a"]);
  close.run();
  assert.deepEqual(log, ["restart a", "close a"]);
  assert.equal(close.danger, true);
});

test("an action on a gone console does nothing", (t) => {
  const { data, menus, log } = page(t, ["a"]);
  data.contextMenu({ id: "gone" }, AT);
  for (const it of menus[0].items.slice(2)) it.run();
  assert.deepEqual(log, ["reveal gone"]);
});

test("under a maximized console the canvas action is off and the tab action opens a tab", (t) => {
  const { data, menus, log } = page(t, ["a", "b"], "a");
  data.contextMenu({ id: "b" }, AT);
  const [canvas, tab] = menus[0].items;
  assert.equal(canvas.disabled, true);
  tab.run();
  assert.deepEqual(log, ["tab b b (codex)", "focus b"]);
  data.contextMenu({ id: "a" }, AT);
  assert.equal(menus[1].items[0].disabled, false);
});
