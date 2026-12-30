// Unit tests for assets/ui/wb-console-feeds.ts — the last facts the shell fed.
// `createFeeds` is driven with stubs and no DOM.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { createFeeds } from "../assets/ui/wb-console-feeds.ts";
import { fakeClassList, swapFetch } from "./harness.mjs";

function feeds() {
  return createFeeds({
    wins: new Set(),
    pageWindows: () => [],
    renderTitle() {},
  });
}

const wake = () => Promise.resolve(true);

const read = () => {};

test("the getters return the last value fed, read after the factory was built", () => {
  const f = feeds();
  assert.deepEqual(f.lastSessions(), []);
  assert.equal(f.wakePeerNow(), null);
  assert.equal(f.readFleetNow(), null);
  f.ingestFleet([], { wake, read });
  assert.equal(f.wakePeerNow(), wake);
  assert.equal(f.readFleetNow(), read);
  const rows = [{ id: "s1" }];
  f.ingestSessions(rows);
  assert.equal(f.lastSessions(), rows);
  f.ingestSessions(null);
  assert.deepEqual(f.lastSessions(), []);
});

// One console window with a dot, reading session 7 of the local repo.
function dotWindow() {
  return { _stateDot: { className: "", title: "", hidden: true }, _wantsSession: 7, _deskRepo: "~" };
}

test("ingestSessions shows a warning dot for a silent console", () => {
  const win = dotWindow();
  const f = createFeeds({ OPTS: {}, wins: new Set([win]), pageWindows: () => [], renderTitle() {} });
  f.ingestSessions([{ id: 7, agent_state: { source: "silent", reason: "no hook line", since: "t" } }]);
  assert.equal(win._stateDot.className, "session-state silent");
  assert.equal(win._stateDot.hidden, false);
  assert.equal(win._stateDot.title, "Agent state not reported: no hook line");
  assert.equal(win._agentState, "silent");
});

test("ingestSessions keeps the dot of a row without a source", () => {
  const win = dotWindow();
  const f = createFeeds({ OPTS: {}, wins: new Set([win]), pageWindows: () => [], renderTitle() {} });
  f.ingestSessions([{ id: 7, agent_state: { state: "waiting", since: "t", detail: "Run it?" } }]);
  assert.equal(win._stateDot.className, "session-state waiting");
  assert.equal(win._stateDot.hidden, false);
  assert.equal(win._stateDot.title, "Agent is waiting: Run it?");
  f.ingestSessions([{ id: 7 }]);
  assert.equal(win._stateDot.className, "session-state");
  assert.equal(win._stateDot.hidden, true);
  assert.equal(win._stateDot.title, "");
});

test("ingestSessions shows no dot on a shell console", () => {
  const win = { ...dotWindow(), _deskKind: "console" };
  const f = createFeeds({ OPTS: {}, wins: new Set([win]), pageWindows: () => [], renderTitle() {} });
  f.ingestSessions([{ id: 7, agent_state: { state: "working", since: "t" } }]);
  assert.equal(win._stateDot.className, "session-state");
  assert.equal(win._stateDot.hidden, true);
  assert.equal(win._agentState, null);
});

test("a placeholder whose console now runs attaches to it", () => {
  const revived = [];
  const placeholder = (id) => ({
    _deskId: id,
    _revive: () => {
      revived.push(id);
      return Promise.resolve();
    },
  });
  const wins = new Set([placeholder("rec-1"), placeholder("rec-2"), dotWindow()]);
  const f = createFeeds({ OPTS: {}, wins, pageWindows: () => [], renderTitle() {} });
  f.ingestSessions([{ id: 9, record: "rec-1" }]);
  assert.deepEqual(revived, ["rec-1"]);
});

test("an ended window becomes a placeholder when its console runs again", () => {
  const rested = [];
  const win = (id, ended) => {
    const classList = fakeClassList();
    if (ended) classList.add("ended");
    const _rest = () => rested.push(id);
    return { _deskId: id, _deskRepo: "~", _wantsSession: 7, classList, _rest };
  };
  const wins = new Set([win("again", true), win("same", true), win("runs", false)]);
  const f = createFeeds({ OPTS: {}, wins, pageWindows: () => [], renderTitle() {} });
  f.ingestSessions([
    { id: 9, record: "again" },
    { id: 7, record: "same" },
    { id: 9, record: "runs" },
  ]);
  assert.deepEqual(rested, ["again"]);
});

test("ingestFleet keeps only peer groups", () => {
  const f = feeds();
  const peer = { daemon: "d2", local: false };
  f.ingestFleet([{ daemon: "d1", local: true }, peer, { daemon: "", local: false }, null], null);
  assert.deepEqual([...f.peerGroups.keys()], ["d2"]);
  assert.equal(f.peerGroups.get("d2"), peer);
});

test("a shared sessions read that passed its deadline is not shared again", async (t) => {
  let fetches = 0;
  // The stall report that the deadline sends is not a sessions read.
  swapFetch(t, (url) => {
    if (url !== "/api/device/stall") fetches += 1;
    return new Promise(() => {});
  });
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const f = feeds();
    const first = f.readSessions().catch((e) => e);
    const second = f.readSessions().catch((e) => e);
    assert.equal(fetches, 1, "the second read shares the first request");
    mock.timers.tick(20000);
    await new Promise((r) => { setImmediate(r); });
    assert.equal((await first).name, "ReadDeadline");
    assert.equal((await second).name, "ReadDeadline");
    f.readSessions().catch(() => {});
    assert.equal(fetches, 2, "a read after the deadline makes a new request");
  } finally {
    mock.timers.reset();
  }
});

