// Desk restore and popup mounts, with real console birth and terminal wiring.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { createDormancy } from "../assets/ui/wb-console-dormancy.ts";
import { createSpawn } from "../assets/ui/wb-console-spawn.ts";
import { createTerminal } from "../assets/ui/wb-console-terminal.ts";
import { fakeClassList } from "./harness.mjs";
import { fakePage, fakeDeps, fakeElement } from "./wb-console-terminal-fixture.mjs";
import { load } from "./wb-console-fixture.mjs";
import { TAG_COMMAND } from "../assets/ui/wb-console-session.ts";
import { createDeskRestore } from "../assets/ui/wb-desk-restore.ts";

// The restore with fakes for what a member is mounted by. Every mount is
// recorded as `[route, ...arguments]`, in order, with `extent` for the call
// that ends the mount.
function restoreWith() {
  const mounts = [];
  const restore = createDeskRestore({
    window: { WBNotes: { mountDetached: (record) => mounts.push(["note", record]) } },
    popups: { commitDetached() {}, newPopupEntry() {} },
    spawnWindow: (...args) => mounts.push(["window", ...args]),
    spawnPlaceholder: (record) => mounts.push(["placeholder", record]),
    applyExtent: () => mounts.push(["extent"]),
  });
  return { restore, mounts };
}

test("each member is mounted shifted by the fence origin plus 12, by its own route", () => {
  const { restore, mounts } = restoreWith();
  const fence = { rect: { left: 100, top: 50, width: 800 } };
  restore.mountDetached(fence, [
    { id: "n1", kind: "note", rect: { left: 130, top: 70, width: 200 } },
    {
      id: "w1",
      kind: "agent",
      agent: "claude",
      repo: "o/r",
      session: 0,
      rect: { left: 100, top: 50, width: 400 },
    },
    { id: "w2", kind: "console", repo: "o/r", rect: { left: 0, top: 0 } },
  ]);
  assert.deepEqual(mounts, [
    ["note", { id: "n1", kind: "note", rect: { left: 42, top: 32, width: 200 } }],
    [
      "window",
      { id: 0, repo: "o/r" },
      "claude",
      "o/r",
      {
        id: "w1",
        kind: "agent",
        agent: "claude",
        repo: "o/r",
        session: 0,
        rect: { left: 12, top: 12, width: 400 },
      },
    ],
    ["placeholder", { id: "w2", kind: "console", repo: "o/r", rect: { left: -88, top: -38 } }],
    ["extent"],
  ]);
});

const P = "01ARZ3NDEKTSV4RRFFQ69G5FAZ";
const Q = "01ARZ3NDEKTSV4RRFFQ69G5FAY";
const noop = () => {};

function element(tag = "div") {
  const children = [];
  const listeners = {};
  return {
    ...fakeElement(),
    tag,
    children,
    listeners,
    dataset: {},
    classList: fakeClassList(),
    append: (...nodes) => children.push(...nodes),
    insertBefore: (node) => children.push(node),
    addEventListener: (event, fn) => {
      listeners[event] = fn;
    },
    querySelector(selector) {
      for (const child of children) {
        if (selector === child.tag || selector === `.${child.className}`) return child;
        const nested = child.querySelector(selector);
        if (nested) return nested;
      }
      return null;
    },
    remove: noop,
    replaceWith: noop,
  };
}

function announce(channel, verb, payload) {
  const bytes = Buffer.from(JSON.stringify({ id: 0, verb, payload }));
  channel.frame(Uint8Array.from([TAG_COMMAND, ...bytes]));
}

function restoreSpawn(page, record, session, { dormant = false, groups = new Map() }) {
  const wins = new Set();
  const placeholders = [];
  const wakes = [];
  const document = { createElement: element, dispatchEvent: noop };
  let win;
  let close;
  const spawn = createSpawn({
    document,
    wins,
    peerGroups: groups,
    wakePeerNow: () => (daemon) => {
      wakes.push(daemon);
      return Promise.resolve(true);
    },
    readFleetNow: () => noop,
    buildChrome: (_label, repo, carry) => {
      win = Object.assign(element(), {
        _deskId: carry.id,
        _deskRepo: repo,
        _deskKind: carry.kind,
        _deskDaemonId: carry.daemonId,
        _deskEnvironment: carry.environment,
      });
      close = element("button");
      const body = element();
      body.className = "session-body";
      win.append(body);
      return { win, body, title: element(), closeBtn: close };
    },
    sessionPresentation: load().sessionPresentation,
    renderTitle: noop,
    closeCheckoutMenu: noop,
    restartWin: () => Promise.resolve(),
    ensureListing: noop,
    buildKeyBar: () => ({}),
    applyDormancy: noop,
    attachTerminal: createTerminal(fakeDeps(page).deps).attachTerminal,
    budget: {
      dormancyWatch: () => (dormant ? {} : null),
      trackDormancy: noop,
      untrackDormancy: noop,
    },
    askConfirm: () => Promise.resolve(true),
    toast: noop,
    createRecord: noop,
    atDeskCap: () => false,
    setWin: noop,
    forgetRecord: noop,
    currentDesk: () => [record],
    reloadDesk: () => Promise.resolve(),
    recordLeft: noop,
    restoreRect: () => ({}),
    applyExtent: noop,
    changed: noop,
    spawnPlaceholder: (carry) => {
      placeholders.push(carry);
      return win;
    },
    spawnOrMissing: () => Promise.resolve(win),
    markRelaunch: noop,
  });
  const restore = createDeskRestore({
    document,
    window: {},
    wins,
    popups: { detachedIds: () => [], commitDetached: noop, newPopupEntry: noop },
    loadDesk: () => [record],
    readSessions: () => Promise.resolve({ sessions: [session], unheard: new Set() }),
    spawnWindow: spawn.spawnWindow,
    fences: () => [],
    isDeskLoaded: () => true,
    whenDeskLoaded: () => Promise.resolve(),
    renderFences: noop,
    renderNotes: noop,
    applyExtent: noop,
    raiseMaximized: noop,
    applyLanding: noop,
  });
  return {
    restore,
    document,
    wins,
    placeholders,
    wakes,
    spawn,
    win: () => win,
    close: () => close,
  };
}

function dormancyFor(fixture, page) {
  return createDormancy({
    document: fixture.document,
    window: {},
    wins: fixture.wins,
    stack: {},
    sync: {},
    applyKeyBar: noop,
    budget: () => ({ scheduleGpu: noop }),
    fillsViewport: () => false,
    isFull: () => false,
    windowShown: () => true,
    attachTerminal: createTerminal(fakeDeps(page).deps).attachTerminal,
  });
}

// Restore owns the live-row handoff; real spawn and terminal code consume it.
test("a console with no agent restores its live host through birth and reconnect", async (t) => {
  const { restore, mounts } = restoreWith();
  restore.mountDetached({ rect: { left: 0, top: 0 } }, [
    { id: "w1", repo: "o/r", session: 3, rect: {} },
  ]);
  assert.equal(mounts[0][2], "console");
  const savedWB = globalThis.WB;
  globalThis.WB = { emit: noop };
  const requests = [];
  t.mock.method(globalThis, "fetch", (url) => {
    requests.push(url);
    return Promise.resolve({ status: 204 });
  });
  t.after(() => {
    globalThis.WB = savedWB;
  });
  const rows = [P, Q, "LOCAL", "", undefined].flatMap((daemon) =>
    [null, "LOCAL", Q].flatMap((saved) =>
      ["live", "dormant-close", "dormant-wake"].map((mode) => ({ daemon, saved, mode })),
    ),
  );
  for (const { daemon, saved, mode } of rows) {
    const dormant = mode !== "live";
    const page = fakePage();
    try {
      const record = {
        id: "w1",
        kind: "console",
        agent: null,
        repo: `${P}/o/r`,
        sessionId: 5,
        daemonId: saved,
      };
      const session = {
        id: 5,
        kind: "console",
        agent: null,
        repo: record.repo,
        record: record.id,
        daemon_id: daemon,
      };
      const groups = new Map([[P, { daemon: P, local: false, state: "reachable" }]]);
      const fixture = restoreSpawn(page, record, session, { dormant, groups });
      fixture.restore.restoreDesk();
      await new Promise(setImmediate);
      const win = fixture.win();
      assert.ok(win, "restore created the live window");
      assert.equal(win._deskDaemonId, daemon ?? null, `row host ${daemon} beats saved ${saved}`);
      assert.equal(fixture.spawn.deskOf(win).daemonId, daemon ?? null);
      assert.equal(win._termWiring.daemon, daemon);
      if (dormant) {
        assert.equal(page.channels.length, 0);
        assert.equal(win._dormantSession, 5);
      } else {
        assert.equal(page.channels[0].payload.daemon, daemon);
        win._term.resume(true);
        assert.equal(page.channels[1].payload.daemon, daemon);
      }
      if (mode === "dormant-wake") {
        win._visible = true;
        dormancyFor(fixture, page).applyDormancy(win);
        assert.equal(page.channels[0].payload.daemon, daemon);
      }
      const before = requests.length;
      fixture.close().listeners.click();
      await new Promise(setImmediate);
      const url = new URL(requests[before], "http://localhost");
      assert.equal(url.searchParams.get("daemon"), daemon ?? null);
      win._term?.dispose();
    } finally {
      page.restore();
    }
  }
});

const group = (daemon, reachable) => ({
  daemon,
  local: false,
  state: reachable ? "reachable" : "unreachable",
  nudgeable: true,
});

test("a restored console gates its current host independently of its project", async (t) => {
  const savedWB = globalThis.WB;
  globalThis.WB = { emit: noop };
  t.after(() => {
    globalThis.WB = savedWB;
  });
  const rows = ["LOCAL", "", undefined, P, Q].flatMap((host) =>
    [false, true].flatMap((available) =>
      ["refusal", "host-change"].map((phase) => ({ host, available, phase })),
    ),
  );
  for (const { host, available, phase } of rows) {
    const page = fakePage();
    try {
      const record = {
        id: "w1",
        kind: "console",
        agent: null,
        repo: `${P}/o/r`,
        sessionId: 5,
        daemonId: host,
      };
      const session = {
        id: 5,
        kind: "console",
        repo: record.repo,
        record: record.id,
        daemon_id: host,
      };
      const groups = new Map([
        [P, group(P, false)],
        [Q, group(Q, available)],
      ]);
      if (host === P) groups.set(P, group(P, available));
      const fixture = restoreSpawn(page, record, session, { groups });
      fixture.restore.restoreDesk();
      await new Promise(setImmediate);
      const win = fixture.win();
      const held = (host === P || host === Q) && !available;
      assert.equal(page.channels.length, held ? 0 : 1, `${host}, available=${available}`);
      if (held) {
        const button = win.querySelector(".session-peer-down").querySelector(".session-reconnect");
        button.listeners.click({ stopPropagation: noop });
        assert.deepEqual(fixture.wakes, [host]);
        groups.set(host, group(host, true));
        win._peerRefresh();
      }
      assert.equal(page.channels[0].payload.daemon, host);
      announce(page.channels[0], "session-open", { session: 5, daemon_id: host });
      announce(page.channels[0], "session-end", { reason: "taken-over" });
      page.channels[0].end("done");
      assert.equal(page.channels[1].payload.watch, 1);
      assert.equal(page.channels[1].payload.daemon, host);
      if (phase === "refusal") {
        announce(page.channels[1], "session-end", { reason: "refused", message: "gone" });
        page.channels[1].end("done");
        assert.equal(fixture.placeholders.length, host === P || host === Q ? 1 : 0);
        win._term.dispose();
        continue;
      }
      announce(page.channels[1], "session-open", { session: 5, daemon_id: Q });
      const dormancy = dormancyFor(fixture, page);
      win._visible = false;
      dormancy.applyDormancy(win);
      mock.timers.tick(15000);
      assert.equal(win._term, null, "sleep disposes the announced terminal");
      assert.equal(win._deskDaemonId, Q);
      groups.set(Q, group(Q, false));
      win._visible = true;
      dormancy.applyDormancy(win);
      win._term.resume(true);
      assert.equal(page.channels.length, 2, "the announced host holds dormant wake and reconnect");
      const button = win.querySelector(".session-peer-down").querySelector(".session-reconnect");
      button.listeners.click({ stopPropagation: noop });
      assert.equal(fixture.wakes.at(-1), Q, "strip action follows the current host");
      groups.set(Q, group(Q, true));
      win._peerRefresh();
      assert.equal(page.channels[2].payload.daemon, Q);
      announce(page.channels[2], "session-end", { reason: "refused", message: "gone" });
      page.channels[2].end("done");
      assert.equal(fixture.placeholders.length, 1, "peer host refusal becomes a placeholder");
      win._term.dispose();
    } finally {
      page.restore();
    }
  }
  for (const daemonId of ["LOCAL", Q]) {
    const page = fakePage();
    try {
      const record = { id: "fresh", kind: "console", repo: `${P}/o/r`, daemonId };
      const fixture = restoreSpawn(page, record, null, { groups: new Map() });
      const win = fixture.spawn.spawnWindow(
        { console: true, repo: record.repo },
        "console",
        record.repo,
        record,
      );
      assert.equal(page.channels.length, 1, "fresh launch opens before the host is known");
      announce(page.channels[0], "session-end", { reason: "refused", message: "gone" });
      page.channels[0].end("done");
      assert.equal(fixture.placeholders.length, 1, "fresh peer launch keeps its project refusal");
      win._term.dispose();
    } finally {
      page.restore();
    }
  }
});

test("a fence with no rect, a member with no rect and no members all mount from the origin 0", () => {
  const { restore, mounts } = restoreWith();
  restore.mountDetached(null, [{ id: "n1", kind: "note" }]);
  assert.deepEqual(mounts[0][1].rect, { left: 12, top: 12 });
  restore.mountDetached(undefined, null);
  assert.deepEqual(
    mounts.slice(-1),
    [["extent"]],
    "the extent is applied even with nothing to mount",
  );
});

// The page socket refuses an open with no reason after the login changed.
test("a launch the page socket refused is asked once more, then its window hears the end", () => {
  const page = fakePage();
  try {
    const record = { id: "fresh", kind: "agent", agent: "claude", repo: "o/r" };
    const fixture = restoreSpawn(page, record, null, { groups: new Map() });
    const ends = [];
    const win = fixture.spawn.spawnWindow(
      { agent: "claude", repo: "o/r", startNew: true, onEnded: (...end) => ends.push(end) },
      "claude",
      "o/r",
      record,
    );
    page.channels[0].end("refused");
    mock.timers.tick(15000);
    assert.equal(page.channels.length, 2, "the launch is asked once more");
    const [first, second] = page.channels.map(({ payload }) => payload);
    assert.equal(first.agent, "claude");
    for (const field of ["agent", "repo", "record", "startNew", "start_new"]) {
      assert.equal(second[field], first[field], `the same launch: ${field}`);
    }
    assert.deepEqual(ends, []);
    page.channels[1].end("refused");
    mock.timers.tick(15000);
    assert.equal(page.channels.length, 2, "a second refusal ends it");
    assert.deepEqual(ends, [[null, null, null]]);
    win._term.dispose();
  } finally {
    page.restore();
  }
});
