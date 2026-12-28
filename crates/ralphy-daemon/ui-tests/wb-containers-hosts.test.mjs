// Unit tests for the hosts of the Containers tab (assets/ui/wb-containers-hosts.ts): the list
// that joins this daemon and its peers, over the golden reply `api-containers--fleet`. The
// bindings run from wb-containers.part.html and wb-containers-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, runIn, valueIn } from "./harness.mjs";
import { LIST, PANE, binding, listen, openPage, withLocals } from "./wb-containers-page.mjs";
import { flush, pageSockets } from "./wb-daemon-fixture.mjs";

const [HERE, WSL, SILENT, OLD, NEWER, REFUSING] = fixture("api-containers--fleet").daemons.map((row) => row.daemon);
const MINUTE = 60000;

const fleet = () => structuredClone(fixture("api-containers--fleet"));

const peer = (daemon_id, environment, os = "linux") =>
  ({ daemon_id, environment, os, name: environment, state: "reachable", diagnosis: "" });

// The page over `list`, with the peers of the fleet in the Projects sidebar.
async function pageWith(t, list, peers = [peer(WSL, "WSL: Ubuntu"), peer(SILENT, "notebook"), peer(OLD, "old")]) {
  const page = await openPage(t);
  page.shell.state.$store.projects.fleetPeers = peers;
  page.list = list;
  await page.tab.load();
  await flush();
  return page;
}

const hosts = (page) => valueIn(page.tab, "hosts()");
const hostOf = (page, daemon) => hosts(page).find((h) => h.key === daemon);
const text = (page, h, cls) => valueIn(withLocals(page.tab, { h }), binding(LIST, cls, "x-text"));

// The row `name` of the host `daemon`, as the markup names it.
function rowOf(page, daemon, name) {
  const h = hostOf(page, daemon);
  for (const e of h.engines) {
    const c = e.groups.flatMap((g) => g.rows).find((row) => row.name === name);
    if (c) return withLocals(page.tab, { h, e, c });
  }
  return assert.fail(`${daemon} has no row ${name}`);
}

async function click(page, daemon, name) {
  runIn(rowOf(page, daemon, name), binding(LIST, "container-row", "@click"));
  await flush();
}

test("a host with no answer shows the age of its last list", async (t) => {
  let now = 1_800_000_000_000;
  t.mock.method(Date, "now", () => now);
  const answered = fleet();
  answered.daemons[2] = { ...answered.daemons[1], daemon: SILENT, also_here: undefined };
  const page = await pageWith(t, answered);
  let tick = null;
  page.window.setInterval = (run) => {
    tick = run;
    return 1;
  };
  const sockets = pageSockets();
  page.window.WBDaemon = sockets.d;
  sockets.withFakes(() => runIn(page.tab, "hold()"));
  now += 4 * MINUTE;
  page.list = fleet();
  await page.tab.load();
  await flush();

  const h = hostOf(page, SILENT);
  assert.equal(text(page, h, "containers-host-last"), "Last list 4m ago");
  assert.equal(text(page, h, "containers-host-note"), "No answer: the list of this host is not shown.");
  assert.equal(text(page, h, "containers-count"), "");
  assert.equal(valueIn(withLocals(page.tab, { h }), binding(LIST, "containers-host-load", "x-text")), "");
  assert.deepEqual(h.engines, []);
  now += MINUTE;
  tick();
  assert.equal(hostOf(page, SILENT).last, "Last list 5m ago", "the age grows with no new read");

  // The page has no list of this host, and no other host has an engine.
  page.list = { daemons: [{ daemon: HERE, state: "on", engines: [] }, { daemon: OLD, state: "no-answer", engines: [] }] };
  await page.tab.load();
  await flush();
  assert.equal(hostOf(page, OLD).last, "");
  assert.equal(valueIn(page.tab, "note()"), "", "a silent host has not said that it has no engine");
});

test("an engine shown elsewhere says where", async (t) => {
  const page = await pageWith(t, fleet());
  const h = hostOf(page, WSL);
  assert.match(LIST, /x-for="line in h\.elsewhere"/u);
  assert.deepEqual(h.elsewhere, ["WSL containers Linux is shown under Windows 11."]);
  assert.deepEqual(hostOf(page, HERE).elsewhere, []);
});

test("each action names the daemon of its container", async (t) => {
  const list = fleet();
  const [engine] = list.daemons[1].engines;
  engine.shell = { state: "ready" };
  const [{ id }] = engine.containers;
  const page = await pageWith(t, list);
  const sockets = pageSockets();
  page.window.WBDaemon = sockets.d;
  const logs = loadComponent("wbContainersLogs", { from: page.shell }).scope;
  listen(page.window, PANE.split("containers-logs-host")[1], logs);
  sockets.withFakes(() => runIn(page.tab, "hold()"));
  const [ws] = sockets.sockets;
  sockets.open(ws);
  const sample = fixture("api-containers-detail");
  page.detail = { ...sample, daemon: WSL, engine: engine.id, id };
  await click(page, WSL, "cache");
  assert.equal(page.sent.at(-1), `/api/containers/detail?daemon=${WSL}&engine=${engine.id}&id=${id}`);

  const sent = [];
  const observe = page.window.WBDaemon.observe;
  page.window.WBDaemon.observe = (verb, payload) => {
    sent.push(payload.daemon);
    return Promise.resolve({ status: "ok" });
  };
  await runIn(page.pane, "return operate('stop')");
  page.window.WBDaemon.observe = observe;
  assert.deepEqual(sent, [WSL], "the operation");

  const opened = [];
  page.window.WBConsole.openShell = (target) => opened.push(target.daemon);
  globalThis.WBConsole = page.window.WBConsole;
  t.after(() => delete globalThis.WBConsole);
  runIn(page.pane, binding(PANE, "containers-shell", "@click"));
  assert.deepEqual(opened, [WSL], "the shell");

  // "View logs", after a container that ended with an error, and "More detail" of a failed read.
  page.detail = { ...page.detail, state: "not-read", failure: { state: "stopped", engine_text: "boom" } };
  await page.tab.load();
  await flush();
  assert.equal(page.pane.noticeText, "boom", "More detail");
  sockets.withFakes(() => runIn(page.pane, binding(PANE, "containers-view-logs", "@click")));
  const opens = ws.sent.filter((f) => f.verb === "channel.open" && f.payload.level === "logs");
  assert.deepEqual(opens.map((f) => [f.payload.daemon, f.payload.id]), [[WSL, id]], "the log");
});

test("one container name on two hosts is two rows", async (t) => {
  const list = fleet();
  // Two computers can have engines and containers with the same IDs.
  list.daemons = [list.daemons[0], { ...structuredClone(list.daemons[0]), daemon: WSL }];
  const page = await pageWith(t, list);
  const sockets = pageSockets();
  page.window.WBDaemon = sockets.d;
  const logs = loadComponent("wbContainersLogs", { from: page.shell }).scope;
  listen(page.window, PANE.split("containers-logs-host")[1], logs);
  sockets.withFakes(() => runIn(page.tab, "hold()"));
  const [ws] = sockets.sockets;
  sockets.open(ws);
  const selected = () =>
    [HERE, WSL].map((daemon) => valueIn(rowOf(page, daemon, "shop-db-1"), binding(LIST, "container-row", ":class")));

  await click(page, HERE, "shop-db-1");
  sockets.withFakes(() => runIn(page.pane, binding(PANE, "containers-tab-logs", "@click")));
  assert.deepEqual(selected(), ["selected", ""]);
  sockets.withFakes(() => runIn(rowOf(page, WSL, "shop-db-1"), binding(LIST, "container-row", "@click")));
  await flush();
  assert.deepEqual(selected(), ["", "selected"]);
  const opens = ws.sent.filter((f) => f.verb === "channel.open" && f.payload.level === "logs");
  assert.equal(opens.length, 2, "the log follows the other host");

  const [first, second] = hosts(page).map((h) => h.engines[0]);
  assert.notEqual(first.key, second.key);
  runIn(page.tab, `toggle(${JSON.stringify(first.key)})`);
  assert.deepEqual([first, second].map((e) => valueIn(page.tab, `opened(${JSON.stringify(e.key)})`)), [false, true]);
});

test("a peer that answered without a list says what to do", async (t) => {
  const page = await pageWith(t, fleet());
  const notes = [NEWER, REFUSING].map((daemon) => text(page, hostOf(page, daemon), "containers-host-note"));
  assert.deepEqual(notes, [
    "Its Ralphy is newer. Update the computer that serves this page.",
    "This host refused the token.",
  ]);
  const h = hostOf(page, OLD);
  assert.equal(text(page, h, "containers-host-note"), "Update Ralphy on this computer.");
  assert.equal(h.running, "");
  assert.equal(h.last, "");
});

test("the hosts follow the order of the Projects sidebar", async (t) => {
  const peers = [peer(WSL, "zeta"), peer(SILENT, "alpha"), peer(OLD, "mid")];
  const page = await pageWith(t, fleet(), peers);
  assert.deepEqual(hosts(page).map((h) => h.key), [HERE, SILENT, OLD, WSL, NEWER, REFUSING]);
  assert.equal(hostOf(page, HERE).group.local, true);
  assert.equal(hostOf(page, SILENT).group.environment, "alpha");
});

test("two hosts of one environment show the names of their daemons", async (t) => {
  const peers = [{ ...peer(WSL, "Windows 11", "windows"), name: "lab" }, peer(SILENT, "notebook"), peer(OLD, "old")];
  const page = await pageWith(t, fleet(), peers);
  assert.equal(text(page, hostOf(page, WSL), "env-daemon"), "lab");
  assert.equal(text(page, hostOf(page, SILENT), "env-daemon"), "");
});

test("a host with no engine says so beside hosts that have one", async (t) => {
  const list = fleet();
  list.daemons = [list.daemons[0], { daemon: WSL, state: "on", engines: [] }];
  const page = await pageWith(t, list);
  assert.equal(hostOf(page, WSL).note, "No container engine was found.");
  assert.equal(hostOf(page, HERE).note, "");
  assert.equal(valueIn(page.tab, "note()"), "");
});

test("the switch of this daemon reads the list again while a peer is on", async (t) => {
  const list = fleet();
  list.daemons[0] = { daemon: HERE, state: "off", engines: [] };
  const page = await pageWith(t, list);
  runIn(page.tab, "here = true");
  page.list = fleet();
  runIn(page.tab, "take({ on: true })");
  await flush();
  assert.equal(hostOf(page, HERE).engines.length, 1);
});

test("an operation with an unknown result is not shown as a failure", async (t) => {
  const page = await pageWith(t, fleet());
  await click(page, HERE, "shop-db-1");
  const cause = "the result is unknown, because WSL did not answer";
  const failure = { domain: "daemon", code: "containers-result-unknown", text: { cause, remedy: "It may still do it." } };
  page.command = () => ({ status: "error", failure });
  const reads = page.sent.length;
  await runIn(page.pane, "return operate('stop')");
  await flush();
  assert.equal(
    valueIn(page.pane, binding(PANE, "containers-detail-error", "x-text")),
    "The result is unknown, because WSL did not answer. It may still do it.",
  );
  assert.equal(page.sent.length, reads + 1, "the container is read again");
});
