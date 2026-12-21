// Unit tests for assets/ui/wb-stage-chrome.ts — the console's window chrome.
// `createChrome` is driven with fake `deps` and a fake document, with no
// console and no browser.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { UI, fakeClassList } from "./harness.mjs";
import { createChrome } from "../assets/ui/wb-stage-chrome.ts";
import { createGestures } from "../assets/ui/wb-stage-stack.ts";
import { wireGear } from "../assets/ui/wb-console-gear.ts";

// A CSS length in whole pixels, as `parseInt` reads it.
const px = (value) => Number(/^-?\d+/u.exec(value)?.[0]);

// An element with the few DOM members the chrome uses. Listeners are kept so a
// test can fire them.
function fakeElement(tag = "div") {
  const listeners = {};
  return {
    tagName: tag,
    className: "",
    style: {},
    hidden: false,
    title: "",
    innerHTML: "",
    textContent: "",
    children: [],
    offsetLeft: 10,
    offsetTop: 10,
    offsetWidth: 400,
    offsetHeight: 300,
    listeners,
    classList: fakeClassList(),
    setAttribute() {},
    append(...kids) {
      this.children.push(...kids);
    },
    addEventListener(type, fn) {
      (listeners[type] ||= []).push(fn);
    },
    querySelector: () => null,
    closest: () => null,
    getBoundingClientRect: () => ({ left: 10, top: 10, width: 400, height: 300 }),
  };
}

// The page's document: elements, and listeners a test fires by type.
function fakeDocument() {
  const listeners = {};
  return {
    fullscreenEnabled: false,
    createElement: (tag) => fakeElement(tag),
    addEventListener(type, fn) {
      (listeners[type] ||= []).push(fn);
    },
    removeEventListener(type, fn) {
      listeners[type] = (listeners[type] || []).filter((f) => f !== fn);
    },
    dispatchEvent() {},
    fire(type, ev = {}) {
      for (const fn of [...(listeners[type] || [])]) fn(ev);
    },
  };
}

// Every member of `ChromeDeps`; `setWin` records its calls.
function fakeDeps(more = {}) {
  const writes = [];
  const document = fakeDocument();
  const plane = fakeElement();
  plane.offsetWidth = 4000;
  plane.offsetHeight = 3000;
  let ids = 0;
  const deps = {
    window: { addEventListener() {}, removeEventListener() {} },
    document,
    OPTS: {},
    gestures: createGestures(),
    stage: () => plane,
    workspace: () => ({ scrollLeft: 0, scrollTop: 0, clientWidth: 1200, clientHeight: 800 }),
    fences: () => [],
    focusedFence: () => null,
    applyExtent() {},
    applyLock() {},
    isLocked: () => false,
    toggleLock() {},
    autoPan: () => ({ follow() {}, stop() {} }),
    consolePrefix: () => "console",
    takenNames: () => [],
    canRename: () => true,
    startRename() {},
    fenceEl: () => null,
    fenceLocked: () => false,
    focusWin() {},
    reveal() {},
    isFull: () => false,
    toggleFull() {},
    setMax() {},
    toggleMax() {},
    newDeskId: () => "d" + ++ids,
    restoreRect: (win) => ({ left: win.offsetLeft, top: win.offsetTop }),
    sessionPresentation: () => ({ tooltip: "" }),
    renderTitle() {},
    setWin: (win, fields) => writes.push({ win, fields }),
    ...more,
  };
  return { deps, writes, document };
}

// A primary press at a point, for a pointer `pointerId`.
function press(x, y, more = {}) {
  return {
    button: 0,
    isPrimary: true,
    pointerId: 1,
    pointerType: "mouse",
    clientX: x,
    clientY: y,
    target: { closest: () => null },
    preventDefault() {},
    stopPropagation() {},
    ...more,
  };
}

test("a titlebar drag is a gesture from the press to the release, and only a moved drag writes", () => {
  const { deps, writes, document } = fakeDeps();
  const { makeDraggable } = createChrome(deps);
  const win = fakeElement();
  const handle = fakeElement();
  makeDraggable(win, handle);

  // A tap: a gesture while pressed, and nothing written.
  handle.listeners.pointerdown[0](press(100, 100));
  assert.equal(deps.gestures.active(win), true);
  document.fire("pointerup", {});
  assert.equal(deps.gestures.active(win), false);
  assert.deepEqual(writes, []);

  // A drag past the threshold writes the rect once, at the release.
  handle.listeners.pointerdown[0](press(100, 100));
  document.fire("pointermove", { pointerId: 1, buttons: 1, clientX: 160, clientY: 140 });
  document.fire("pointerup", {});
  assert.equal(deps.gestures.active(win), false);
  assert.equal(writes.length, 1);
  assert.deepEqual(Object.keys(writes[0].fields), ["rect"]);
});

// A focused terminal hears a bubbling Escape first and sends it to its
// child, so the drag listens in the capture phase and stops the key.
test("Escape ends a drag, in the capture phase, and no one else hears it", () => {
  const { deps, document } = fakeDeps();
  const phases = [];
  const add = document.addEventListener;
  document.addEventListener = (type, fn, capture) => {
    if (type === "keydown") phases.push(capture === true);
    add(type, fn);
  };
  const { makeDraggable } = createChrome(deps);
  const win = fakeElement();
  const handle = fakeElement();
  makeDraggable(win, handle);
  handle.listeners.pointerdown[0](press(100, 100));
  document.fire("pointermove", { pointerId: 1, buttons: 1, clientX: 160, clientY: 140 });
  const escape = { key: "Escape", stopped: false };
  escape.stopPropagation = () => (escape.stopped = true);
  document.fire("keydown", escape);
  assert.equal(deps.gestures.active(win), false, "the drag ended");
  assert.deepEqual(phases, [true], "the Escape listener is a capture one");
  assert.equal(escape.stopped, true, "the Escape goes no further");
});

test("a resize band is a gesture too, and a tap on it writes nothing", () => {
  const { deps, writes, document } = fakeDeps();
  const { startResize } = createChrome(deps);
  const win = fakeElement();
  const onDown = startResize(win, "se");

  onDown(press(50, 50));
  assert.equal(deps.gestures.active(win), true);
  document.fire("pointerup", {});
  assert.equal(deps.gestures.active(win), false);
  assert.deepEqual(writes, [], "a tap on a band changed nothing");

  onDown(press(50, 50));
  document.fire("pointermove", { pointerId: 1, clientX: 90, clientY: 80 });
  assert.equal(win.style.width, "440px");
  document.fire("pointerup", {});
  assert.equal(writes.length, 1);
});

test("each new window without a record takes the next place in the free cascade", () => {
  const { deps } = fakeDeps();
  const { buildChrome } = createChrome(deps);
  const lefts = [];
  for (let i = 0; i < 3; i++) {
    const { win } = buildChrome("shell", "~", null, "console");
    lefts.push(px(win.style.left));
  }
  assert.ok(lefts[0] < lefts[1] && lefts[1] < lefts[2], `cascade lefts ${lefts}`);
  // A record keeps its own rect and does not take a cascade place.
  const kept = buildChrome("shell", "~", { kind: "console", rect: { left: 7, top: 8, width: 300, height: 200 } }, "console");
  assert.equal(kept.win.style.left, "7px");
  const { win } = buildChrome("shell", "~", null, "console");
  assert.ok(px(win.style.left) > lefts[2]);
});

test("a deps member left out fails the call that needs it", () => {
  const { deps } = fakeDeps();
  delete deps.focusWin;
  const { makeDraggable } = createChrome(deps);
  const handle = fakeElement();
  makeDraggable(fakeElement(), handle);
  assert.throws(() => handle.listeners.pointerdown[0](press(100, 100)), TypeError);
});

// A fence element the spawn can measure: it has a size, and `restoreRect` gives its box.
function hostDeps(box, more = {}) {
  const host = fakeElement();
  return fakeDeps({
    focusedFence: () => "f1",
    fenceEl: () => host,
    restoreRect: () => box,
    ...more,
  });
}

// The window's box must sit inside the fence's box, below its head band
// (28px: the fake fence has no measured head).
function assertInsideFence(win, fence) {
  const box = ["left", "top", "width", "height"].map((k) => px(win.style[k]));
  const [left, top, width, height] = box;
  assert.ok(left >= fence.left && left + width <= fence.left + fence.width, `x ${box} in ${JSON.stringify(fence)}`);
  assert.ok(top >= fence.top + 28 && top + height <= fence.top + fence.height, `y ${box} in ${JSON.stringify(fence)}`);
}

test("a window born with a focused fence lands inside it and relaxes the minimum only on the short axes", () => {
  // Wide and short: only the height is below its floor.
  const wide = { left: 1000, top: 900, width: 400, height: 200 };
  let { deps } = hostDeps(wide);
  let { win } = createChrome(deps).buildChrome("shell", "~", null, "console");
  assertInsideFence(win, wide);
  assert.equal(win.style.minWidth, undefined);
  assert.equal(win.style.minHeight, win.style.height);

  // Narrow and tall: only the width is below its floor.
  const tall = { left: 1000, top: 900, width: 200, height: 600 };
  ({ deps } = hostDeps(tall));
  ({ win } = createChrome(deps).buildChrome("shell", "~", null, "console"));
  assertInsideFence(win, tall);
  assert.equal(win.style.minWidth, win.style.width);
  assert.equal(win.style.minHeight, undefined);

  // A locked fence is no host: the free cascade, with no minimum relaxed.
  ({ deps } = hostDeps({ left: 1000, top: 900, width: 200, height: 100 }, { fenceLocked: () => true }));
  ({ win } = createChrome(deps).buildChrome("shell", "~", null, "console"));
  assert.equal(win.style.minWidth, undefined);
  assert.equal(win.style.minHeight, undefined);
  assert.equal(px(win.style.left) < 1000, true, win.style.left);
});

test("a record with a rect and max is maximized after the window is on the stage; a rect alone is not", () => {
  const calls = [];
  const { deps } = fakeDeps({ setMax: (win, on) => calls.push([win, on]) });
  const { buildChrome } = createChrome(deps);
  const rect = { left: 7, top: 8, width: 300, height: 200 };
  const maxed = buildChrome("shell", "~", { kind: "console", rect, max: true }, "console");
  assert.deepEqual(calls, [[maxed.win, true]]);
  buildChrome("shell", "~", { kind: "console", rect, max: false }, "console");
  buildChrome("shell", "~", { kind: "console", max: true }, "console");
  assert.equal(calls.length, 1);
});

// pin: a raised console stays below every named layer —
// the layers are CSS values, and node lays out no page.
// The consoles climb to `Z_CEIL` (wb-stage-stack.ts) and then renormalize;
// every named layer of `01-base.css` must stay above them, or a raised
// console covers the frame chrome, a menu or a modal.
test("every named layer sits above the consoles' ceiling", () => {
  const stack = readFileSync(join(UI, "wb-stage-stack.ts"), "utf8");
  const ceil = Number(/const Z_CEIL = (\d+);/u.exec(stack)?.[1]);
  assert.ok(ceil > 0, "Z_CEIL is read from wb-stage-stack.ts");
  const base = readFileSync(join(UI, "styles", "01-base.css"), "utf8");
  const layers = [...base.matchAll(/(--z-[a-z-]+): (\d+);/gu)];
  assert.ok(layers.length > 0, "01-base.css names its layers");
  for (const [, name, value] of layers) assert.ok(Number(value) > ceil, `${name} ${value} > ${ceil}`);
});

// Every element under `el`, itself first.
function descendants(el) {
  return [el, ...(el.children ?? []).flatMap((kid) => descendants(kid))];
}

// A console with its gear wired, and the menu its gear opens.
function gearConsole({
  record = {},
  peer = false,
  desk = [record],
  groups = new Map(),
  offer,
  watching = false,
} = {}) {
  const repo = peer ? "01ARZ3NDEKTSV4RRFFQ69G5FAV/acme/app" : "~";
  const { deps, writes, document } = fakeDeps();
  const body = fakeElement("body");
  document.body = body;
  const { buildChrome } = createChrome(deps);
  const built = buildChrome("shell", repo, { kind: "console", ...record }, "console");
  for (const r of desk) r.id ??= built.win._deskId;
  const restarted = [];
  wireGear(built.win, built.gearBtn, {
    document,
    setWin: deps.setWin,
    currentDesk: () => desk,
    peerGroups: groups,
    askConfirm: () => Promise.resolve(false),
    liveSessions: () => [{ record: built.win._deskId, deactivation: offer }],
    restartWin: (win) => {
      restarted.push(win);
      return Promise.resolve();
    },
  });
  if (watching) built.win._term = { watching: true };
  built.gearBtn.listeners.click[0]({ stopPropagation() {} });
  const menu = body.children[0];
  menu.remove = () => {
    menu.removed = true;
  };
  const all = descendants(menu);
  return { ...built, writes, restarted, menu, all, body };
}

test("the title bar has a gear and no restart button", () => {
  const { win, gearBtn } = gearConsole();
  assert.equal(gearBtn.className, "session-gear");
  const classes = descendants(win).map((el) => String(el.className));
  assert.ok(classes.includes("session-gear"));
  assert.ok(!classes.includes("session-restart"));
  const { deps } = fakeDeps({ OPTS: { canLaunch: false } });
  assert.equal(createChrome(deps).buildChrome("shell", "~", null, "console").gearBtn.hidden, true);
});

test("the gear menu lists restart and always on", () => {
  const off = gearConsole();
  const texts = off.all.map((el) => el.textContent).filter(Boolean);
  assert.deepEqual(texts, ["Start new", "Always on"]);
  assert.equal(off.all.find((el) => el.tagName === "input").checked, false);
  const on = gearConsole({ record: { alwaysOn: true } });
  assert.equal(on.all.find((el) => el.tagName === "input").checked, true);
  const [restart] = off.all.filter((el) => el.tagName === "button");
  restart.listeners.click[0]({ stopPropagation() {} });
  assert.deepEqual(off.restarted, [off.win]);
  assert.equal(off.menu.removed, true);
});

test("the always on switch shows the desk record as it is when the menu opens", () => {
  const record = { alwaysOn: false };
  const { gearBtn, all, body } = gearConsole({ record: {}, desk: [record] });
  assert.equal(all.find((el) => el.tagName === "input").checked, false);
  // Another page turned it on: its change reached this page's desk view.
  record.alwaysOn = true;
  gearBtn.listeners.click[0]({ stopPropagation() {} });
  gearBtn.listeners.click[0]({ stopPropagation() {} });
  const menus = body.children;
  const input = descendants(menus.at(-1)).find((el) => el.tagName === "input");
  assert.equal(input.checked, true);
});

test("a console on another machine shows the switch disabled, with its hint", () => {
  const { all } = gearConsole({ peer: true });
  assert.equal(all.find((el) => el.tagName === "input").disabled, true);
  assert.ok(
    all.some(
      (el) =>
        el.textContent === "This console runs on another machine; it starts when you open it.",
    ),
  );
});

test("a free console of a WSL peer runs here: its switch is on offer", () => {
  const wsl = new Map([["01ARZ3NDEKTSV4RRFFQ69G5FAV", { nudgeable: true }]]);
  const { all } = gearConsole({ peer: true, groups: wsl });
  assert.equal(all.find((el) => el.tagName === "input").disabled, false);
  assert.ok(!all.some((el) => String(el.textContent).startsWith("This console runs on")));
  const agent = gearConsole({ peer: true, groups: wsl, record: { kind: "agent" } });
  assert.equal(agent.all.find((el) => el.tagName === "input").disabled, true);
});

test("the always on switch writes the record", () => {
  const { all, win, writes } = gearConsole();
  const input = all.find((el) => el.tagName === "input");
  input.checked = true;
  input.listeners.change[0]({});
  assert.deepEqual(writes, [{ win, fields: { alwaysOn: true } }]);
  input.checked = false;
  input.listeners.change[0]({});
  assert.deepEqual(writes[1].fields, { alwaysOn: false });
});

test("the gear menu offers deactivate between start new and always on", () => {
  const ready = gearConsole({ offer: { offer: "ready", ask: [] } });
  const texts = ready.all.map((el) => el.textContent).filter(Boolean);
  assert.deepEqual(texts, ["Start new", "Deactivate", "Always on"]);
  const blocked = gearConsole({ offer: { offer: "blocked", why: "cannot_continue" } });
  const [, item] = blocked.all.filter((el) => el.tagName === "button");
  assert.equal(item.disabled, true);
  assert.equal(item.title, "This agent cannot continue its conversation later.");
});

test("an always on or a watched console offers no deactivate", () => {
  const offer = { offer: "ready", ask: [] };
  for (const gear of [
    gearConsole({ offer, record: { alwaysOn: true } }),
    gearConsole({ offer, watching: true }),
  ]) {
    assert.ok(!gear.all.some((el) => el.textContent === "Deactivate"));
  }
  const peer = gearConsole({ offer, peer: true, record: { kind: "agent" } });
  assert.ok(peer.all.some((el) => el.textContent === "Deactivate"), "a peer's console asks its peer");
});
