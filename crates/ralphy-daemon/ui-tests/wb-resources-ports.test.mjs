// Unit tests for the Ports sub-tab of the Resources tab
// (assets/ui/wb-resources-ports.ts, and the `ports` view of wb-resources.ts). The
// bindings run from wb-resources.part.html; the frames are the golden `ports`
// frame (fixtures/machine-detail--ports.json) pushed on a fake page socket.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { commandBytes, onChannel, pageSockets } from "./wb-daemon-fixture.mjs";
import { wbResourcesPorts } from "../assets/ui/wb-resources-ports.ts";

const MARKUP = partMarkup("wb-resources.part.html");
const SUMMARY_PART = "wb-machine-summary.part.html";
const LOCAL = { key: "local", daemon: "", local: true, header: true, environment: "Windows 11", rows: [] };
const TUNNEL = "abc-7257.euw.devtunnels.ms";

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

// The viewer the tab store syncs on a tab change; the real one is the page's.
const realViewer = globalThis.WBViewer;
before(() => {
  globalThis.WBViewer = { setActive() {}, width: () => 1280, open() {}, close() {}, jumpTo() {}, find() {}, repath() {} };
});
after(() => {
  globalThis.WBViewer = realViewer;
});

// A page at `host` with the Resources tab of a machine on its Ports sub-tab, the
// component of the table nested in it as in Alpine, and a fake socket. `machine`
// is the daemon key of the tab: "local" is the daemon of the page.
function portsPage({ host = "localhost", machine = "local" } = {}) {
  const sockets = pageSockets();
  const loaded = loadShell({ window: fakeWindow() });
  const { state, window } = loaded;
  window.location = { hostname: host, protocol: "http:", host: `${host}:7257`, pathname: "/", search: "" };
  window.WBDaemon = sockets.d;
  window.WBView = { patch() {}, read: () => null };
  state.$store.tabs.init();
  state.$store.machine.take(fixture("machine-meter"));
  const expand = binding("machine-summary-expand", "@click", partMarkup(SUMMARY_PART));
  runIn({ $store: state.$store, g: LOCAL }, expand);
  const tab = loadComponent("wbResources", { from: loaded }).scope;
  tab.setSubTab("ports");
  const own = { ...wbResourcesPorts(), machineKey: () => machine };
  const ports = withLocals(tab, own);
  sockets.withFakes(() => runIn(tab, binding("resources-tab", "x-effect")));
  const ws = sockets.sockets[0];
  sockets.open(ws);
  const opens = ws.sent.filter((f) => f.channel === 0 && f.verb === "channel.open" && f.payload.level === "detail");
  const channel = opens.at(-1).payload.channel;
  const push = (payload) =>
    ws.onmessage({ data: onChannel(channel, commandBytes({ id: 0, verb: "machine.detail", payload })).buffer });
  return { tab, ports, push, opens };
}

// A row of the golden frame, with its port and address replaced.
const socket = (port, extra = {}) => ({ ...fixture("machine-detail--ports").rows[2], port, ...extra });
const read = (page, row, cls, attr) => valueIn(withLocals(page.ports, { row }), binding(cls, attr));
const rowOf = (page, port) => valueIn(page.ports, "rows()").find((r) => r.port === String(port));

test("a local page offers Open for a port of its own daemon", () => {
  const page = portsPage({ host: "localhost" });
  assert.equal(page.opens.at(-1).payload.view, "ports", "the tab opens on the ports view");
  page.push(fixture("machine-detail--ports"));
  const row = rowOf(page, 5173);
  assert.equal(read(page, row, "ports-open", "x-show"), true);
  assert.equal(read(page, row, "ports-open", ":href"), "http://localhost:5173");
});

test("Open is offered only where localhost reaches the socket", () => {
  for (const { address, reach, open } of [
    { address: "127.0.0.1", reach: "this_machine", open: true },
    { address: "0.0.0.0", reach: "network", open: true },
    { address: "::", reach: "network", open: true },
    { address: "192.168.1.20", reach: "network", open: false },
  ]) {
    const page = portsPage({ host: "localhost" });
    page.push({ ...fixture("machine-detail--ports"), rows: [socket(5173, { address, reach })] });
    const row = rowOf(page, 5173);
    assert.equal(row.open, open, `${address}: Open`);
    assert.equal(row.copy, !open, `${address}: Copy address`);
  }
});

test("a remote page offers Copy address and no Open", () => {
  for (const { host, machine } of [
    { host: TUNNEL, machine: "local" },
    { host: "localhost", machine: "peer-1" },
  ]) {
    const page = portsPage({ host, machine });
    page.push({ ...fixture("machine-detail--ports"), daemon: machine });
    const row = rowOf(page, 5173);
    assert.equal(row.open, false, `${host} ${machine}: no Open`);
    assert.equal(row.href, "");
    assert.equal(row.copy, true);
    assert.equal(row.copyLabel, "Copy address");
    assert.equal(row.copyText, "127.0.0.1:5173");
  }
});

test("a socket for any address copies localhost only when localhost is that machine", () => {
  for (const { host, machine, address, copied } of [
    { host: "localhost", machine: "local", address: "0.0.0.0", copied: "localhost:445" },
    { host: TUNNEL, machine: "local", address: "0.0.0.0", copied: "0.0.0.0:445" },
    { host: TUNNEL, machine: "peer-1", address: "0.0.0.0", copied: "0.0.0.0:445" },
    { host: "localhost", machine: "peer-1", address: "::", copied: "[::]:445" },
  ]) {
    const page = portsPage({ host, machine });
    const frame = fixture("machine-detail--ports");
    page.push({ ...frame, daemon: machine, rows: [socket(445, { address, reach: "network" })] });
    assert.equal(rowOf(page, 445).copyText, copied, `${host} ${machine} ${address}`);
  }
});

test("the search keeps matching ports", () => {
  const page = portsPage();
  const frame = fixture("machine-detail--ports");
  page.push({ ...frame, rows: [socket(5173), socket(5174), socket(8080)] });
  assert.deepEqual(valueIn(page.ports, "rows()").map((r) => r.port), ["5173", "5174", "8080"]);
  runIn(page.ports, "query = '51'");
  assert.deepEqual(valueIn(page.ports, "rows()").map((r) => r.port), ["5173", "5174"]);
  assert.match(MARKUP, /class="text-field ports-search"[^>]*x-model="query"/u, "the field is bound to the query");
});

test("a process name is text", () => {
  const page = portsPage();
  const frame = fixture("machine-detail--ports");
  page.push({ ...frame, rows: [socket(5173, { process: "<b>x</b>" })] });
  const row = rowOf(page, 5173);
  assert.equal(read(page, row, "ports-name", "x-text"), "<b>x</b>");
  assert.match(MARKUP, /class="ports-name"[^>]*x-text=/u, "the name is bound with x-text");
  assert.doesNotMatch(MARKUP, /x-html/u, "no binding writes markup");
});

test("an unknown pid shows a dash with its reason", () => {
  const page = portsPage();
  page.push(fixture("machine-detail--ports"));
  const row = rowOf(page, 8080);
  assert.equal(read(page, row, "ports-pid", "x-text"), "—");
  assert.equal(read(page, row, "ports-pid", ":title"), "it belongs to another user");
  const known = rowOf(page, 5173);
  assert.equal(read(page, known, "ports-pid", "x-text"), "4210");
  assert.equal(read(page, known, "ports-pid", ":title"), "");
});
