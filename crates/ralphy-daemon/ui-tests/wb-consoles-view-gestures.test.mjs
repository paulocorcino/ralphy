// Unit tests for the click and the tap on a row of the Consoles view. The page
// is a fake: a workspace box, windows with boxes and a class list, and a tabs
// store that logs each call.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup } from "./harness.mjs";
import { wbConsolesView } from "../assets/ui/wb-consoles-view.ts";
import { inView, isTap } from "../assets/ui/wb-consoles-view-gestures.ts";

const REPO = "acme/app";
const VIEWPORT = { left: 0, top: 0, right: 1000, bottom: 800 };
const NEAR = { left: 100, top: 100, right: 400, bottom: 300 };
const FAR = { left: 3000, top: 100, right: 3300, bottom: 300 };

function fakeWindow(id, box) {
  const classes = new Set();
  return {
    _deskId: id,
    offsetWidth: 1,
    classList: {
      add: (c) => classes.add(c),
      remove: (c) => classes.delete(c),
      contains: (c) => classes.has(c),
    },
    addEventListener: () => {},
    getBoundingClientRect: () => box,
  };
}

function page(t, boxes, { active = "consoles" } = {}) {
  const names = ["WBConsole", "document", "localStorage"];
  const saved = names.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  const log = [];
  const wins = Object.entries(boxes).map(([id, box]) => fakeWindow(id, box));
  globalThis.WBConsole = {
    list: () =>
      wins.map((w) => ({
        id: w._deskId,
        agent: "codex",
        name: w._deskId,
        tooltip: "",
        repo: REPO,
        kind: "agent",
        running: true,
      })),
    reveal: (id, slide) => {
      log.push(`reveal ${id}`);
      if (slide === true) log.push("slide");
      return { _term: { term: { focus: () => {} } } };
    },
  };
  globalThis.document = {
    addEventListener: () => {},
    querySelector: () => ({ getBoundingClientRect: () => VIEWPORT }),
    querySelectorAll: () => wins,
  };
  globalThis.localStorage = { getItem: () => null, setItem: () => {} };
  const tabs = {
    active,
    tabOf: () => null,
    activate(tab) {
      this.active = tab;
    },
  };
  const data = wbConsolesView();
  data.$store = { projects: { liveSessions: [], openSlug: REPO }, tabs };
  data.$nextTick = (fn) => {
    fn();
    return Promise.resolve();
  };
  data.init();
  data.sideOpen = true;
  return { data, log, wins };
}

test("a click flashes a window in view", (t) => {
  const { data, log, wins } = page(t, { a: NEAR, b: FAR });
  data.click({ id: "a" }, { pointerType: "mouse" });
  assert.equal(data.isSelected({ id: "a" }), true);
  assert.equal(wins[0].classList.contains("console-flash"), true);
  assert.equal(wins[1].classList.contains("console-flash"), false);
  assert.deepEqual(log, []);
  assert.equal(data.sideOpen, true);
  assert.match(partMarkup("wb-consoles-view.part.html"), /@click="click\(r, \$event\)"/u);
  assert.match(partMarkup("wb-consoles-view.part.html"), /@dblclick="reveal\(r\)"/u);
});

test("a click never moves the canvas", (t) => {
  const { data, log, wins } = page(t, { a: NEAR, b: FAR });
  data.click({ id: "b" }, { pointerType: "mouse" });
  assert.equal(data.isSelected({ id: "b" }), true);
  assert.equal(wins[1].classList.contains("console-flash"), false);
  assert.deepEqual(log, []);
  const other = page(t, { a: NEAR }, { active: "file:x" });
  other.data.click({ id: "a" }, { pointerType: "mouse" });
  assert.equal(other.wins[0].classList.contains("console-flash"), false);
  assert.deepEqual(other.log, []);
});

test("a tap closes the sidebar and reveals", (t) => {
  const { data, log, wins } = page(t, { a: NEAR });
  const order = [];
  Object.defineProperty(data, "sideOpen", {
    get: () => true,
    set: (v) => {
      order.push(`sideOpen ${v}`);
    },
  });
  const reveal = data.reveal;
  data.reveal = (row) => {
    order.push("reveal");
    reveal.call(data, row);
  };
  data.click({ id: "a" }, { pointerType: "touch" });
  assert.deepEqual(order, ["sideOpen false", "reveal"]);
  assert.deepEqual(log, ["reveal a", "slide"]);
  assert.equal(data.isSelected({ id: "a" }), true);
  assert.equal(wins[0].classList.contains("console-flash"), false);
});

test("inView and isTap read their inputs", () => {
  assert.equal(inView(NEAR, VIEWPORT), true);
  assert.equal(inView(FAR, VIEWPORT), false);
  assert.equal(isTap({ pointerType: "touch" }), true);
  assert.equal(isTap({ pointerType: "mouse" }), false);
  assert.equal(isTap(), false);
});
