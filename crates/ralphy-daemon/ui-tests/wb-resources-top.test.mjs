// Unit tests for the Top consumers sub-tab of the Resources tab
// (assets/ui/wb-resources-top.ts, and the `top` view of wb-resources.ts). The
// bindings run from wb-resources.part.html; the frames are the golden `top`
// frame (fixtures/machine-detail--top.json) pushed on a fake page socket.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { commandBytes, onChannel, pageSockets } from "./wb-daemon-fixture.mjs";
import { wbResourcesTop } from "../assets/ui/wb-resources-top.ts";

const MARKUP = partMarkup("wb-resources.part.html");
const SUMMARY_PART = "wb-machine-summary.part.html";
const GIB = 1024 ** 3;
const LOCAL = { key: "local", daemon: "", local: true, header: true, environment: "Windows 11", rows: [] };

// The value of `attr` on the first tag of the markup whose class list has `cls`.
function binding(cls, attr, markup = MARKUP) {
  const tag = markup.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// A scope that adds the `x-for` names of a row to another scope.
function withLocals(scope, locals) {
  return new Proxy(locals, {
    get: (own, k) => (k in own ? own[k] : scope[k]),
    set: (own, k, v) => {
      if (k in own) own[k] = v;
      else scope[k] = v;
      return true;
    },
    has: (own, k) => k in own || k in scope,
  });
}

const settle = () =>
  new Promise((r) => {
    setImmediate(r);
  });

// A page with the Resources tab of this daemon on its Top consumers sub-tab,
// the component of the table nested in it as in Alpine, and a fake socket.
function topPage({ reveals = [], sessions = [] } = {}) {
  const sockets = pageSockets();
  const loaded = loadShell({ window: fakeWindow() });
  const { state, window } = loaded;
  window.WBDaemon = sockets.d;
  window.WBView = { patch() {}, read: () => null };
  globalThis.WBConsole = { reveal: (id) => reveals.push(id) };
  const real = globalThis.WBViewer;
  globalThis.WBViewer = { setActive() {}, width: () => 1280, open() {}, close() {}, jumpTo() {}, find() {}, repath() {} };
  state.$store.tabs.init();
  state.$store.projects.liveSessions = sessions;
  state.$store.machine.take(fixture("machine-meter"));
  const expand = binding("machine-summary-expand", "@click", partMarkup(SUMMARY_PART));
  runIn({ $store: state.$store, g: LOCAL }, expand);
  const tab = loadComponent("wbResources", { from: loaded }).scope;
  tab.setSubTab("top");
  const top = withLocals(tab, { ...wbResourcesTop(), $nextTick: (fn) => Promise.resolve(fn()) });
  sockets.withFakes(() => runIn(tab, binding("resources-tab", "x-effect")));
  const ws = sockets.sockets[0];
  sockets.open(ws);
  const opens = ws.sent.filter((f) => f.channel === 0 && f.verb === "channel.open" && f.payload.level === "detail");
  const channel = opens.at(-1).payload.channel;
  const push = (payload) =>
    ws.onmessage({ data: onChannel(channel, commandBytes({ id: 0, verb: "machine.detail", payload })).buffer });
  const restore = async () => {
    await settle();
    globalThis.WBViewer = real;
    delete globalThis.WBConsole;
  };
  return { state, tab, top, ws, channel, push, opens, restore };
}

// The text of each row's `cls` element.
const column = (page, cls) =>
  valueIn(page.top, "rows()").map((row) => valueIn(withLocals(page.top, { row }), binding(cls, "x-text")));

test("a header click sorts the top consumers", async () => {
  const page = topPage();
  try {
    assert.equal(page.opens.at(-1).payload.view, "top", "the tab opens on the top view");
    const frame = fixture("machine-detail--top");
    page.push(frame);
    assert.deepEqual(column(page, "top-name-text"), ["claude.exe", "node.exe", "svchost.exe", "—"]);

    const heads = valueIn(page.top, "columns()");
    const memory = heads.find((c) => c.label === "Memory");
    runIn(withLocals(page.top, { c: memory }), binding("top-sort", "@click"));
    const sorts = page.ws.sent.filter((f) => f.channel === page.channel && f.verb === "sort");
    assert.deepEqual(
      sorts.map((f) => f.payload),
      [{ sort: "memory" }],
    );

    const rows = frame.rows.toReversed().map((r, i) => ({ ...r, memory: (8 - 2 * i) * GIB }));
    page.push({ ...frame, sort: "memory", rows });
    assert.deepEqual(column(page, "top-memory"), ["8.0 GB", "6.0 GB", "4.0 GB", "2.0 GB"]);
    assert.deepEqual(column(page, "top-name-text"), ["—", "svchost.exe", "node.exe", "claude.exe"]);
    assert.deepEqual(
      valueIn(page.top, "columns()").filter((c) => c.on).map((c) => c.label),
      ["Memory"],
      "the head of the new sort is the marked one",
    );
  } finally {
    await page.restore();
  }
});

test("a process name is shown as text", async () => {
  const page = topPage();
  try {
    const frame = fixture("machine-detail--top");
    frame.rows[0].name = "<b>x</b>";
    page.push(frame);
    assert.equal(column(page, "top-name-text")[0], "<b>x</b>");
    assert.match(MARKUP, /class="top-name-text"[^>]*x-text=/u, "the name is bound with x-text");
    assert.doesNotMatch(MARKUP, /x-html/u, "no binding writes markup");
  } finally {
    await page.restore();
  }
});

test("an unknown value shows a dash with its reason", async () => {
  const page = topPage();
  try {
    page.push(fixture("machine-detail--top"));
    const rows = valueIn(page.top, "rows()");
    const read = (row, cls, attr) => valueIn(withLocals(page.top, { row }), binding(cls, attr));
    const unknown = rows.find((r) => r.key === 4);
    assert.equal(read(unknown, "top-path", "x-text"), "—");
    assert.equal(read(unknown, "top-path", ":title"), "Not allowed by the system");
    const known = rows.find((r) => r.key === 4210);
    assert.equal(read(known, "top-path", "x-text"), "C:\\Program Files\\App\\claude.exe");
    assert.equal(read(known, "top-path", ":title"), "");
    const first = rows.find((r) => r.key === 812);
    assert.equal(read(first, "top-cpu", "x-text"), "—");
    assert.equal(read(first, "top-cpu", ":title"), "Waiting for the second reading");
  } finally {
    await page.restore();
  }
});

test("a process that belongs to none says so in its title", async () => {
  const page = topPage();
  try {
    page.push(fixture("machine-detail--top"));
    const rows = valueIn(page.top, "rows()");
    const title = (key) =>
      valueIn(withLocals(page.top, { row: rows.find((r) => r.key === key) }), binding("belongs-plain", ":title"));
    assert.equal(title(4), "No console, container or service was found for it");
    assert.equal(title(1064), "", "a service has no reason");
  } finally {
    await page.restore();
  }
});

test("the note counts the processes the sort leaves out", async () => {
  const page = topPage();
  try {
    const frame = fixture("machine-detail--top");
    const note = () => valueIn(page.top, binding("top-note", "x-text"));
    const left = /Processes left out, because the system does not let Ralphy read them: (\d+)\.$/u;
    page.push(frame);
    assert.equal(note().match(left)?.[1], "1");
    page.push({ ...frame, sort: "io" });
    assert.equal(note().match(left)?.[1], "2");
    page.push({ ...frame, sort: "memory" });
    assert.doesNotMatch(note(), left, "nothing is left out");
    page.push({ ...frame, not_ranked: undefined });
    assert.doesNotMatch(note(), left, "an older peer does not send the count");
  } finally {
    await page.restore();
  }
});

test("a console in belongs to opens the console", async () => {
  const reveals = [];
  const session = { id: 7, daemon_id: "D", record: "desk-7", repo: "o/fincal", agent: "claude", kind: "agent" };
  const page = topPage({ reveals, sessions: [session] });
  try {
    page.push(fixture("machine-detail--top"));
    const rows = valueIn(page.top, "rows()");
    const row = rows.find((r) => r.belongs.console === 7);
    assert.ok(row, "a row belongs to the console 7");
    assert.equal(valueIn(withLocals(page.top, { row }), binding("top-console", "x-show")), true);
    assert.equal(valueIn(withLocals(page.top, { row }), binding("top-console", "x-text")), "fincal (claude)");
    runIn(withLocals(page.top, { row }), binding("top-console", "@click"));
    await settle();
    assert.equal(page.state.$store.tabs.active, "consoles", "the Consoles tab shows");
    assert.deepEqual(reveals, ["desk-7"], "the console of the desk record is shown");
    const container = rows.find((r) => r.belongs.text.startsWith("docker"));
    assert.equal(valueIn(withLocals(page.top, { row: container }), binding("top-console", "x-show")), false);
  } finally {
    await page.restore();
  }
});

test("a peer with no top consumers says why it has no rows", async () => {
  const page = topPage();
  try {
    page.push({ daemon: "local", state: "disconnected", view: "top" });
    assert.equal(valueIn(page.top, binding("top-note", "x-text")), "Disconnected.");
    assert.deepEqual(valueIn(page.top, "rows()"), []);
    page.push({ daemon: "local", state: "unsupported", view: "top" });
    assert.equal(valueIn(page.top, binding("top-note", "x-text")), "This daemon does not send its top consumers.");
  } finally {
    await page.restore();
  }
});
