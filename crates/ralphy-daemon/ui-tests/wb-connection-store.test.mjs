// Unit tests for assets/ui/wb-connection-store.ts, the Alpine store
// `connection`: the session, the presence socket and its heartbeat, the page
// build and the write locks. A store test builds it without Alpine (ADR-0073
// D3, D6), as `main.ts` builds it for `Alpine.store`. A page test builds the
// page with `loadShell`, whose window hears what it is sent, and runs the
// `init()` of the store `projects` and of `shell()`, so the events the store
// sends reach their listeners as on the page.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent, loadShell, swapFetch } from "./harness.mjs";
import { connectionStore } from "../assets/ui/wb-connection-store.ts";
import { WBDeskSink } from "../assets/ui/wb-desk-sink.ts";

const VISIBLE = { document: { visibilityState: "visible", hasFocus: () => true } };

// The store alone, on a window stub that hears what it is sent.
function storeOnly() {
  const events = [];
  globalThis.window = {
    Alpine: { store: () => {} },
    addEventListener() {},
    dispatchEvent: (e) => (events.push(e.type), true),
  };
  globalThis.document = { visibilityState: "visible", querySelector: () => null, addEventListener() {} };
  const store = connectionStore({ messages: { flash() {} }, detached: { dirty: () => false, close() {} } });
  return { store, events };
}

// A page whose window hears what it is sent, after the `init()` of the stores
// `projects` and `release`, and of `shell()`. Their own reads at load and their clocks do
// not run here.
function connectedPage(opts = {}) {
  const listeners = {};
  const loaded = loadShell({
    ...opts,
    window: {
      addEventListener: (type, fn) => (listeners[type] ||= []).push(fn),
      dispatchEvent: (e) => ((listeners[e.type] || []).forEach((fn) => fn(e)), true),
      ...opts.window,
    },
  });
  const { state } = loaded;
  const projects = state.$store.projects;
  const reads = {};
  for (const name of ["loadRepos", "loadAgents"]) {
    reads[name] = projects[name];
    projects[name] = () => {};
  }
  const release = state.$store.release;
  const loadRelease = release.loadRelease;
  release.loadRelease = () => {};
  const realSetInterval = globalThis.setInterval;
  globalThis.setInterval = () => 0;
  try {
    projects.init();
    release.init();
    state.init();
  } finally {
    globalThis.setInterval = realSetInterval;
    Object.assign(projects, reads);
    release.loadRelease = loadRelease;
  }
  return { ...loaded, store: state.$store.connection };
}

// Every URL the code under test fetched, answered with a 200. A bare
// `fetch` in app.ts resolves to `globalThis.fetch`, so a test that reads calls
// `swapFetch(t, answerEmpty)` once, before its first spy. The answer is the
// `reply` of the spy that runs, an empty list otherwise.
const fetched = [];
let reply = [];
function answerEmpty(url) {
  fetched.push(String(url));
  const rows = reply;
  return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(rows) });
}

// The URLs fetched while `fn` runs, every read answered with `rows`. `until`,
// when given, names a URL the read must reach: the spy waits for it (up to
// 2 s) instead of a fixed number of event-loop turns, because a read
// scheduled with `setTimeout` can land after any number of turns.
async function withFetchSpy(fn, until = null, rows = []) {
  const from = fetched.length;
  const seen = () => fetched.slice(from);
  reply = rows;
  try {
    await fn();
    // Let the reads chained behind the first await land.
    for (let i = 0; i < 10; i++) await new Promise((r) => { setImmediate(r); });
    const deadline = Date.now() + 2000;
    if (until) {
      while (!seen().includes(until) && Date.now() < deadline) await new Promise((r) => { setTimeout(r, 5); });
    }
  } finally {
    reply = [];
  }
  return seen();
}

test("fmtUptime steps down through the units and never renders a negative", () => {
  const { store: s } = storeOnly();
  assert.equal(s.fmtUptime(0), "0s");
  assert.equal(s.fmtUptime(45), "45s");
  assert.equal(s.fmtUptime(60), "1m");
  assert.equal(s.fmtUptime(3600), "1h 0m");
  assert.equal(s.fmtUptime(3661), "1h 1m");
  assert.equal(s.fmtUptime(86400), "1d 0h");
  assert.equal(s.fmtUptime(90061), "1d 1h");
  // Two coarse units only: a day-old daemon never shows minutes.
  assert.equal(s.fmtUptime(90000 + 59), "1d 1h");
  // NEGATIVE CONTROL: a clock that ran backwards, and a missing reading, must
  // both render as zero rather than as "-1s" or "NaNs".
  assert.equal(s.fmtUptime(-5), "0s");
  assert.equal(s.fmtUptime(null), "0s");
  assert.equal(s.fmtUptime(), "0s");
});

// The binding cannot see ticks STOP; the clock that `init` starts must.
test("presenceStale turns true on the clock once the heartbeat is older than the limit", (t) => {
  const { store } = storeOnly();
  // The daemon door owns the heartbeat's time and judges it.
  let lost = false;
  window.WBDaemon = { heartbeatStale: () => lost };
  const ticks = [];
  const realSetInterval = globalThis.setInterval;
  swapFetch(t, () => Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve(null) }));
  globalThis.setInterval = (fn, ms) => (ticks.push({ fn, ms }), 0);
  try {
    store.init();
  } finally {
    globalThis.setInterval = realSetInterval;
  }
  const clock = ticks.find((tick) => tick.ms === 1000);
  assert.ok(clock, "init starts the one-second presence clock");
  clock.fn();
  assert.equal(store.presenceStale, false, "a fresh heartbeat is not stale");
  lost = true;
  clock.fn();
  assert.equal(store.presenceStale, true, "three missed heartbeats are stale");
});

// #834: the page socket opens after the session read, which mints the
// device cookie. `init` hands the read to the door before its first join.
test("init holds the page socket on its session read", (t) => {
  const { store } = storeOnly();
  const calls = [];
  window.WBDaemon = {
    afterSessionRead: (read) => calls.push(["after", typeof read?.then]),
    subscribePresence: () => (calls.push(["join"]), {}),
  };
  const realSetInterval = globalThis.setInterval;
  swapFetch(t, () => Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve(null) }));
  globalThis.setInterval = () => 0;
  try {
    store.init();
  } finally {
    globalThis.setInterval = realSetInterval;
  }
  assert.deepEqual(calls, [["after", "function"], ["join"]]);
});

test("returning to the tab reads the release view again", () => {
  const calls = [];
  const { state, store, window } = connectedPage(VISIBLE);
  window.addEventListener("workbench:board-refresh", (e) => calls.push(`board:${e.detail.trigger}`));
  state.rereadDesk = () => calls.push("rereadDesk");
  state.$store.release.loadRelease = () => calls.push("loadRelease");
  state.$store.projects.loadRepos = () => calls.push("loadRepos");
  state.$store.runs.hydrateRuns = () => {};
  store.onTabVisible();
  // Each read happens once; their order is not what the tab depends on.
  // `loadRepos` reads the sessions, the fleet, the change set and the branch.
  assert.deepEqual(calls.toSorted(), [
    "board:visible",
    "loadRelease",
    "loadRepos",
    "rereadDesk",
  ]);
});

test("a presence frame reads nothing", async (t) => {
  swapFetch(t, answerEmpty);
  const { store, window } = connectedPage();
  let beat = null;
  window.WBDaemon.subscribePresence = (onPresence) => {
    beat = onPresence;
    return { resume() {}, close() {} };
  };
  store.subscribePresence();
  const urls = await withFetchSpy(() => beat({ uptime_secs: 1 }));
  assert.deepEqual(urls, [], "the heartbeat is not a read trigger");
  assert.equal(store.uptimeText, "Running for 1s");
});

test("the presence subscription stays out of the reactive data", () => {
  const { store, window } = connectedPage();
  const handle = { resume() {}, close() {} };
  window.WBDaemon.subscribePresence = () => handle;
  store.subscribePresence();
  assert.equal(Object.values(store).includes(handle), false);
  assert.equal(store.presenceSub(), handle);
});

test("a hidden tab reads nothing on a push, and reads when it becomes visible", async (t) => {
  swapFetch(t, answerEmpty);
  const { state, store, document } = connectedPage({ document: { visibilityState: "hidden", hasFocus: () => true } });
  // The column check after a desk read is not under test here.
  state.checkColumnDesk = async () => {};
  // The store schedules the settle read with Node's global `setTimeout`. Catch
  // the timers here and run them inside the spy, so a read that the timer
  // would make is seen on every run and not only when it fires early.
  const timers = [];
  const realSetTimeout = globalThis.setTimeout;
  const hidden = await withFetchSpy(() => {
    globalThis.setTimeout = (fn) => {
      timers.push(fn);
      return timers.length;
    };
    try {
      store.onPresencePush("sessions.dirty", {});
      store.onPresencePush("repos.dirty", {});
      store.onPresencePush("desk.dirty", { tab: "other" });
      store.onPresenceOpen(true);
    } finally {
      globalThis.setTimeout = realSetTimeout;
    }
    for (const run of timers) run();
  });
  assert.deepEqual(hidden, []);
  document.visibilityState = "visible";
  const visible = await withFetchSpy(() => store.onTabVisible());
  assert.ok(visible.includes("/api/sessions"), visible.join(", "));
  assert.ok(visible.includes("/api/repos"), visible.join(", "));
  assert.ok(visible.includes("/api/desk"), visible.join(", "));
});

test("peers.dirty and repos.dirty read the project list", async (t) => {
  swapFetch(t, answerEmpty);
  for (const verb of ["peers.dirty", "repos.dirty"]) {
    const { state, store } = connectedPage(VISIBLE);
    state.checkColumnDesk = async () => {};
    const urls = await withFetchSpy(() => store.onPresencePush(verb, {}));
    assert.ok(urls.includes("/api/repos"), `${verb}: ${urls.join(", ")}`);
  }
});

test("desk.dirty from this tab is ignored, and from another tab reads the desk", () => {
  const { state, store, window } = connectedPage(VISIBLE);
  // The column check after a desk read is not under test here.
  state.checkColumnDesk = async () => {};
  let reads = 0;
  window.WBConsole.reloadDesk = () => {
    reads += 1;
    return Promise.resolve();
  };
  store.onPresencePush("desk.dirty", { tab: WBDeskSink.tabId() });
  assert.equal(reads, 0, "this tab's own write");
  store.onPresencePush("desk.dirty", { tab: "another-tab" });
  assert.equal(reads, 1);
});

test("a reopened presence socket reads sessions, projects and the desk; the first open reads nothing", async (t) => {
  swapFetch(t, answerEmpty);
  const { state, store } = connectedPage(VISIBLE);
  // The column check after a desk read is not under test here.
  state.checkColumnDesk = async () => {};
  const first = await withFetchSpy(() => store.onPresenceOpen(false));
  assert.deepEqual(first, []);
  const again = await withFetchSpy(() => store.onPresenceOpen(true));
  for (const url of ["/api/sessions", "/api/repos", "/api/desk"]) {
    assert.ok(again.includes(url), `${url} in ${again.join(", ")}`);
  }
});

test("a setup.dirty push and a reopened socket ask the setup facts to be read again", (t) => {
  swapFetch(t, answerEmpty);
  const sent = [];
  const { state, store } = connectedPage({
    ...VISIBLE,
    window: { dispatchEvent: (e) => sent.push(e.type) },
  });
  state.checkColumnDesk = async () => {};
  store.onPresencePush("setup.dirty", {});
  assert.deepEqual(sent, ["workbench:setup-reread"]);
  sent.length = 0;
  store.onPresenceOpen(true);
  assert.ok(sent.includes("workbench:setup-reread"), sent.join(", "));
});

test("sessions.dirty on a visible tab reads the sessions", async (t) => {
  swapFetch(t, answerEmpty);
  const { store } = connectedPage(VISIBLE);
  store.LIVE_SETTLE_MS = 0;
  const urls = await withFetchSpy(() => store.onPresencePush("sessions.dirty", {}), "/api/sessions");
  assert.ok(urls.includes("/api/sessions"), urls.join(", "));
});

test("a tab that becomes visible reads the runs with the Runs panel closed, so an ended run unlocks the writes", async (t) => {
  swapFetch(t, answerEmpty);
  const { state, store, window } = connectedPage(VISIBLE);
  state.checkColumnDesk = async () => {};
  window.WBDaemon.observe = (verb) => Promise.resolve(verb === "runs.list" ? { status: "ok", runs: [] } : null);
  state.$store.projects.setOpen("o/r");
  state.runsOpen = false;
  state.$store.runs.runsByProject["o/r"] = [{ runid: "r1" }];
  assert.equal(store.writeLocked(), true, "the run seen before the tab was hidden locks");
  await withFetchSpy(() => store.onTabVisible());
  assert.equal(store.writeLocked(), false, "the run ended while hidden: the writes unlock");
});

test("a reopened socket reads the board and the runs", () => {
  const calls = [];
  const { state, store, window } = connectedPage(VISIBLE);
  window.addEventListener("workbench:board-refresh", (e) => calls.push(`board:${e.detail.trigger}`));
  state.rereadDesk = () => calls.push("rereadDesk");
  state.$store.projects.loadRepos = () => calls.push("loadRepos");
  state.$store.runs.hydrateRuns = () => calls.push("hydrateRuns");
  state.$store.projects.setOpen("o/r");
  store.onPresenceOpen(true);
  assert.ok(calls.includes("board:reopen"), calls.join(", "));
  assert.ok(calls.includes("hydrateRuns"), calls.join(", "));
});

test("visible and login ask the open panels to read again", () => {
  // The Settings dialog hears the event and reads only when it is open
  // (wb-settings-dialog.test.mjs); here the store sends it each time.
  const events = [];
  const loaded = loadShell({
    ...VISIBLE,
    window: { dispatchEvent: (e) => events.push(e.type) },
  });
  const { state } = loaded;
  const store = state.$store.connection;
  for (const name of ["loadRepos", "loadAgents"]) state.$store.projects[name] = () => {};
  store.loadIdentity = () => {};
  state.$store.runs.hydrateRuns = () => {};
  const rereads = () => events.filter((t) => t === "workbench:panels-reread").length;
  store.onTabVisible();
  assert.equal(rereads(), 1, "the tab becoming visible asks the open panels");
  loadComponent("wbLogin", { from: loaded }).scope.rehydrateAfterAuth();
  assert.equal(rereads(), 2, "a login asks the open panels too");
});

test("the peer tick and a project-list push read no change set and no branch", async (t) => {
  swapFetch(t, answerEmpty);
  const git = [];
  const { state, store, window } = connectedPage(VISIBLE);
  window.addEventListener("workbench:changes-read", (e) => git.push(e.detail.ref));
  state.checkColumnDesk = async () => {};
  state.$store.projects.setOpen("o/r");
  state.$store.projects.fleetPeers = [{ daemon_id: "d" }];
  await withFetchSpy(() => {
    state.$store.projects.peerTick();
    store.onPresencePush("repos.dirty", {});
    store.onPresencePush("peers.dirty", {});
  });
  assert.deepEqual(git, []);
  // NEGATIVE CONTROL: the tab becoming visible does read them. The first read
  // listed no project, which closed "o/r"; this one lists it.
  state.$store.projects.setOpen("o/r");
  await withFetchSpy(() => store.onTabVisible(), null, [{ id: "o/r", reachable: true }]);
  assert.deepEqual(git, ["o/r"]);
});

// The session read: the store keeps `authed`, the mark and the policy, and the
// shell takes the restore of the view (the login gate's password flag:
// wb-login.test.mjs).
test("a session read keeps the policy, and restores the view only when authorized", async (t) => {
  let session = null;
  swapFetch(t, () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(session) }));
  for (const authed of [true, false]) {
    const { state, store } = connectedPage(VISIBLE);
    const restored = [];
    state.$store.tabs.restoreView = () => restored.push("restore");
    session = { authed, password: true, policy: "bearer", avatar: "🦊" };
    await store.probeSession();
    assert.equal(store.authed, authed);
    assert.equal(store.identityAvatar, "🦊");
    assert.equal(store.security.policy, "bearer");
    assert.deepEqual(restored, authed ? ["restore"] : [], `authed ${authed}`);
  }
});

// Log off: the page hears `workbench:log-off`, and only the `session` policy
// has a login gate to drop to (#205).
test("log off drops to the login gate only under the session policy", async () => {
  for (const [policy, authed] of [
    ["session", false],
    ["localhost", true],
  ]) {
    const sent = [];
    const { state, document } = loadShell({ window: { dispatchEvent: (e) => (sent.push(e.type), true) } });
    const actions = [];
    document.dispatchEvent = (e) => (actions.push(e.detail.action), true);
    const store = state.$store.connection;
    store.securityChanged({ policy });
    await store.logOff();
    assert.equal(store.authed, authed, policy);
    assert.deepEqual(sent, ["workbench:log-off"], policy);
    assert.deepEqual(actions, ["logoff"], policy);
  }
});

// --- ADR-0070 D6: a tab on an older build than the daemon -------------------

function skewShell({ dirty = false, pageBuild = "A" } = {}) {
  const loaded = loadShell();
  const { state, window } = loaded;
  const store = state.$store.connection;
  let reloads = 0;
  window.location.reload = () => (reloads += 1);
  window.WBViewer.anyDirty = () => dirty;
  window.WBNotes.anyDirty = () => false;
  let beat = null;
  window.WBDaemon.subscribePresence = (onPresence) => {
    beat = onPresence;
    return { resume() {}, close() {} };
  };
  store.pageBuild = pageBuild;
  store.subscribePresence();
  return { store, loaded, beat: (p) => beat(p), reloads: () => reloads };
}

test("a build the page was not served with reloads a tab with no unsaved work", () => {
  const t = skewShell();
  t.beat({ uptime_secs: 1, build: "A" });
  assert.equal(t.reloads(), 0, "the same build reloads nothing");
  t.beat({ uptime_secs: 3, build: "B" });
  assert.equal(t.reloads(), 1);
});

test("with unsaved work the tab keeps the page, shows the notice and locks writes", () => {
  const t = skewShell({ dirty: true });
  t.beat({ uptime_secs: 1, build: "B" });
  assert.equal(t.reloads(), 0);
  assert.equal(t.store.buildSkew, true);
  assert.equal(t.store.writeLocked(), true);
  assert.match(t.store.writeLockReason(), /older than Ralphy/u);
});

test("a page with no build id never reloads for a build", () => {
  const t = skewShell({ pageBuild: "" });
  t.beat({ uptime_secs: 1, build: "B" });
  assert.equal(t.reloads(), 0);
  assert.equal(t.store.buildSkew, false);
});

test("a commit draft does not hold the build reload", () => {
  const t = skewShell();
  loadComponent("wbChanges", { from: t.loaded }).scope.commitMsg = "wip: half a message";
  t.beat({ uptime_secs: 1, build: "B" });
  assert.equal(t.reloads(), 1);
});

test("a hidden tab with no unsaved work holds the desk and does not reload", () => {
  const t = skewShell();
  t.loaded.document.visibilityState = "hidden";
  const holds = [];
  const realSetHold = WBDeskSink.setHold;
  WBDeskSink.setHold = (on) => holds.push(on);
  try {
    t.beat({ uptime_secs: 1, build: "B" });
  } finally {
    WBDeskSink.setHold = realSetHold;
  }
  assert.equal(t.reloads(), 0, "a hidden tab waits for the next heartbeat");
  assert.deepEqual(holds, [true], "its desk is held until it reloads");
  assert.equal(t.store.buildSkew, false, "no unsaved work: no notice");
});

test("the desk hold ends right before the build reload, so the saved work's desk changes go out", () => {
  const { state, window } = loadShell(VISIBLE);
  const store = state.$store.connection;
  const events = [];
  window.location.reload = () => events.push("reload");
  // The sink is one module per document: its `setHold` is replaced for this
  // test only.
  const realSetHold = WBDeskSink.setHold;
  WBDeskSink.setHold = (on) => events.push(`hold:${on}`);
  try {
    let dirty = true;
    window.WBViewer.anyDirty = () => dirty;
    window.WBNotes.anyDirty = () => false;
    let beat = null;
    window.WBDaemon.subscribePresence = (onPresence) => {
      beat = onPresence;
      return { resume() {}, close() {} };
    };
    store.pageBuild = "A";
    store.subscribePresence();
    beat({ uptime_secs: 1, build: "B" });
    assert.deepEqual(events, ["hold:true"], "unsaved work: held, no reload");
    dirty = false;
    beat({ uptime_secs: 3, build: "B" });
    assert.deepEqual(events, ["hold:true", "hold:false", "reload"]);
  } finally {
    WBDeskSink.setHold = realSetHold;
  }
});
