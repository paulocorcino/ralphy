// Unit tests for assets/ui/wb-attention.ts, the attention list on the rail:
// the count in the tab title, and the row's one action, done by a click on it.
// The list itself is the daemon's (`GET /api/attention`); the reply here is
// the shared one the Rust route test wrote (fixtures/api-attention.json).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, partMarkup, swapFetch } from "./harness.mjs";
import { LINK_BEAT_MS, LINK_TRIES, ageText, wbAttention } from "../assets/ui/wb-attention.ts";
import { WBNotify } from "../assets/ui/wb-notify.ts";
import { WBView } from "../assets/ui/wb-client-view.ts";
import { connectionStore } from "../assets/ui/wb-connection-store.ts";

// The part that holds the rail button and its panel.
const PART = "wb-attention.part.html";
const PEER = "01ARZ3NDEKTSV4RRFFQ69G5FAW";

// The first request of the shared reply: a console that waits.
const waitingRow = () => fixture("api-attention").requests[0];

// A peer's copy of a request, as the daemon the page talks to joins it.
function fromPeer(request) {
  return {
    ...request,
    id: `${PEER}/${request.id}`,
    console: `${PEER}/${request.console}`,
    repo: `${PEER}/${request.repo}`,
  };
}

// The component as Alpine builds it, with a window, a document, a fetch that
// answers with `answer` (by default each read gets the next of `replies`), the
// stores it reads, and the console's `reveal`. `init` is not run: each test
// calls what it needs. The test files share one process, so `t.after` puts
// the globals back.
const GLOBALS = ["window", "document", "WBConsole", "Notification", "localStorage"];

function page(t, { replies = [], sessions = [], projects = [], tabOf = () => {}, answer = null } = {}) {
  const saved = GLOBALS.map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]);
  t.after(() => {
    for (const [name, d] of saved) {
      if (d) Object.defineProperty(globalThis, name, d);
      else delete globalThis[name];
    }
  });
  const reveals = [];
  const activated = [];
  globalThis.window = {
    addEventListener() {},
    dispatchEvent() {},
    setInterval: () => 0,
    clearInterval() {},
    location: { search: "", href: "http://127.0.0.1:7431/" },
  };
  globalThis.document = { title: "Ralphy", hidden: false, addEventListener() {} };
  globalThis.WBConsole = { reveal: (id) => reveals.push(id) };
  swapFetch(t, answer ?? (() => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(replies.shift()) })));
  const tabs = {
    active: "files",
    tabOf,
    activate(id) {
      activated.push(id);
      tabs.active = id;
    },
  };
  const data = wbAttention();
  data.$store = {
    projects: { liveSessions: sessions, projects, fleetPeers: [], repoRef: (p) => p.slug },
    tabs,
  };
  data.$nextTick = (fn) => fn();
  return { data, reveals, activated };
}

test("the title shows the count of open requests", async (t) => {
  const one = fixture("api-attention").requests[0];
  assert.equal(one.kind, "console-waiting");
  const { data } = page(t, { replies: [{ requests: [one, fromPeer(one)] }, { requests: [] }] });
  await data.read();
  assert.equal(data.count(), 2);
  assert.equal(document.title, "(2) Ralphy");
  await data.read();
  assert.equal(data.count(), 0);
  assert.equal(document.title, "Ralphy");
});

const repoSession = (repo, record) => ({ id: 1, repo, agent: "claude", kind: "agent", started_at: 1, daemon_id: "", environment: "", record });

test("go to the console focuses its window", (t) => {
  const one = fixture("api-attention").requests[0];
  const { data, reveals, activated } = page(t, {
    sessions: [repoSession(one.repo, "w-local"), repoSession(`${PEER}/${one.repo}`, "w-peer")],
  });
  data.open = true;
  data.goTo(fromPeer(one));
  assert.deepEqual(reveals, ["w-peer"]);
  assert.deepEqual(activated, ["consoles"]);
  assert.equal(data.open, false);
  data.goTo(one);
  assert.deepEqual(reveals, ["w-peer", "w-local"]);
});

test("go to the console shows a console in its own tab there", (t) => {
  const one = fixture("api-attention").requests[0];
  const { data, reveals, activated } = page(t, {
    sessions: [{ id: 1, repo: one.repo, agent: "claude", kind: "agent", started_at: 1, daemon_id: "", environment: "", record: "w-local" }],
    tabOf: (id) => (id === "w-local" ? { id: "console:w-local" } : undefined),
  });
  data.goTo(one);
  assert.deepEqual(activated, ["console:w-local"]);
  assert.deepEqual(reveals, []);
});

test("a row names the console's project, not its slug", (t) => {
  const one = { ...fixture("api-attention").requests[0], repo: "path-d087a294b65ada0a" };
  const { data } = page(t, { projects: [{ slug: "path-d087a294b65ada0a", name: "plain" }] });
  assert.equal(data.nameOf(one), "plain");
  assert.equal(data.nameOf({ ...one, repo: "owner/other" }), "owner/other");
});

// pin: a click on the row runs act(r) and its tooltip names the action —
// the @click and :title bindings are only in the markup, and node runs no Alpine.
test("a run's row opens the run, and a console's row goes to the console", (t) => {
  const { data } = page(t);
  const sent = [];
  window.dispatchEvent = (e) => sent.push([e.type, e.detail]);
  const run = { id: "run:01R", kind: "run-waiting", vendor: "codex", repo: "owner/r", run: "01R", issue: "71", since: "", dismissable: false };
  assert.equal(data.actionOf(run), "run");
  assert.equal(data.kindOf(run), "Waits for you");
  data.open = true;
  data.openRun(run);
  assert.equal(data.open, false);
  assert.deepEqual(sent, [["workbench:run-select", { repo: "owner/r", runid: "01R" }]]);
  for (const kind of ["console-waiting", "console-silent"]) {
    assert.equal(data.actionOf({ ...run, kind }), "console", kind);
  }
  // The row is one button: its click does the action, its tooltip names it.
  const markup = partMarkup(PART);
  assert.match(markup, /class="attention-main"[^>]*:title="actionTitle\(r\)" @click="act\(r\)"/u);
  assert.equal(data.actionTitle(run), "Open the run");
  assert.equal(data.actionTitle({ ...run, kind: "console-waiting" }), "Go to the console");
});

test("a click on a row does the action of its kind, and a finished run's does nothing", (t) => {
  const { data } = page(t);
  const done = [];
  data.goTo = (r) => done.push(["console", r.kind]);
  data.openRun = (r) => done.push(["run", r.kind]);
  for (const kind of ["console-waiting", "console-silent", "console-done", "run-waiting", "run-finished"]) {
    data.act({ ...waitingRow(), kind });
  }
  assert.deepEqual(done, [
    ["console", "console-waiting"],
    ["console", "console-silent"],
    ["console", "console-done"],
    ["run", "run-waiting"],
  ]);
});

// pin: the row's dot takes dotOf(r) as its class —
// the :class binding is only in the markup, and node runs no Alpine over it.
test("the dot of a row says its kind", (t) => {
  const { data } = page(t);
  const dot = (kind) => data.dotOf({ ...waitingRow(), kind });
  assert.equal(dot("console-waiting"), "waiting");
  assert.equal(dot("run-waiting"), "waiting");
  assert.equal(dot("console-silent"), "silent");
  assert.equal(dot("console-done"), "done");
  assert.equal(dot("run-finished"), "");
  assert.match(partMarkup(PART), /<span class="dot" :class="dotOf\(r\)"><\/span>/u);
});

test("the age of a request is short", () => {
  const at = Date.parse("2026-11-03T10:00:00Z");
  const after = (ms) => ageText("2026-11-03T10:00:00Z", at + ms);
  assert.equal(after(59_000), "Now");
  assert.equal(after(5 * 60_000), "5m");
  assert.equal(after(59 * 60_000), "59m");
  assert.equal(after(2 * 3_600_000), "2h");
  assert.equal(after(3 * 86_400_000), "3d");
  assert.equal(ageText("not a time", at), "");
});

// pin: the Clear buttons are bound to dismiss(r) and dismissAll() —
// the bindings are only in the markup, and node runs no Alpine over it.
test("each request can be cleared, one by one or all together", async (t) => {
  const waiting = fixture("api-attention").requests[0];
  const [one, two] = fixture("api-attention--finished").requests;
  const sent = [];
  let list = [waiting, one, two];
  const answer = (url, init) => {
    if (init.method === "POST") {
      const { id } = JSON.parse(init.body);
      sent.push(id);
      list = list.filter((r) => r.id !== id);
    }
    const body = init.method === "POST" ? fixture("api-attention-dismiss") : { requests: list };
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(body) });
  };
  const { data } = page(t, { answer });
  data.$store.modals = { flash: (m) => assert.fail(`flashed ${m}`) };
  await data.read();
  assert.equal(data.canDismissAny(), true);
  for (const row of data.requests) assert.equal(data.canDismiss(row), true, row.kind);
  await data.dismiss(one);
  assert.deepEqual(sent, [one.id]);
  assert.deepEqual(data.requests.map((r) => r.id), [waiting.id, two.id]);
  await data.dismissAll();
  assert.deepEqual(sent, [one.id, waiting.id, two.id]);
  assert.equal(data.nothingWaits(), true);
  assert.equal(data.canDismissAny(), false);
  const markup = partMarkup(PART);
  assert.match(markup, /x-show="canDismiss\(r\)" @click="dismiss\(r\)"\s+title="Clear"/u);
  assert.match(markup, /x-show="canDismissAny\(\)">\s*<button class="btn" type="button" @click="dismissAll\(\)"/u);
});

test("a request that the daemon does not clear stays, and the page says so", async (t) => {
  const waiting = fixture("api-attention").requests[0];
  const answer = (url, init) =>
    init.method === "POST"
      ? Promise.reject(new Error("no answer"))
      : Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ requests: [waiting] }) });
  const { data } = page(t, { answer });
  const said = [];
  data.$store.modals = { flash: (m) => said.push(m) };
  await data.read();
  await data.dismissAll();
  assert.deepEqual(said, ["Could not clear. Try again."]);
  assert.equal(data.count(), 1);
});

// pin: the row shows `r.detail` —
// the bindings are only in the markup, and node runs no Alpine over it.
test("a worktree notice names its path and opens nothing", (t) => {
  const { data } = page(t);
  const done = [];
  data.goTo = (r) => done.push(["console", r.kind]);
  data.openRun = (r) => done.push(["run", r.kind]);
  const outside = fixture("api-attention--worktree").requests[0];
  assert.equal(outside.kind, "worktree-outside");
  assert.equal(outside.detail, "/work/worktrees-sibling", "the detail is the path");
  assert.equal(data.kindOf(outside), "Agent worktree outside the project");
  // A kept tree's detail says in plain words why the tree was kept.
  const kept = { ...outside, kind: "worktree-kept", detail: "it has uncommitted changes" };
  assert.equal(data.kindOf(kept), "Agent worktree kept");
  for (const row of [outside, kept]) {
    assert.equal(data.actionOf(row), "none", row.kind);
    assert.equal(data.actionTitle(row), "Show the whole text", row.kind);
    assert.equal(data.dotOf(row), "", row.kind);
    assert.equal(data.canDismiss(row), true, row.kind);
    data.act(row);
  }
  assert.deepEqual(done, [], "a worktree notice opens nothing");
  // The second line holds only the parts a row has, with no separator first.
  assert.equal(
    data.subOf({ ...outside, vendor: "" }),
    "Agent worktree outside the project · /work/worktrees-sibling",
  );
  assert.equal(
    data.subOf({ ...outside, detail: "" }),
    `${outside.vendor} · Agent worktree outside the project`,
  );
  const markup = partMarkup(PART);
  assert.match(markup, /class="attention-sub" x-text="subOf\(r\)"/u);
});

test("an attention.dirty push reads the list again", (t) => {
  page(t);
  const sent = [];
  window.dispatchEvent = (e) => sent.push(e.type);
  document.querySelector = () => null;
  const store = connectionStore({ messages: { flash() {} }, detached: { dirty: () => false, close() {} } });
  store.onPresencePush("attention.dirty", fixture("attention.dirty"));
  assert.deepEqual(sent, ["workbench:attention-reread"]);
});

// The browser's notifications: a class that keeps what it was asked, and the
// storage of this device.
function notifications(permission, answer = permission) {
  const shown = [];
  const asked = [];
  const stored = new Map();
  globalThis.Notification = class {
    static permission = permission;
    static requestPermission() {
      asked.push(true);
      this.permission = answer;
      return Promise.resolve(answer);
    }
    constructor(title, options) {
      shown.push({ title, ...options });
    }
  };
  // The per-client view keeps one record under one key.
  globalThis.localStorage = { getItem: (k) => stored.get(k) ?? null, setItem: (k, v) => stored.set(k, v) };
  window.focus = () => {};
  const view = () => JSON.parse(stored.get(WBView.KEY) ?? "{}");
  return { shown, asked, stored, view };
}

// pin: the panel has no Notify me switch, because the switch is in Settings —
// the text is only in the markup, and node runs no Alpine over it.
test("the notification is off by default", async (t) => {
  const { data } = page(t, { replies: [{ requests: [waitingRow()] }] });
  const { shown, asked, stored, view } = notifications("default", "granted");
  data.init();
  await data.read();
  assert.equal(WBNotify.isOn(), false, "off until the operator turns it on");
  assert.deepEqual(asked, [], "no permission is asked before the switch");
  assert.equal(stored.size, 0);
  assert.deepEqual(shown, []);
  assert.doesNotMatch(partMarkup(PART), /Notify me/u, "the switch is in Settings, not in the panel");

  assert.equal(await WBNotify.turn(true), true);
  assert.equal(asked.length, 1, "turning it on asks once");
  assert.equal(WBNotify.isOn(), true);
  assert.equal(view().notify, true, "the choice is kept on this device");
  assert.equal(await WBNotify.turn(false), false);
  assert.equal(WBNotify.isOn(), false);
  assert.equal(view().notify, false);

  // A browser that already allowed notifications does not turn the switch on
  // by itself; the saved choice does.
  const granted = notifications("granted");
  assert.equal(WBNotify.isOn(), false, "nothing saved: off");
  granted.stored.set(WBView.KEY, JSON.stringify({ v: 1, notify: true }));
  assert.equal(WBNotify.isOn(), true, "saved on, and allowed: on");
});

test("a refused permission leaves the switch off", async (t) => {
  page(t);
  const { view } = notifications("default", "denied");
  assert.equal(await WBNotify.turn(true), false);
  assert.equal(WBNotify.isOn(), false);
  assert.equal(view().notify, false);
});

test("the notification fires only when the tab is hidden", async (t) => {
  const first = waitingRow();
  const second = { ...first, id: "console:2", console: "2" };
  const { data } = page(t, { projects: [{ slug: first.repo, name: "plain" }] });
  const { shown } = notifications("granted");
  await WBNotify.turn(true);

  data.show([]);
  document.hidden = false;
  data.show([first]);
  assert.deepEqual(shown, [], "a visible tab shows none");

  document.hidden = true;
  data.show([first, second]);
  assert.equal(shown.length, 1, "a hidden tab shows one for the new request");
  assert.equal(shown[0].tag, "console:2");
  assert.equal(shown[0].title, "plain");
  data.show([first, second]);
  assert.equal(shown.length, 1, "a request the page already knew shows none");

  await WBNotify.turn(false);
  data.show([first, second, { ...first, id: "console:3" }]);
  assert.equal(shown.length, 1, "the switch off shows none");
});

test("what is on the page at load is not new", async (t) => {
  const { data } = page(t);
  const { shown } = notifications("granted");
  await WBNotify.turn(true);
  document.hidden = true;
  data.show([waitingRow()]);
  assert.deepEqual(shown, []);
});

test("known request ids stay out of the reactive data", async (t) => {
  const { data } = page(t);
  const { shown } = notifications("granted");
  await WBNotify.turn(true);
  const row = waitingRow();
  data.show([row]);
  const held = Object.values(data).filter((v) => v instanceof Set);
  assert.equal(
    held.some((set) => set.has(row.id)),
    false,
    "no field of the data holds the ids",
  );
  document.hidden = true;
  data.show([row]);
  assert.deepEqual(shown, [], "a request seen once is not new again");
});

const inside = (record) => ({ closest: () => ({ _deskId: record }) });

test("opening the console of a done request dismisses it", async (t) => {
  const waiting = waitingRow();
  const done = { ...waiting, id: "done:1:1", kind: "console-done", detail: undefined, dismissable: true };
  const session = { id: 1, repo: waiting.repo, agent: "claude", kind: "agent", started_at: 1, daemon_id: "", environment: "", record: "w-local" };
  const sent = [];
  const answer = (url, init) => {
    sent.push([init.method, url, init.body]);
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ requests: [] }) });
  };
  const { data } = page(t, { sessions: [session], answer });
  assert.equal(data.kindOf(done), "Done");
  assert.equal(data.actionOf(done), "console");
  assert.equal(data.canDismiss(done), true);
  data.requests = [done, waiting];

  await data.focused(inside("w-other"));
  await data.focused({ closest: () => null });
  assert.deepEqual(sent, [], "another window, or none, dismisses nothing");

  data.focused(inside("w-local"));
  await new Promise((resolve) => { setImmediate(resolve); });
  const posts = sent.filter(([method]) => method === "POST");
  assert.deepEqual(posts, [["POST", "/api/attention/dismiss", JSON.stringify({ id: "done:1:1" })]]);
});

test("a click on the row of a silent request shows the console and dismisses it", async (t) => {
  const silent = { ...waitingRow(), id: "silent:1", kind: "console-silent", dismissable: true };
  const session = { id: 1, repo: silent.repo, agent: "antigravity", kind: "agent", started_at: 1, daemon_id: "", environment: "", record: "w-local" };
  const sent = [];
  const answer = (url, init) => {
    sent.push([init.method, url, init.body]);
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ requests: [] }) });
  };
  const { data } = page(t, { sessions: [session], answer });
  data.requests = [silent];
  data.act(silent);
  await new Promise((resolve) => { setImmediate(resolve); });
  const posts = sent.filter(([method]) => method === "POST");
  assert.deepEqual(posts, [["POST", "/api/attention/dismiss", JSON.stringify({ id: "silent:1" })]]);
});

const peerSession = (id, daemon_id, record) => ({ id, repo: "owner/app", agent: "claude", kind: "agent", started_at: 1, daemon_id, environment: "", record });

test("a console url focuses the console after load and leaves the url", (t) => {
  const { data, reveals, activated } = page(t, {
    sessions: [peerSession(7, "01OTHER", "w-other"), peerSession(7, PEER, "w-linked")],
  });
  let beat = null;
  const urls = [];
  Object.assign(window, {
    location: { search: `?console=${PEER}/7`, href: `http://127.0.0.1:7431/?console=${PEER}/7&x=1` },
    history: { state: null, replaceState: (_state, _title, url) => urls.push(url) },
    setInterval: (fn, ms) => {
      if (ms === LINK_BEAT_MS) beat = fn;
      return 1;
    },
  });
  data.init();
  assert.ok(beat, "a link starts the beat");
  beat();
  assert.deepEqual(reveals, [], "nothing before the session list is read");
  data.$store.projects.sessionsRead = { current: true };
  beat();
  assert.deepEqual(reveals, ["w-linked"], "the console of that daemon and session");
  assert.deepEqual(activated, ["consoles"]);
  assert.deepEqual(urls, ["http://127.0.0.1:7431/?x=1"], "the parameter leaves the url");
  beat();
  assert.deepEqual(reveals, ["w-linked"], "once");
});

test("a console url names a console that is not there: the url is cleaned at the end", (t) => {
  const { data, reveals } = page(t);
  let beat = null;
  const urls = [];
  Object.assign(window, {
    location: { search: "?console=01GONE/9", href: "http://127.0.0.1:7431/?console=01GONE/9" },
    history: { state: null, replaceState: (_state, _title, url) => urls.push(url) },
    setInterval: (fn, ms) => {
      if (ms === LINK_BEAT_MS) beat = fn;
      return 1;
    },
  });
  data.init();
  for (let n = 0; n <= LINK_TRIES; n++) beat();
  assert.deepEqual(reveals, []);
  assert.deepEqual(urls, ["http://127.0.0.1:7431/"]);
});
