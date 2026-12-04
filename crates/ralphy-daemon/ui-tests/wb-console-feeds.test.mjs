// Unit tests for assets/ui/wb-console-feeds.ts — the last facts the shell fed.
// `createFeeds` is driven with stubs and no DOM.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { createFeeds } from "../assets/ui/wb-console-feeds.ts";
import { swapFetch } from "./harness.mjs";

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

const rekeyWindow = (daemon, ref, id = "record") => ({
    ...dotWindow(), _deskId: id, _deskDaemonId: daemon, _deskRepo: ref,
    classList: { contains: () => false },
    _deskConsoleName: "My console", _term: { sessionId: 7 },
    _title: { title: "old" }, _presentation: { name: "My console", environment: "env" },
  });

const canonicalRow = (daemon_id, repo) => ({ id: 7, daemon_id, repo, record: "record",
    agent_state: { state: "working" } });

test("canonical sessions rekey the same live windows by host and record", () => {
  const host = "01KYZ8Q3W4E5R6T7Y8V9J0P1A2";
  const peer = "01KYZ8Q3W4E5R6T7Y8V9J0P1A3";
  const local = rekeyWindow(host, "path-old");
  const remote = rekeyWindow(peer, `${peer}/path-old`);
  const unknown = rekeyWindow(null, "path-old");
  const wrongRecord = rekeyWindow(host, "path-old", "different");
  const ambiguous = rekeyWindow("ambiguous", "path-old");
  const wins = [local, remote, unknown, wrongRecord, ambiguous];
  const terms = wins.map(w => w._term);
  const drawn = [];
  const f = createFeeds({ wins: new Set(wins), pageWindows: () => wins,
    renderTitle: (w, title, p) => drawn.push([w._deskRepo, p.name, title.title]) });
  f.ingestProjects([{ ref: "owner/local", name: "Local", title: "owner/local" },
    { ref: `${peer}/owner/remote`, name: "Remote", title: "owner/remote" }]);
  drawn.length = 0;
  f.ingestSessions([canonicalRow(peer, `${peer}/owner/remote`), canonicalRow(host, "owner/local"),
    canonicalRow("ambiguous", "one"), canonicalRow("ambiguous", "two")]);
  assert.deepEqual(wins.map(w => w._deskRepo), ["owner/local", `${peer}/owner/remote`,
    "path-old", "path-old", "path-old"]);
  wins.forEach((w, i) => {
    assert.equal(w._term, terms[i]);
    assert.equal(w._deskConsoleName, "My console");
  });
  assert.deepEqual(wins.map(w => w._deskId), ["record", "record", "record", "different", "record"]);
  assert.deepEqual(drawn.map(r => r.slice(0, 2)), [["owner/local", "My console"],
    [`${peer}/owner/remote`, "My console"]]);
  assert.equal(local._title.title, "owner/local\nenv\nMy console");
  assert.equal(remote._stateDot.className, "session-state working");
  assert.deepEqual(f.list().map(w => w.repo), wins.map(w => w._deskRepo));
});
