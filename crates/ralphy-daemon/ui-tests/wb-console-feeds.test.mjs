// Unit tests for assets/ui/wb-console-feeds.ts — the last facts the shell fed.
// `createFeeds` is driven with stubs and no DOM.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { createFeeds } from "../assets/ui/wb-console-feeds.ts";
import { restEnded } from "../assets/ui/wb-console-placeholder-reads.ts";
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

// A window of record `id` with session 7; `_rest` puts a placeholder in its place.
function endedWindow(id, wins, revived, ended = true) {
  const classList = fakeClassList();
  if (ended) classList.add("ended");
  const win = { _deskId: id, _deskRepo: "~", _wantsSession: 7, classList };
  win._rest = () => {
    wins.delete(win);
    const _revive = () => Promise.resolve(revived.push(id));
    wins.add({ _deskId: id, classList: fakeClassList(), _revive });
  };
  wins.add(win);
}

const AGAIN = [
  { id: 9, record: "again" },
  { id: 7, record: "same" },
  { id: 9, record: "runs" },
];

test("an ended window attaches to its console when it runs again", () => {
  const revived = [];
  const wins = new Set();
  endedWindow("again", wins, revived);
  endedWindow("same", wins, revived);
  endedWindow("runs", wins, revived, false);
  createFeeds({ OPTS: {}, wins, pageWindows: () => [], renderTitle() {} }).ingestSessions(AGAIN);
  assert.deepEqual(revived, ["again"]);
});

test("a page with no list of its own reads one only for an ended window", async () => {
  const wins = new Set();
  let reads = 0;
  const readSessions = () => {
    reads += 1;
    return Promise.resolve({ sessions: AGAIN, unheard: new Set() });
  };
  endedWindow("runs", wins, [], false);
  await restEnded({ wins, readSessions });
  assert.equal(reads, 0);
  endedWindow("again", wins, []);
  await restEnded({ wins, readSessions });
  assert.deepEqual([reads, [...wins].map((w) => Boolean(w._revive))], [1, [false, true]]);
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

