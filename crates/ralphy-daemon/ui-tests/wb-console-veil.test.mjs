// The veil of a placeholder: the saved screen under a grey layer, the hint,
// and "Starting…" from the click until the new session opens (ADR-0083 D8, D13).
import { test } from "node:test";
import assert from "node:assert/strict";
import { createPlaceholders } from "../assets/ui/wb-console-placeholder.ts";
import { swapFetch } from "./harness-fakes.mjs";
import { fixture } from "./harness.mjs";

// An element of a page with no DOM: enough for the placeholder and the veil.
function fakeElement(tag = "div") {
  const listeners = {};
  const classes = new Set();
  const el = {
    tagName: tag.toUpperCase(),
    children: [],
    parent: null,
    hidden: false,
    disabled: false,
    textContent: "",
    classList: {
      add: (...names) => names.forEach((n) => classes.add(n)),
      remove: (...names) => names.forEach((n) => classes.delete(n)),
      contains: (n) => classes.has(n),
    },
    set className(value) {
      classes.clear();
      for (const n of value.split(" ").filter(Boolean)) classes.add(n);
    },
    get className() {
      return [...classes].join(" ");
    },
    get isConnected() {
      return el.parent !== null || el.root === true;
    },
    append(...kids) {
      for (const kid of kids) {
        kid.remove?.();
        kid.parent = el;
        el.children.push(kid);
      }
    },
    remove() {
      if (el.parent) el.parent.children = el.parent.children.filter((k) => k !== el);
      el.parent = null;
      el.root = false;
    },
    addEventListener(type, fn) {
      (listeners[type] ??= []).push(fn);
    },
    click() {
      for (const fn of listeners.click ?? []) fn({ stopPropagation() {} });
    },
    querySelector(sel) {
      const name = sel.slice(1);
      for (const kid of el.children) {
        if (kid.classList.contains(name)) return kid;
        const deeper = kid.querySelector(sel);
        if (deeper) return deeper;
      }
      return null;
    },
  };
  return el;
}

// A window the chrome builds: a frame on the stage with a body inside.
function fakeChrome() {
  const win = fakeElement();
  win.root = true;
  const body = fakeElement();
  body.className = "session-body";
  const newBtn = fakeElement("button");
  newBtn.className = "session-new";
  win.append(newBtn, body);
  return { win, body, title: fakeElement(), closeBtn: fakeElement() };
}

function placeholders(spawned, answer = false, peerGroups = new Map()) {
  return createPlaceholders({
    window: {},
    document: { createElement: fakeElement },
    wins: new Set(),
    budget: { trackDormancy() {}, untrackDormancy() {} },
    buildChrome: () => fakeChrome(),
    spawnWindow: (req) => {
      const { win } = fakeChrome();
      spawned.push({ req, win });
      return win;
    },
    deskOf: (win) => ({ id: win._deskId, rect: { x: 0, y: 0, w: 1, h: 1 } }),
    recordBirth: (win, record) => {
      win._deskId = record.id;
    },
    readSessions: () => Promise.resolve({ sessions: [], unheard: new Set() }),
    peerGroups,
    wakePeerNow: () => null,
    reloadDesk: () => Promise.resolve(null),
    loadDesk: () => [{ id: "rec-1", kind: "console", agent: "pwsh", repo: "owner/r" }],
    forgetRecord() {},
    askConfirm: () => Promise.resolve(answer),
    applyExtent() {},
    changed() {},
  });
}

// The daemon saved `screen` for `rec-1`, and nothing for any other record.
function serveScreen(t, screen) {
  return swapFetch(t, (url) =>
    Promise.resolve(url === "/api/sessions/screen?record=rec-1"
      ? new Response(screen, { headers: { "content-type": "text/plain; charset=utf-8" } })
      : new Response(null, { status: 404 }),
    ),
  );
}

const settle = () =>
  new Promise((resolve) => {
    setTimeout(resolve, 0);
  });
const RECORD = { id: "rec-1", kind: "console", agent: "pwsh", repo: "owner/r" };

function veilOf(win) {
  const body = win.querySelector(".session-body");
  return body?.children.find((kid) => kid.classList.contains("console-veil")) ?? null;
}

test("the placeholder shows the saved screen under the veil", async (t) => {
  serveScreen(t, "PS C:\\> dir\nlast line");
  const win = placeholders([]).spawnPlaceholder({ ...RECORD });
  await settle();
  const veil = veilOf(win);
  assert.ok(veil, "the veil covers the body");
  const screen = veil.querySelector(".console-veil-screen");
  assert.equal(screen.tagName, "PRE");
  assert.equal(screen.textContent, "PS C:\\> dir\nlast line");
  const hint = veil.querySelector(".console-veil-hint");
  assert.equal(hint.textContent, "Stopped. Click to start.");
});

test("a placeholder with no saved screen has no veil", async (t) => {
  serveScreen(t, "");
  const win = placeholders([]).spawnPlaceholder({ ...RECORD, id: "rec-2" });
  await settle();
  assert.equal(veilOf(win), null);
});

test("a peer console asks for its screen with the peer's id", async (t) => {
  const peer = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
  const urls = [];
  swapFetch(t, (url) => {
    urls.push(url);
    return Promise.resolve(new Response(null, { status: 404 }));
  });
  placeholders([]).spawnPlaceholder({ ...RECORD, repo: `${peer}/owner/r` });
  await settle();
  assert.deepEqual(urls, [
    `/api/sessions/screen?record=rec-1&daemon=${peer}`,
    `/api/sessions/action?record=rec-1&daemon=${peer}`,
  ]);
});

test("a click shows starting until the session opens", async (t) => {
  serveScreen(t, "the last screen");
  const spawned = [];
  const win = placeholders(spawned).spawnPlaceholder({ ...RECORD });
  await settle();
  const veil = veilOf(win);
  veil.click();
  const hint = veil.querySelector(".console-veil-hint");
  assert.equal(hint.textContent, "Starting…", "the click says the console starts");
  await settle();
  assert.equal(spawned.length, 1, "the click started one console");
  const [{ req, win: started }] = spawned;
  assert.equal(veilOf(started), veil, "the new window keeps the veil while it starts");
  assert.equal(hint.textContent, "Starting…");
  req.onSession(7, {});
  assert.equal(veilOf(started), null, "the session's open takes the veil away");
});

test("a start that ends before its session opens takes the veil away", async (t) => {
  serveScreen(t, "the last screen");
  const spawned = [];
  const win = placeholders(spawned).spawnPlaceholder({ ...RECORD });
  await settle();
  veilOf(win).click();
  await settle();
  const [{ req, win: started }] = spawned;
  assert.ok(veilOf(started));
  req.onEnded(null, null);
  assert.equal(veilOf(started), null, "the terminal under it says why");
});

// The daemon saved a screen for `rec-1` and says a click on it does `action`.
function serveAction(t, action) {
  return serveReply(t, { action });
}

function serveReply(t, reply) {
  return swapFetch(t, (url) =>
    Promise.resolve(
      url === "/api/sessions/action?record=rec-1"
        ? Response.json(reply)
        : new Response("the last screen", { headers: { "content-type": "text/plain" } }),
    ),
  );
}

const AGENT = { id: "rec-1", kind: "agent", agent: "claude", repo: "owner/r" };

test("a console that can continue says so on its veil, and can leave its conversation", async (t) => {
  serveAction(t, "continue");
  const win = placeholders([]).spawnPlaceholder({ ...AGENT });
  await settle();
  assert.equal(win.querySelector(".session-reconnect").textContent, "Start");
  assert.equal(typeof win._restart, "function");
  assert.equal(win.querySelector(".session-new").hidden, false);
  const veil = veilOf(win);
  assert.equal(veil.classList.contains("ended"), false);
  const hint = veil.querySelector(".console-veil-hint");
  assert.equal(hint.textContent, "Sleeping. Click to start.");
  assert.ok(veil.querySelector(".console-veil-moon"), "a sleeping console shows the moon");
});

test("a console that cannot continue offers only Start", async (t) => {
  serveAction(t, "start_new");
  const win = placeholders([]).spawnPlaceholder({ ...AGENT });
  await settle();
  assert.equal(win.querySelector(".session-reconnect").textContent, "Start");
  assert.equal(win._restart, null, "Start already starts new");
  assert.equal(win.querySelector(".session-new").hidden, true);
  assert.equal(veilOf(win).classList.contains("ended"), true);
  assert.equal(veilOf(win).querySelector(".console-veil-moon"), null, "no moon: it ended");
});

test("start in the menu does what a click does, and says what comes back", async (t) => {
  serveAction(t, "continue");
  const spawned = [];
  const win = placeholders(spawned).spawnPlaceholder({ ...AGENT });
  assert.equal(win._startRun().title, "", "the daemon did not say what a click does yet");
  await settle();
  assert.equal(win._startRun().title, "Continues the conversation.");
  win._startRun().run();
  assert.equal(veilOf(win).querySelector(".console-veil-hint").textContent, "Starting…");
  assert.equal(win._startRun(), null, "one start at a time");
  await settle();
  assert.deepEqual(
    spawned.map(({ req }) => [req.agent, req.startNew]),
    [["claude", false]],
  );
  serveAction(t, "start_new");
  const again = [];
  const ended = placeholders(again).spawnPlaceholder({ ...AGENT });
  await settle();
  assert.equal(ended._startRun().title, "Starts a new conversation.");
  ended._startRun().run();
  await settle();
  assert.equal(again.length, 1, "it starts with no question");
});

test("start in the menu is off while a click would not start this console", async (t) => {
  serveAction(t, "continue");
  const gone = placeholders([]).spawnPlaceholder({ ...AGENT }, "wt-a");
  const refused = placeholders([]).spawnPlaceholder({ ...AGENT }, null, { message: "no" });
  await settle();
  assert.equal(gone._startRun(), null, "its worktree is gone");
  assert.equal(refused._startRun(), null, "its machine refused it");
});

test("a peer that comes back is asked again what a click does", async (t) => {
  const peer = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
  const groups = new Map([[peer, { daemon_id: peer, state: "unreachable" }]]);
  let back = false;
  swapFetch(t, () =>
    Promise.resolve(
      back ? Response.json({ action: "start_new" }) : new Response(null, { status: 404 }),
    ),
  );
  const record = { ...AGENT, repo: `${peer}/owner/r` };
  const win = placeholders([], false, groups).spawnPlaceholder(record);
  await settle();
  assert.equal(win._startRun(), null, "the peer is away");
  assert.equal(typeof win._restart, "function", "a conversation may be there");
  back = true;
  groups.set(peer, { daemon_id: peer, state: "reachable" });
  win._peerRefresh();
  await settle();
  assert.equal(win._startRun().title, "Starts a new conversation.");
  assert.equal(win._restart, null);
  assert.equal(win.querySelector(".session-new").hidden, true);
});

test("start new on a console that can continue asks first, then starts new", async (t) => {
  serveAction(t, "continue");
  const spawned = [];
  placeholders(spawned, false).spawnPlaceholder({ ...AGENT })._restart();
  await settle();
  assert.equal(spawned.length, 0, "a no starts nothing");
  placeholders(spawned, true).spawnPlaceholder({ ...AGENT })._restart();
  await settle();
  assert.deepEqual(
    spawned.map(({ req }) => [req.agent, req.startNew]),
    [["claude", true]],
  );
});

test("a console that the automatic sleep ended says after how much idle time", async (t) => {
  serveReply(t, fixture("api-sessions-action--idle"));
  const win = placeholders([]).spawnPlaceholder({ ...AGENT });
  await settle();
  const hint = veilOf(win).querySelector(".console-veil-hint");
  assert.equal(hint.textContent, "Sleeping after 60 min idle. Click to start.");
});
