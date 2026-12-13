// Unit tests for assets/ui/wb-consoles-view.ts, the Consoles view of the Projects
// sidebar: the open project's consoles, from the desk windows joined to the
// session rows. The tests drive the component with a fake desk list and fake
// session rows, and read what its bindings read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup } from "./harness.mjs";
import { wbConsolesView } from "../assets/ui/wb-consoles-view.ts";

const PART = "wb-consoles-view.part.html";
const REPO = "acme/app";
const OTHER = "acme/other";

// A desk window as `WBConsole.list()` answers it.
function win(id, repo, name, { running = true, kind = "agent", agent = "codex" } = {}) {
  return { id, agent, name, tooltip: "", repo, kind, running, state: null, detail: undefined };
}

// A session row of `/api/sessions`, bound to the desk record `record`.
function session(id, record, repo, extra = {}) {
  return { id, repo, agent: "codex", kind: "agent", record, started_at: 0, daemon_id: "d", environment: "", ...extra };
}

// The component as Alpine builds it, on a page with `desk` (a mutable array),
// `sessions` and the open project. The test files share one process, so
// `t.after` puts the globals back.
function page(t, { desk = [], sessions = [], open = REPO, stored = new Map() } = {}) {
  const names = ["WBConsole", "document", "localStorage"];
  const saved = names.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  const heard = [];
  globalThis.WBConsole = { list: () => desk.slice() };
  globalThis.document = { addEventListener: (type, fn) => heard.push([type, fn]) };
  globalThis.localStorage = {
    getItem: (k) => stored.get(k) ?? null,
    setItem: (k, v) => stored.set(k, v),
  };
  const projects = { liveSessions: sessions, openSlug: open };
  const make = () => {
    const data = wbConsolesView();
    data.$store = { projects };
    data.init();
    return data;
  };
  const fire = (type) => {
    for (const [name, fn] of heard) if (name === type) fn();
  };
  return { make, projects, desk, fire, stored };
}

const names = (data) => data.rows().map((r) => r.id);

test("consoles view lists only the open project", (t) => {
  const desk = [win("a", REPO, "app #1"), win("b", OTHER, "other #1"), win("c", REPO, "app #2")];
  const { make } = page(t, { desk });
  const data = make();
  assert.deepEqual(names(data), ["a", "c"]);
  assert.equal(data.headText(), "CONSOLES 2");
});

test("consoles view follows the open project", (t) => {
  const desk = [win("a", REPO, "app #1"), win("b", OTHER, "other #1")];
  const { make, projects } = page(t, { desk });
  const data = make();
  assert.deepEqual(names(data), ["a"]);
  projects.openSlug = OTHER;
  assert.deepEqual(names(data), ["b"]);
  assert.equal(data.headText(), "CONSOLES 1");
});

test("consoles view names the worktree outside primary", (t) => {
  const desk = [win("a", REPO, "app #1"), win("b", REPO, "app #2")];
  const sessions = [session(1, "a", REPO), session(2, "b", REPO, { checkout: "feat-x" })];
  const { make } = page(t, { desk, sessions });
  const [primary, worktree] = make().rows();
  assert.equal(primary.worktree, "");
  assert.equal(worktree.worktree, "feat-x");
});

test("a console row shows its tokens and cost", (t) => {
  const desk = [win("a", REPO, "app #1"), win("b", REPO, "app #2")];
  const tokens = { input: 1000, output: 200, cache_read: 0, cache_write: 0 };
  const sessions = [
    session(1, "a", REPO, { usage: { tokens, cost_usd: 0.0234 } }),
    session(2, "b", REPO),
  ];
  const { make } = page(t, { desk, sessions });
  const [spent, none] = make().rows();
  assert.equal(spent.facts, "1,200 tokens · $0.02");
  assert.equal(none.facts, "");
});

test("consoles view names a row without its agent, which the title keeps", (t) => {
  const desk = [win("a", REPO, "app #1"), win("b", REPO, "app #2", { kind: "console", agent: "" })];
  const { make } = page(t, { desk });
  assert.deepEqual(
    make()
      .rows()
      .map((r) => [r.name, r.title]),
    [
      ["app #1", "app #1 (codex)"],
      ["app #2", "app #2 (console)"],
    ],
  );
});

test("consoles view keeps the open order", (t) => {
  const desk = [win("a", REPO, "app #1"), win("b", REPO, "app #2"), win("c", REPO, "app #3")];
  const sessions = [
    session(1, "a", REPO, { agent_state: { state: "working", since: "2026-12-01T00:00:00Z" } }),
    session(2, "b", REPO, { agent_state: { state: "working", since: "2026-12-01T00:00:00Z" } }),
    session(3, "c", REPO, { agent_state: { state: "waiting", since: "2026-12-01T00:00:00Z" } }),
  ];
  const { make } = page(t, { desk, sessions });
  const data = make();
  assert.deepEqual(names(data), ["a", "b", "c"]);
  sessions[0].agent_state = { state: "waiting", since: "2026-12-01T00:01:00Z" };
  sessions[2].agent_state = { state: "working", since: "2026-12-01T00:01:00Z" };
  assert.deepEqual(names(data), ["a", "b", "c"]);
  assert.deepEqual(
    data.rows().map((r) => r.dot),
    ["waiting", "live", "live"],
  );
});

test("consoles view keeps an exited console", (t) => {
  const desk = [win("a", REPO, "app #1"), win("b", REPO, "app #2", { running: false })];
  const { make, fire } = page(t, { desk, sessions: [session(1, "a", REPO)] });
  const data = make();
  assert.deepEqual(
    data.rows().map((r) => [r.id, r.exited]),
    [
      ["a", false],
      ["b", true],
    ],
  );
  desk.pop();
  fire("workbench:consoles-changed");
  assert.deepEqual(names(data), ["a"]);
});

test("consoles view says when the project has none", (t) => {
  const { make } = page(t, { desk: [win("b", OTHER, "other #1")] });
  const data = make();
  assert.equal(data.headText(), "CONSOLES 0");
  assert.equal(data.emptyText(), "No consoles. Press + to open one.");
  assert.equal(data.emptyShown(), true);
  const markup = partMarkup(PART);
  assert.match(markup, /x-text="emptyText\(\)"/u);
  assert.match(markup, /x-text="headText\(\)"/u);
});

test("consoles view keeps the fold", (t) => {
  const { make } = page(t, { desk: [win("a", REPO, "app #1")] });
  const first = make();
  assert.equal(first.folded, false);
  first.toggle();
  assert.equal(first.folded, true);
  assert.equal(make().folded, true);
  first.toggle();
  assert.equal(make().folded, false);
});

// A page `window` that counts the timers it holds, and a `document` whose
// tab is visible until a test hides it.
function clockPage(t, desk) {
  const saved = Object.getOwnPropertyDescriptor(globalThis, "window");
  t.after(() => {
    if (saved) Object.defineProperty(globalThis, "window", saved);
    else delete globalThis.window;
  });
  const timers = new Set();
  let next = 1;
  globalThis.window = {
    setInterval: () => {
      timers.add(next);
      return next++;
    },
    clearInterval: (id) => timers.delete(id),
    requestAnimationFrame: () => {
      timers.add(next);
      return next++;
    },
    matchMedia: () => ({ matches: false }),
  };
  const sessions = [session(1, "a", REPO, { agent_state: { state: "working", since: "2026-12-01T00:00:00Z" } })];
  const env = page(t, { desk, sessions });
  const data = env.make();
  document.visibilityState = "visible";
  return { data, timers, hide: () => {
    document.visibilityState = "hidden";
    env.fire("visibilitychange");
  } };
}

test("no clock runs with the consoles sidebar closed", (t) => {
  const { data, timers } = clockPage(t, [win("a", REPO, "app #1")]);
  data.sideOpen = true;
  data.syncClock();
  assert.equal(timers.size, 1, "a spinning row with the sidebar open runs the clock");
  data.sideOpen = false;
  data.syncClock();
  assert.equal(timers.size, 0, "the sidebar closed stops it");
});

test("no clock runs while the tab is hidden", (t) => {
  const { data, timers, hide } = clockPage(t, [win("a", REPO, "app #1")]);
  data.sideOpen = true;
  data.syncClock();
  assert.equal(timers.size, 1, "a visible tab runs the clock");
  hide();
  data.syncClock();
  assert.equal(timers.size, 0, "a hidden tab stops it");
});
