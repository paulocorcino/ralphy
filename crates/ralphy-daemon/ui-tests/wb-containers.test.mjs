// Unit tests for the Containers tab (assets/ui/wb-containers.ts and wb-containers-view.ts), over
// the golden replies `api-containers` and
// `containers.enable`; the bindings run from wb-containers.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, partMarkup, runIn, swapFetch, valueIn } from "./harness.mjs";
import { hostsView } from "../assets/ui/wb-containers-view.ts";
import { fullTime } from "../assets/ui/wb-time.ts";
import { union } from "./wb-containers-page.mjs";

const MARKUP = partMarkup("wb-containers.part.html");

// The value of `attr` on the first tag of the part whose class list has `cls`.
function binding(cls, attr) {
  const tag = MARKUP.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// A scope that adds the `x-for` names of a row to another scope.
const withLocals = (scope, locals) =>
  new Proxy(locals, {
    get: (own, k) => (k in own ? own[k] : scope[k]),
    has: (own, k) => k in own || k in scope,
  });

// The tab with a daemon that answers the route with `reply`.
async function tabWith(t, reply = fixture("api-containers"), status = 200) {
  const sent = [];
  swapFetch(t, (url) => {
    if (!String(url).startsWith("/api/containers")) {
      return Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve({}) });
    }
    sent.push(String(url));
    return Promise.resolve({ ok: status === 200, status, json: () => Promise.resolve(reply) });
  });
  const loaded = loadComponent("wbContainers", { window: fakeWindow() });
  loaded.shell.$store.projects.fleetThis = { environment: "Windows 11", os: "windows", daemon_name: "pc" };
  await loaded.scope.load();
  return { ...loaded, tab: loaded.scope, sent };
}

const names = (tab) =>
  valueIn(tab, "hosts()").flatMap((h) => h.engines.flatMap((e) => e.groups.flatMap((g) => g.rows.map((c) => c.name))));

const withEngines = (...engines) => ({ daemons: [{ daemon: null, state: "on", engines }] });

test("a folded engine stays folded when the order of the engines changes", () => {
  const row = fixture("api-containers").daemons[0];
  const keys = (engines) =>
    hostsView([{ ...row, engines }], "all", "", { groups: [], loads: {}, heard: {}, now: 0 })[0].engines.map((e) => e.key);
  const [remote, docker, podman, failed] = row.engines;
  const other = { ...failed, state: "not-reachable", reason: "timed-out" };
  assert.deepEqual(keys([remote, docker, podman, failed, other]), [
    `${row.daemon}/docker-linux tcp://10.0.0.7:2375`,
    `${row.daemon}/${docker.id}`,
    `${row.daemon}/${podman.id}`,
    `${row.daemon}/wsl-containers `,
    `${row.daemon}/wsl-containers  2`,
  ]);
  assert.deepEqual(keys([podman, docker]), [`${row.daemon}/${podman.id}`, `${row.daemon}/${docker.id}`]);
});

test("containers group by host, engine and compose project", async (t) => {
  const { tab, sent } = await tabWith(t);
  assert.deepEqual(sent, ["/api/containers"]);
  assert.match(MARKUP, /x-for="h in hosts\(\)"/u);
  const [host, ...others] = valueIn(tab, "hosts()");
  assert.equal(others.length, 0);
  assert.equal(valueIn(withLocals(tab, { h: host }), binding("env-os", "x-text")), "Windows 11");
  assert.equal(host.running, "2 running");
  assert.deepEqual(
    host.engines.map((e) => [e.name, e.system]),
    [["Docker", "Linux"], ["WSL containers", "Linux"], ["Podman", "Linux"], ["WSL containers", "Linux"]],
  );
  const shop = host.engines[1];
  assert.equal(shop.facts, "1 running · 12 CPUs · 15.6 GB");
  assert.deepEqual(
    shop.groups.map((g) => [g.name, g.compose, g.count, g.rows.map((c) => c.name)]),
    [["shop", true, "1 / 1 running", ["shop-db-1"]], ["Single containers", false, "1", ["scratch"]]],
  );
  assert.equal(shop.groups[0].rows[0].ports, "15432→5432, 9000/udp");
  runIn(withLocals(tab, { g: shop.groups[0] }), binding("container-group", "@click"));
  assert.equal(valueIn(withLocals(tab, { g: shop.groups[0] }), binding("container-group", ":aria-expanded")), false);
});

test("the versions of an engine show behind its info button", async (t) => {
  const { tab } = await tabWith(t);
  const reply = fixture("api-containers");
  reply.daemons[0].engines[1].program_version = "3.0.5.0";
  tab.daemons = reply.daemons;
  const [host] = valueIn(tab, "hosts()");
  assert.deepEqual(
    host.engines.map((e) => e.versions),
    ["", "Docker engine 25.0.3 · wslc 3.0.5.0", "Podman 3.4.4", ""],
  );
  const shown = (e) => Boolean(valueIn(withLocals(tab, { e }), binding("container-versions", "x-show")));
  assert.deepEqual(host.engines.map(shown), [false, false, false, false]);
  for (const e of host.engines) runIn(withLocals(tab, { e }), binding("container-engine-info", "@click"));
  assert.deepEqual(host.engines.map(shown), [false, true, true, false]);
});

test("an engine that cannot be read says why", async (t) => {
  const [docker] = fixture("api-containers").daemons[0].engines;
  const cases = [
    [{ state: "no-access", reason: undefined }, "No access: this account may not use the engine."],
    [{ state: "stopped", reason: undefined }, "The engine is stopped."],
    [{ state: "socket-off", reason: undefined }, "Podman socket is off."],
    [{ state: "not-installed", reason: undefined, endpoint: undefined }, "Not installed."],
    [{ state: "not-installed", reason: undefined }, "Not installed: tcp://10.0.0.7:2375."],
    [{ state: "not-reachable", reason: "timed-out" }, "The engine did not answer in time."],
    [{ state: "not-reachable", reason: "refused" }, "The engine refused the request."],
    [{ state: "not-reachable", reason: "bad-answer" }, "The engine sent an answer that cannot be read."],
    [{ state: "not-reachable", reason: "no-connection" }, "Could not connect to the engine."],
    [
      { state: "not-reachable", reason: "no-connection", code: "WSLC_E_SESSION_NOT_FOUND" },
      "Could not connect to the engine (WSLC_E_SESSION_NOT_FOUND).",
    ],
    [{ reason: "not-on-this-machine" }, "Not supported: tcp://10.0.0.7:2375 is not a local socket or pipe."],
    [{ reason: "not-on-this-system" }, "Not supported: tcp://10.0.0.7:2375 does not work on this system."],
    [{ state: "ready", reason: undefined }, "No containers."],
  ];
  for (const [fields, wanted] of cases) {
    const { tab } = await tabWith(t, withEngines({ ...docker, ...fields }));
    const e = valueIn(tab, "hosts()")[0].engines[0];
    assert.equal(valueIn(withLocals(tab, { e }), binding("engine-reason", "x-text")), wanted);
  }
});

test("Running and the text filter narrow the list", async (t) => {
  const { tab } = await tabWith(t);
  assert.equal(valueIn(tab, "runningLabel()"), "Running 2");
  assert.equal(valueIn(tab, "allLabel()"), "All 3");
  assert.deepEqual(names(tab), ["shop-db-1", "scratch", "cache"]);
  runIn(tab, "setFilter('running')");
  assert.deepEqual(names(tab), ["shop-db-1", "cache"]);
  runIn(tab, "setFilter('all')");
  // By name, image, published port and compose project.
  for (const [query, wanted] of [
    ["SCRA", ["scratch"]],
    ["redis", ["cache"]],
    ["15432", ["shop-db-1"]],
    ["shop", ["shop-db-1"]],
  ]) {
    runIn(tab, `query = '${query}'`);
    assert.deepEqual(names(tab), wanted, query);
  }
  assert.match(MARKUP, /class="text-field containers-search"[^>]*x-model="query"/u, "the field is bound to the query");
});

test("an exited container shows its code and its time", async (t) => {
  const { tab } = await tabWith(t);
  const c = valueIn(tab, "hosts()")[0].engines[1].groups[1].rows[0];
  const row = withLocals(tab, { c });
  assert.equal(valueIn(row, binding("container-status", "x-text")), "Exited (1) · 2 days ago");
  assert.equal(valueIn(row, binding("container-status", ":class")), "failed");
  assert.equal(valueIn(row, binding("container-dot", ":class")), "failed");
  assert.equal(
    valueIn(row, binding("container-status", ":title")),
    `Exited (1) 2 days ago\nCreated ${fullTime(1797721000 * 1000)}`,
  );
});

test("a view that is off says where to turn it on", async (t) => {
  const off = { daemons: [{ daemon: null, state: "off", engines: [] }] };
  const page = await tabWith(t, off);
  const { tab, window } = page;
  assert.equal(valueIn(tab, binding("containers-off", "x-show")), true);
  assert.equal(valueIn(tab, "listShown()"), false);
  const rail = loadComponent("wbContainersRail", { from: { state: page.shell, window, document: page.document } }).scope;
  runIn(rail, "take({ on: false })");
  assert.equal(valueIn(rail, "title()"), "Containers: turned off in Settings");
  runIn(tab, binding("containers-open-setting", "@click"));
  assert.deepEqual(
    window.events.filter((e) => e.type.startsWith("workbench:settings")).map((e) => [e.type, e.detail]),
    [["workbench:settings-section", { section: "containers" }], ["workbench:settings-open", null]],
  );
});

test("an engine that is not ready shows no container", () => {
  const engines = fixture("api-containers").daemons.flatMap((daemon) => daemon.engines);
  const [ready, other] = [true, false].map((is) => engines.filter((e) => (e.state === "ready") === is));
  assert.ok(ready.length > 0 && ready.every((e) => e.id && e.containers.length > 0));
  assert.ok(other.length > 0 && other.every((e) => e.id === null && e.containers.length === 0));
});

test("the containers switch answers what the daemon keeps", () => {
  assert.deepEqual(fixture("containers.enable"), { status: "ok", enabled: false });
});

test("a daemon with no engine says that none was found", async (t) => {
  const { tab } = await tabWith(t, withEngines());
  assert.equal(valueIn(tab, binding("containers-note", "x-text")), "No container engine was found.");
});

test("a read that the daemon answers with an error says so", async (t) => {
  const { tab } = await tabWith(t, "the containers of this machine could not be read", 500);
  assert.equal(valueIn(tab, binding("containers-note", "x-text")), "Could not read the containers.");
});

test("Refresh asks the daemon to search again", async (t) => {
  const { tab, sent } = await tabWith(t);
  await runIn(tab, `return ${binding("side-refresh", "@click")}`);
  assert.deepEqual(sent, ["/api/containers", "/api/containers?fresh=1"]);
});

test("each word the daemon sends has its own name or text", () => {
  const words = fixture("api-containers--words");
  const [sample] = fixture("api-containers").daemons[0].engines;
  const view = (fields) => {
    const engine = { ...sample, reason: undefined, endpoint: undefined, ...fields };
    return hostsView(withEngines(engine).daemons, "all", "", { groups: [], loads: {}, heard: {}, now: 0 })[0].engines[0];
  };
  const kinds = {
    "docker-linux": "Docker Linux",
    "docker-windows": "Docker Windows",
    podman: "Podman Linux",
    "wsl-containers": "WSL containers Linux",
  };
  const states = {
    ready: "No containers.",
    "no-access": "No access: this account may not use the engine.",
    stopped: "The engine is stopped.",
    "socket-off": "Podman socket is off.",
    "not-installed": "Not installed.",
    "not-reachable": "Could not connect to the engine.",
    "not-supported": "Not supported: this address is not a local socket or pipe.",
  };
  const reasons = {
    "timed-out": ["not-reachable", "The engine did not answer in time."],
    refused: ["not-reachable", "The engine refused the request."],
    "bad-answer": ["not-reachable", "The engine sent an answer that cannot be read."],
    "no-connection": ["not-reachable", "Could not connect to the engine."],
    "not-on-this-machine": ["not-supported", states["not-supported"]],
    "not-on-this-system": ["not-supported", "Not supported: this address does not work on this system."],
  };
  for (const [type, table, sent] of [
    ["EngineKind", kinds, words.kinds],
    ["EngineState", states, words.states],
    ["EngineReason", reasons, words.reasons],
  ]) {
    assert.deepEqual(Object.keys(table).toSorted(), sent.toSorted(), type);
    assert.deepEqual(union(type).toSorted(), sent.toSorted(), type);
  }
  for (const [kind, wanted] of Object.entries(kinds)) {
    const { name, system } = view({ kind });
    assert.equal(`${name} ${system}`, wanted, kind);
  }
  for (const [state, wanted] of Object.entries(states)) {
    assert.equal(view({ state, containers: [] }).reason, wanted, state);
  }
  for (const [reason, [state, wanted]] of Object.entries(reasons)) {
    assert.equal(view({ state, reason }).reason, wanted, reason);
  }
});
