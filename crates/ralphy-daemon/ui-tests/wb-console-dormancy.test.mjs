// Unit tests for assets/ui/wb-console-dormancy.ts — sleep, wake, the cover
// rule and the resume. `createDormancy` is driven with stubs and no DOM.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createDormancy } from "../assets/ui/wb-console-dormancy.ts";
import { fakeClassList } from "./harness.mjs";

// A page that records every listener added to it, as `<target>:<type>`.
function page() {
  const added = [];
  const handlers = {};
  const target = (name) => ({
    addEventListener(type, handler) {
      added.push(`${name}:${type}`);
      handlers[`${name}:${type}`] = handler;
    },
  });
  return { added, handlers, document: target("document"), window: target("window") };
}

function dormancy(p, wins = new Set()) {
  return createDormancy({
    window: p.window,
    document: p.document,
    wins,
    stack: { setFocusHook() {} },
    sync: { hasPending: () => false },
    applyKeyBar() {},
    budget: () => ({ scheduleGpu() {} }),
    fillsViewport: () => false,
    isFull: () => false,
    windowShown: () => true,
    attachTerminal: () => null,
    scheduleDeskFlush() {},
    revivePlaceholders: async () => {},
  });
}

test("the dormancy registers no listener until listen(), then the page listeners in order", () => {
  const p = page();
  const d = dormancy(p);
  assert.deepEqual(p.added, []);
  d.listen();
  // A page without `visualViewport` (the popup, this harness) gets no inset
  // publisher.
  assert.deepEqual(p.added, [
    "document:visibilitychange",
    "window:pagehide",
    "document:workbench:action",
    "document:workbench:tab-shown",
  ]);
});

test("a hidden page tells each console, and a visible one takes it back before the resume", () => {
  const p = page();
  const hooks = [];
  p.window.WBDaemon = { onPageResume: (fn) => hooks.push(fn) };
  const said = [];
  const win = { _term: { notePage: (hidden) => said.push(hidden ? "hidden" : "shown"), resume: () => said.push("resume") } };
  const d = dormancy(p, new Set([win]));
  d.listen();
  d.followPageResume();
  p.document.visibilityState = "hidden";
  p.handlers["document:visibilitychange"]();
  p.document.visibilityState = "visible";
  // The console is built before the daemon door, so its listener runs first,
  // and the door's resume reaches the hook after it.
  p.handlers["document:visibilitychange"]();
  for (const fn of hooks) fn(false, "visible");
  p.handlers["window:pagehide"]();
  assert.deepEqual(said, ["hidden", "shown", "resume", "hidden"]);
});

// A file tab hides the Consoles tab with `visibility: hidden`, so the observer
// still calls every console visible. The tab change itself re-asks the rule.
test("hiding the Consoles tab puts its consoles to sleep, and showing it wakes them", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const p = page();
  const disposed = [];
  const attached = [];
  const body = { replaceWith() {} };
  const win = {
    _visible: true,
    _termWiring: {},
    _term: { sessionId: 7, daemonId: "local-host", watching: false, dispose: (why) => disposed.push(why) },
    classList: fakeClassList(),
    querySelector: () => body,
  };
  let shown = true;
  const d = createDormancy({
    window: p.window,
    document: { ...p.document, createElement: () => ({}) },
    wins: new Set([win]),
    stack: { setFocusHook() {} },
    sync: { hasPending: () => false },
    applyKeyBar() {},
    budget: () => ({ scheduleGpu() {} }),
    fillsViewport: () => false,
    isFull: () => false,
    windowShown: () => shown,
    attachTerminal: (_body, opts) => {
      attached.push({ id: opts.id, daemon: opts.daemon });
      return { sessionId: opts.id };
    },
    scheduleDeskFlush() {},
    revivePlaceholders: async () => {},
  });
  d.listen();
  shown = false;
  p.handlers["document:workbench:tab-shown"]({ detail: { id: "file:a.md" } });
  t.mock.timers.tick(15000);
  assert.equal(win._dormant, true);
  assert.deepEqual(disposed, ["dormant"]);
  shown = true;
  p.handlers["document:workbench:tab-shown"]({ detail: { id: "consoles" } });
  assert.deepEqual(attached, [{ id: 7, daemon: "local-host" }]);
  assert.equal(win._dormant, false);
});

// Each trigger asks for its own work: a returning page revives its
// placeholders, and a new link also sends the desk changes kept while it was
// down. A heartbeat loss on a page in front does neither.
test("a page resume routes the placeholder revival and the desk flush by trigger", () => {
  const table = [
    { trigger: "heartbeat", pending: true, revived: 0, flushed: [] },
    { trigger: "visible", pending: true, revived: 1, flushed: [] },
    { trigger: "online", pending: true, revived: 1, flushed: [0] },
    { trigger: "online", pending: false, revived: 1, flushed: [] },
  ];
  for (const { trigger, pending, revived, flushed } of table) {
    const p = page();
    const hooks = [];
    p.window.WBDaemon = { onPageResume: (fn) => hooks.push(fn) };
    let revives = 0;
    const flushes = [];
    createDormancy({
      window: p.window,
      document: p.document,
      wins: new Set(),
      stack: { setFocusHook() {} },
      sync: { hasPending: () => pending },
      applyKeyBar() {},
      budget: () => ({ scheduleGpu() {} }),
      fillsViewport: () => false,
      isFull: () => false,
      windowShown: () => true,
      attachTerminal: () => null,
      scheduleDeskFlush: (ms) => flushes.push(ms),
      revivePlaceholders: () => {
        revives += 1;
      },
    }).followPageResume();
    for (const fn of hooks) fn(true, trigger);
    const name = `${trigger}, desk changes ${pending ? "pending" : "none"}`;
    assert.equal(revives, revived, `${name}: placeholder revivals`);
    assert.deepEqual(flushes, flushed, `${name}: desk flushes`);
  }
});

// A covered console that sleeps, whose session is `id`.
function asleep(id) {
  const body = { replaceWith: (fresh) => { win.body = fresh; } };
  const win = {
    body,
    _visible: true,
    _covered: true,
    _dormant: true,
    _dormantSession: id,
    _dormantTimer: null,
    _term: null,
    _termWiring: {},
    classList: fakeClassList("dormant"),
    querySelector: () => win.body,
  };
  return win;
}

// The cover goes from every console at once, so one that throws while it wakes
// must not keep the next ones asleep (#904, #925).
test("a console that throws while it wakes stays asleep, and the next one wakes", (t) => {
  const logged = t.mock.method(console, "error", () => {});
  const p = page();
  const first = asleep(7);
  const second = asleep(8);
  let broken = true;
  const d = createDormancy({
    window: p.window,
    document: { ...p.document, createElement: () => ({ replaceWith() {} }) },
    wins: new Set([first, second]),
    stack: { setFocusHook() {} },
    sync: { hasPending: () => false },
    applyKeyBar() {},
    budget: () => ({ scheduleGpu() {} }),
    fillsViewport: () => false,
    isFull: () => false,
    windowShown: () => true,
    attachTerminal: (_body, opts) => {
      if (opts.id === 7 && broken) throw new Error("no terminal");
      return { sessionId: opts.id };
    },
    scheduleDeskFlush() {},
    revivePlaceholders: async () => {},
  });
  const halfBuilt = first.body;
  assert.doesNotThrow(() => d.refreshCover());
  assert.equal(second._term?.sessionId, 8, "the next console wakes");
  assert.deepEqual(
    [first._dormant, first.classList.contains("dormant"), first._dormantSession, first._term],
    [true, true, 7, null],
  );
  assert.notEqual(first.body, halfBuilt, "the next wake builds in a new body");
  assert.equal(logged.mock.callCount(), 1);
  broken = false;
  d.applyDormancy(first);
  assert.equal(first._term?.sessionId, 7, "it wakes at the next ask");
});
