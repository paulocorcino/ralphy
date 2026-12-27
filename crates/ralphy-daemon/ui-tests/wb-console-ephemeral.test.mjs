// The shell in a container (assets/ui/wb-console-ephemeral.ts): the real window birth, terminal
// link, desk records, desk restore, tab place and store `tabs`, over a small DOM and a fake
// page socket. The window chrome is a frame with the buttons of the real one.
import { mock, test } from "node:test";
import assert from "node:assert/strict";
import { createDormancy } from "../assets/ui/wb-console-dormancy.ts";
import { createPlace } from "../assets/ui/wb-console-place.ts";
import { TAG_COMMAND } from "../assets/ui/wb-console-session.ts";
import { createSpawn } from "../assets/ui/wb-console-spawn.ts";
import { createTerminal } from "../assets/ui/wb-console-terminal.ts";
import { createDeskRecords } from "../assets/ui/wb-desk-records.ts";
import { createDeskRestore } from "../assets/ui/wb-desk-restore.ts";
import { WBWindowState } from "../assets/ui/wb-window-state.ts";
import { fakeClassList, loadShell } from "./harness.mjs";
import { fakeDeps, fakePage } from "./wb-console-terminal-fixture.mjs";

const noop = () => {};
const DAEMON = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const TARGET = { daemon: DAEMON, engine: "e-1", container: "c-1", name: "api" };
// The row of `/api/sessions` for the shell of TARGET.
const ROW = {
  id: 7,
  repo: "~",
  agent: "shell",
  kind: "console",
  name: "api",
  daemon_id: DAEMON,
  environment: "Windows 11",
  ephemeral: true,
};

// An element with children, a class name and one-class selectors.
function node(className = "") {
  const el = {
    className,
    children: [],
    parentElement: null,
    classList: fakeClassList(),
    dataset: {},
    listeners: {},
    style: { setProperty: noop, removeProperty: noop },
    clientWidth: 1280,
    isConnected: true,
    textContent: "",
    addEventListener: (type, fn) => (el.listeners[type] = fn),
    closest: () => null,
    append: (...kids) => kids.forEach((kid) => put(kid, el.children.length)),
    prepend: (kid) => put(kid, 0),
    insertBefore: (kid) => put(kid, 0),
    remove() {
      const from = el.parentElement;
      if (from) from.children.splice(from.children.indexOf(el), 1);
      el.parentElement = null;
      el.isConnected = false;
    },
    querySelectorAll(selector) {
      const names = selector.split(", ").map((name) => name.slice(1));
      const under = (kid) => [kid, ...kid.children.flatMap(under)];
      return el.children.flatMap(under).filter((kid) => names.some((name) => kid.className.split(" ").includes(name)));
    },
    replaceWith(kid) {
      el.parentElement.append(kid);
      el.remove();
    },
    setAttribute: noop,
    replaceChildren: (...kids) => (el.children = kids),
    querySelector: (selector) => el.querySelectorAll(selector)[0] ?? null,
  };
  function put(kid, at) {
    if (kid.parentElement) kid.remove();
    el.children.splice(at, 0, kid);
    kid.parentElement = el;
    kid.isConnected = true;
  }
  return el;
}

// One page of a daemon that runs `sessions` and keeps the desk `layout`.
function openPage(t, { sessions = [], layout = [] } = {}) {
  const sockets = fakePage();
  const { state, window, document } = loadShell();
  const viewer = globalThis.WBViewer;
  globalThis.WBViewer = window.WBViewer;
  const warn = globalThis.WB;
  globalThis.WB = { emit: noop };
  document.createElement = () => node();
  const page = { changes: [], asked: [], toasts: [], stage: node(), pane: node(), wins: new Set() };
  t.mock.method(globalThis, "fetch", (url, init) => {
    // The page tells the daemon of a link that gave up too.
    if (!url.startsWith("/api/device/")) page.asked.push(`${init?.method ?? "GET"} ${url}`);
    return Promise.resolve({ status: page.closeStatus ?? 200 });
  });
  t.after(() => {
    sockets.restore();
    globalThis.WBViewer = viewer;
    globalThis.WB = warn;
  });

  const everyWindow = () =>
    [page.stage, page.pane].flatMap((el) => el.querySelectorAll(".session-window"));
  const records = createDeskRecords({
    desk: () => layout,
    emitDesk: (change) => page.changes.push(change),
    refreshFenceChrome: noop,
    restoreRect: () => ({}),
  });
  const terminal = createTerminal(fakeDeps(sockets).deps);
  // The observer that lets a console off the screen sleep.
  const budget = {
    dormancyWatch: () => ({}),
    trackDormancy: noop,
    untrackDormancy: noop,
    scheduleGpu: noop,
  };
  const dormancy = createDormancy({
    window,
    document: { ...document, dispatchEvent: noop },
    wins: page.wins,
    budget: () => budget,
    fillsViewport: () => false,
    isFull: () => false,
    windowShown: (win) => win.classList.contains("tab-shown"),
    attachTerminal: terminal.attachTerminal,
  });
  let born = 0;
  const spawn = createSpawn({
    document,
    wins: page.wins,
    peerGroups: new Map(),
    wakePeerNow: noop,
    readFleetNow: () => noop,
    buildChrome: (label, repo, carry, kind) => {
      const win = WBWindowState.initWindow(node("session-window"), {
        _deskId: carry?.id ?? `w-${(born += 1)}`,
        _deskRepo: repo ?? "~",
        _deskAgent: label,
        _deskKind: carry?.kind ?? kind,
        _deskDaemonId: carry?.daemonId ?? null,
        _deskConsoleName: carry?.consoleName ?? null,
      });
      const actions = node("session-actions");
      const closeBtn = node("session-close");
      actions.append(node("session-column"), node("session-new"), closeBtn);
      const body = node("session-body");
      win.append(actions, body);
      page.stage.append(win);
      return { win, body, title: node(), closeBtn };
    },
    sessionPresentation: (_label, _repo, prior, owner) => ({
      daemonId: owner?.daemon_id ?? prior?.daemonId ?? null,
      environment: null,
      checkout: null,
      tooltip: "",
    }),
    renderTitle: noop,
    closeCheckoutMenu: noop,
    restartWin: noop,
    ensureListing: noop,
    buildKeyBar: () => ({}),
    applyDormancy: dormancy.applyDormancy,
    attachTerminal: terminal.attachTerminal,
    budget,
    askConfirm: () => Promise.resolve(true),
    toast: ({ text }) => page.toasts.push(text),
    ...records,
    currentDesk: () => layout,
    reloadDesk: () => Promise.resolve(),
    recordLeft: noop,
    restoreRect: () => ({}),
    applyExtent: noop,
    changed: dormancy.changed,
    spawnPlaceholder: noop,
    spawnOrMissing: noop,
    markRelaunch: noop,
  });
  const restore = createDeskRestore({
    window,
    document: { dispatchEvent: noop },
    wins: page.wins,
    popups: { detachedIds: () => [], commitDetached: noop, newPopupEntry: noop },
    loadDesk: () => layout,
    readSessions: () => Promise.resolve({ sessions, unheard: new Set() }),
    spawnWindow: spawn.spawnWindow,
    spawnPlaceholder: (record) => (page.placeholders ??= []).push(record.id),
    showShell: spawn.showShell,
    fences: () => [],
    isDeskLoaded: () => true,
    whenDeskLoaded: () => Promise.resolve(),
    renderFences: noop,
    renderNotes: noop,
    applyExtent: noop,
    raiseMaximized: noop,
    applyLanding: noop,
  });
  window.WBConsole.placeTabs = createPlace({
    document: { ...document, dispatchEvent: noop },
    stage: () => page.stage,
    tabsPane: () => page.pane,
    pageWindows: everyWindow,
    focusWin: noop,
    moved: dormancy.applyDormancy,
  }).placeTabs;
  window.WBView = { ...window.WBView, patch: (view) => (page.view = view) };
  return Object.assign(page, {
    spawn,
    records,
    dormancy,
    sockets,
    tabs: state.$store.tabs,
    names: () => state.$store.tabs.tabs.map((tab) => tab.title),
    idsOn: (el) => el.querySelectorAll(".session-window").map((win) => win._deskId),
    restore: async () => {
      restore.restoreDesk();
      await new Promise(setImmediate);
    },
  });
}

// The daemon says `verb` on the channel `channel`.
function say(channel, verb, payload) {
  const bytes = Buffer.from(JSON.stringify({ id: 0, verb, payload }));
  channel.frame(Uint8Array.from([TAG_COMMAND, ...bytes]));
}

const opened = (channel, more = {}) =>
  say(channel, "session-open", { session_id: ROW.id, daemon_id: DAEMON, ...more });

const CLOSE = `POST /api/sessions/close?id=7&repo=~&daemon=${DAEMON}`;

// The buttons and the calls that start a console again, or beside it.
const offers = (win) => [
  win.querySelectorAll(".session-new, .session-column").length,
  typeof win._restart === "function",
  typeof win._relaunchIn === "function",
];

const settled = () => new Promise(setImmediate);

test("Shell opens a tab with no desk record", (t) => {
  const page = openPage(t);
  page.spawn.openShell(TARGET);
  const [win] = page.wins;
  const [channel] = page.sockets.channels;
  const { console: free, engine_shell: shell, daemon, record } = channel.payload;
  assert.deepEqual(
    { free, shell, daemon, record },
    { free: 1, shell: { engine: "e-1", container: "c-1" }, daemon: DAEMON, record: undefined },
  );
  assert.deepEqual(page.names(), ["Consoles", "api · shell"]);
  assert.equal(page.tabs.active, page.tabs.tabs[1].id, "the tab is in front");
  assert.deepEqual([page.idsOn(page.stage), page.idsOn(page.pane)], [[], [win._deskId]]);
  assert.deepEqual(page.stage.children, [], "the stage has no shadow of it");
  opened(channel);
  page.records.setWin(win, { locked: true });
  assert.deepEqual(page.changes, []);
  assert.deepEqual(page.view.consoleTabs, [], "the browser stores no tab of it");

  page.spawn.open({ repo: null, plain: true });
  assert.deepEqual(page.changes.map(({ op, type }) => [op, type]), [["create", "window"]]);
  assert.equal(page.idsOn(page.stage).length, 1, "a free console is on the desk");
});

test("a reload keeps the shell out of the desk", async (t) => {
  // An ended free console whose record says the same as the shell, and a live console.
  const layout = [{ id: "w-old", repo: "~", agent: "shell", kind: "console", rect: {}, sessionId: 7 }];
  const plain = { id: 8, repo: "~", agent: "console", kind: "console", daemon_id: DAEMON };
  const page = openPage(t, { sessions: [ROW, plain], layout });
  await page.restore();
  assert.deepEqual(page.placeholders, ["w-old"], "the shell is not taken for the ended console");
  const [adopted, shell] = page.wins;
  assert.deepEqual(page.idsOn(page.stage), [adopted._deskId], "only the free console is adopted");
  assert.deepEqual(page.idsOn(page.pane), [shell._deskId]);
  assert.deepEqual(page.names(), ["Consoles", "api · shell"]);
  assert.equal(page.tabs.active, "consoles", "a reload brings no tab to the front");
  const ids = page.sockets.channels.map((channel) => channel.payload.id);
  assert.deepEqual(ids, [7], "a page is attached to the shell at once");
  assert.deepEqual(page.changes, []);
});

test("closing the shell tab ends its session", async (t) => {
  const page = openPage(t);
  const open = () => {
    page.spawn.openShell(TARGET);
    return page.sockets.channels.at(-1);
  };
  const close = () => {
    page.tabs.closeTab(page.tabs.tabs.at(-1).id);
    const asked = page.asked.splice(0);
    return { asked, windows: page.wins.size };
  };
  opened(open());
  assert.deepEqual(close(), { asked: [CLOSE], windows: 0 });
  assert.deepEqual([page.names(), page.idsOn(page.pane)], [["Consoles"], []]);
  assert.equal(page.sockets.channels[0].closes, 1);

  // Closed before the daemon said which session it is: it ends when the daemon says so.
  const early = open();
  assert.deepEqual(close(), { asked: [], windows: 1 });
  assert.deepEqual(page.idsOn(page.stage), [], "and is not put on the desk");
  opened(early);
  assert.deepEqual([page.asked.splice(0), page.wins.size], [[CLOSE], 0]);

  // Another page drives it, as with any console: only the tab closes.
  opened(open(), { watch: true });
  assert.deepEqual(close(), { asked: [], windows: 0 });

  assert.deepEqual(page.toasts, []);
  page.closeStatus = 502;
  opened(open());
  close();
  await settled();
  assert.deepEqual(page.toasts, ["Could not close the shell. It ends by itself in 15 minutes."]);
});

test("an ended shell offers no start again", (t) => {
  const page = openPage(t);
  page.spawn.open({ repo: null, plain: true });
  page.spawn.openShell(TARGET);
  const [plain, shell] = page.wins;
  const channel = page.sockets.channels.at(-1);
  opened(channel);
  say(channel, "session-end", { reason: "child-exited" });
  channel.end("closed");
  assert.equal(shell.classList.contains("ended"), true);
  assert.deepEqual(offers(shell), [0, false, false]);
  assert.deepEqual(offers(plain), [2, true, true], "a free console offers them");
  assert.equal(shell.querySelector(".badge").textContent, "Not saved · closes with the tab");
  page.tabs.closeTab(page.tabs.active);
  assert.deepEqual([page.asked, page.wins.size], [[], 1], "nothing is left to end");
});

test("a failed shell shows the words of its engine", (t) => {
  const page = openPage(t);
  const words = "exec failed: /var/lib/x";
  const rows = [
    [{ reason: "refused", message: "the engine refused it with error 500", engine_text: words }, "The engine refused it with error 500."],
    [{ reason: "child-exited", cause: "exited", engine_text: words }, "The shell may still run in the container."],
    [{ reason: "child-exited", cause: "exited" }, null],
  ];
  for (const [end, cause] of rows) {
    page.spawn.openShell(TARGET);
    const channel = page.sockets.channels.at(-1);
    if (end.reason !== "refused") opened(channel);
    say(channel, "session-end", end);
    channel.end("closed");
    const strip = [...page.wins].at(-1).querySelector(".more-line");
    assert.equal(strip?.children[0].textContent ?? null, cause);
    if (cause) assert.equal(strip.querySelector(".more-detail-text").textContent, words);
  }
});

test("a shell in a hidden tab keeps its page", (t) => {
  const page = openPage(t);
  page.spawn.openShell(TARGET);
  page.spawn.open({ repo: null, plain: true });
  const [shell, plain] = page.wins;
  const [first, second] = page.sockets.channels;
  opened(first);
  say(second, "session-open", { session_id: 8, daemon_id: DAEMON });
  page.tabs.activate("consoles");
  // `fakePage` has the clock.
  mock.timers.tick(60 * 60 * 1000);
  assert.deepEqual([shell._dormant, plain._dormant], [false, true]);
  assert.equal(first.closes, 0);
});
