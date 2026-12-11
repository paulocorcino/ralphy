// One read in flight and one after it, per route: a burst of triggers of the
// page (wb-read-share.ts) and the quiet time after a tab-visible read
// (wb-connection-store.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadShell, swapFetch } from "./harness.mjs";

const VISIBLE = { document: { visibilityState: "visible", hasFocus: () => true } };
// A reply whose body reads once, as a real `Response` does.
function ok(body) {
  let read = false;
  const json = () => {
    if (read) return Promise.reject(new TypeError("body stream already read"));
    read = true;
    return Promise.resolve(body);
  };
  return { ok: true, status: 200, json };
}
const BODIES = { "/api/fleet": { peers: [], repos: [] } };

const pathOf = (url) => new URL(String(url), "http://daemon").pathname;

async function settle() {
  for (let i = 0; i < 10; i++) {
    await new Promise((r) => {
      setImmediate(r);
    });
  }
}

// A page whose window hears what it is sent. The agents read and the release
// read are not under test. Every route answers at once, except the routes in
// `held`: their answers wait in `held[path]`, in the order they were asked. An
// answer called answers, and its `fail` rejects the read.
function page(t, held = []) {
  const listeners = {};
  const waiting = Object.fromEntries(held.map((path) => [path, []]));
  const calls = swapFetch(t, (url) => {
    const path = pathOf(url);
    if (waiting[path] === undefined) return Promise.resolve(ok(BODIES[path] ?? []));
    return new Promise((resolve, reject) => {
      const answer = () => resolve(ok([]));
      answer.fail = () => reject(new TypeError("failed to fetch"));
      waiting[path].push(answer);
    });
  });
  const loaded = loadShell({
    ...VISIBLE,
    window: {
      addEventListener: (type, fn) => (listeners[type] ||= []).push(fn),
      dispatchEvent: (e) => ((listeners[e.type] || []).forEach((fn) => fn(e)), true),
    },
  });
  const { state, window } = loaded;
  const projects = state.$store.projects;
  const loadAgents = projects.loadAgents;
  const loadRepos = projects.loadRepos;
  projects.loadAgents = () => {};
  projects.loadRepos = () => {};
  state.$store.release.loadRelease = () => {};
  const realSetInterval = globalThis.setInterval;
  globalThis.setInterval = () => 0;
  try {
    projects.init();
    state.init();
  } finally {
    globalThis.setInterval = realSetInterval;
    projects.loadAgents = loadAgents;
    projects.loadRepos = loadRepos;
  }
  const count = (path) => calls.filter((c) => pathOf(c.url) === path).length;
  const send = (name, detail) => window.dispatchEvent(new CustomEvent(name, { detail }));
  return { ...loaded, listeners, waiting, count, send, store: state.$store.connection };
}

test("a burst of five repos triggers sends one read in flight and one after it", async (t) => {
  const { waiting, count, send } = page(t, ["/api/repos"]);
  for (let i = 0; i < 5; i++) send("workbench:repos-reread", { git: false });
  await settle();
  assert.equal(count("/api/repos"), 1, "one read in flight");
  waiting["/api/repos"].shift()();
  await settle();
  assert.equal(count("/api/repos"), 2, "one read after it, for the four that waited");
  waiting["/api/repos"].shift()();
  await settle();
  assert.equal(count("/api/repos"), 2, "no third read");
  assert.equal(count("/api/fleet"), 2, "the fleet read shares too");
});

test("every caller of a burst reads the one shared reply body", async (t) => {
  const { waiting, send, state } = page(t, ["/api/repos"]);
  for (let i = 0; i < 5; i++) send("workbench:repos-reread", { git: false });
  await settle();
  waiting["/api/repos"].shift()();
  await settle();
  waiting["/api/repos"].shift()();
  await settle();
  assert.equal(state.$store.projects.reposError, "", "no caller found the body already read");
});

test("a failed read in flight still starts the one read after it", async (t) => {
  const { waiting, count, send } = page(t, ["/api/repos"]);
  send("workbench:repos-reread", { git: false });
  await settle();
  for (let i = 0; i < 3; i++) send("workbench:repos-reread", { git: false });
  await settle();
  waiting["/api/repos"].shift().fail();
  await settle();
  assert.equal(count("/api/repos"), 2, "one read after the failed one, for the three that waited");
  waiting["/api/repos"].shift()();
  await settle();
  send("workbench:repos-reread", { git: false });
  await settle();
  assert.equal(count("/api/repos"), 3, "a later trigger reads again");
});

test("sessions dirty reads the sessions and not the attention list", async (t) => {
  const { store, count, listeners } = page(t);
  // The attention list reads on its own event, as the component does.
  listeners["workbench:attention-reread"] = [() => void fetch("/api/attention")];
  store.LIVE_SETTLE_MS = 0;
  store.onPresencePush("sessions.dirty", {});
  await settle();
  await new Promise((r) => {
    setTimeout(r, 20);
  });
  await settle();
  assert.equal(count("/api/sessions"), 1);
  assert.equal(count("/api/attention"), 0);
});

test("a reopen within two seconds of a tab visible read sends no read", async (t) => {
  const { store, count } = page(t);
  const reads = () => count("/api/repos") + count("/api/sessions");
  let now = 1_000_000;
  t.mock.method(Date, "now", () => now);
  store.onTabVisible();
  await settle();
  const afterVisible = reads();
  assert.ok(afterVisible > 0, "the tab-visible read reads the projects");
  now += 1000;
  store.onPresenceOpen(true);
  await settle();
  assert.equal(reads(), afterVisible, "a reopen 1 s later reads nothing");
  now += 2000;
  store.onPresenceOpen(true);
  await settle();
  assert.ok(reads() > afterVisible, "a reopen 3 s after reads again");
});
