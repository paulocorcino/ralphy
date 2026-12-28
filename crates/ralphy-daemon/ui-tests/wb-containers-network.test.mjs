// Unit tests for the Network tab of a container and the "Open" of its ports
// (assets/ui/wb-containers-network.ts, wb-port-action.ts),, over the golden replies
// `api-containers-detail` and `api-containers-origin`. The bindings run from
// wb-containers-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, runIn, valueIn } from "./harness.mjs";
import { PANE, binding, openPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const PEER = "01ARZ3NDEKTSV4RRFFQ69G5FB1";

const published = (port, inside, ip, protocol = "tcp") => ({ private: inside, public: port, ip, protocol });

// The pane on the Network tab of `shop-db-1`, whose container publishes `ports`.
async function networkPage(t, ports, state = "running") {
  const page = await openPage(t);
  const detail = structuredClone(fixture("api-containers-detail"));
  detail.container.ports = ports ?? detail.container.ports;
  detail.container.state = state;
  page.detail = detail;
  const tab = page.nest("wbContainersOrigin", "containers-read");
  page.front();
  await page.select("shop-db-1");
  runIn(page.pane, binding(PANE, "containers-tab-network", "@click"));
  await flush();
  const rows = () => valueIn(tab, "ports()");
  const open = () => valueIn(page.pane, binding(PANE, "containers-open", "x-show"));
  return Object.assign(page, { networkTab: tab, rows, open });
}

const PORTS = [published(5353, 53, "0.0.0.0", "udp"), published(8080, 80, "0.0.0.0"), published(8080, 80, "::")];

test("Open shows only on a loopback page of the same daemon", async (t) => {
  const page = await networkPage(t, PORTS);
  const links = () => page.rows().map((p) => [p.port, p.href]);
  assert.deepEqual(links(), [[5353, ""], [8080, "http://localhost:8080"]]);
  assert.equal(page.open(), "http://localhost:8080");
  assert.equal(valueIn(page.pane, "openLabel()"), "Open :8080");

  // Through a dev tunnel or from a phone.
  page.at("abc-7257.euw.devtunnels.ms");
  assert.deepEqual(links(), [[5353, ""], [8080, ""]]);
  assert.equal(page.open(), "");

  // A container of a peer, on a loopback page: the first row of the list is this daemon.
  page.at("localhost");
  const list = structuredClone(fixture("api-containers"));
  list.daemons.unshift({ daemon: PEER, state: "on", engines: [] });
  page.pane.listed({ daemons: list.daemons });
  await flush();
  assert.deepEqual(links(), [[5353, ""], [8080, ""]]);
  assert.equal(page.open(), "");
});

test("a container that does not run has no Open, and an unknown port no row", async (t) => {
  const page = await networkPage(t, [...PORTS, published(0, 9229, "127.0.0.1")], "exited");
  assert.deepEqual(page.rows().map((p) => [p.port, p.open]), [[5353, false], [8080, false]]);
  assert.equal(page.open(), "");
});

test("each published port has Copy address, with Open beside it or not", async (t) => {
  const page = await networkPage(t, PORTS);
  const buttons = (p) =>
    ["containers-port-open", "containers-port-copy"].map((cls) => {
      const tag = PANE.split("<").find((one) => one.includes(` ${cls}"`));
      assert.ok(tag, `the markup has ${cls}`);
      return !tag.includes("x-show=") || Boolean(valueIn(withLocals(page.networkTab, { p }), binding(PANE, cls, "x-show")));
    });
  assert.deepEqual(page.rows().map((p) => [p.port, ...buttons(p)]), [[5353, false, true], [8080, true, true]]);
});

test("a port that Windows chose has a row with no Open and no Copy", async (t) => {
  const chosen = { ...published(null, 80, "127.0.0.1"), chosen_by_windows: true };
  const page = await networkPage(t, [chosen, published(8080, 90, "127.0.0.1")]);
  const [known, windows, ...others] = page.rows();
  assert.deepEqual(others, []);
  assert.equal(known.port, 8080);
  const row = withLocals(page.networkTab, { p: windows });
  assert.equal(valueIn(row, binding(PANE, "containers-port-host", "x-text")), "Windows chose the port");
  assert.deepEqual([windows.inside, windows.protocol], [80, "tcp"]);
  for (const cls of ["containers-port-open", "containers-port-copy"]) {
    assert.equal(Boolean(valueIn(row, binding(PANE, cls, "x-show"))), false, cls);
  }
  const only = await networkPage(t, [chosen]);
  assert.equal(valueIn(only.networkTab, binding(PANE, "containers-no-ports", "x-show")), false);
  assert.equal(only.open(), "");
});

test("Copy address gives the published address", async (t) => {
  const page = await networkPage(t);
  const copied = [];
  const before = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: (text) => Promise.resolve(copied.push(text)) },
  });
  t.after(() => {
    if (before) Object.defineProperty(navigator, "clipboard", before);
    else delete navigator.clipboard;
  });
  const [p, ...others] = page.rows();
  assert.deepEqual(others, [], "a port that is not published has no row");
  assert.deepEqual([p.host, p.inside, p.protocol], ["127.0.0.1:15432", 5432, "tcp"]);
  const row = withLocals(page.networkTab, { p });
  assert.equal(valueIn(row, binding(PANE, "containers-port-copy", ":title")), "Copy address");
  await valueIn(row, binding(PANE, "containers-port-copy", "@click"));
  assert.deepEqual(copied, ["127.0.0.1:15432"]);
  assert.equal(valueIn(row, binding(PANE, "containers-port-copy", ":title")), "Copied");
});

test("Network names the networks and what the container reaches on each", async (t) => {
  const page = await networkPage(t);
  assert.deepEqual(valueIn(page.networkTab, "networks()")[1], {
    name: "shop_default",
    driver: "bridge",
    address: "172.19.0.4",
    gateway: "172.19.0.1",
    aliases: "api, shop-api-1",
  });
  const reaches = valueIn(page.networkTab, "reaches()");
  assert.equal(reaches[1].title, "Reaches on shop_default");
  assert.deepEqual(reaches[1].neighbors.map((n) => n.text), ["shop-db-1 · 172.19.0.2", "shop-web-1 · 172.19.0.3"]);
});

test("a neighbor that the list does not show as running is not reached", async (t) => {
  const page = await networkPage(t);
  const { daemon, engine } = fixture("api-containers-detail");
  const all = page.origin.networks.flatMap((network) => network.neighbors.map(({ id }) => id));
  const texts = () => valueIn(page.networkTab, "reaches()").flatMap((r) => r.neighbors.map((n) => n.text));
  const reads = page.reads.length;
  // The list, where the engine of the container has these containers.
  const list = (containers, { state = "ready", more = 0 } = {}) => {
    const another = { id: "another", state: "ready", more: 0, containers: [] };
    const engines = [another, { id: engine, state, more, containers }];
    page.networkTab.listed({ fresh: false, daemons: [{ daemon, state: "on", engines }] });
  };
  const running = [...new Set(all)].map((id) => ({ id, state: "running" }));
  list(running);
  const before = texts();
  assert.ok(before.includes("shop-db-1 · 172.19.0.2") && before.includes("shop-web-1 · 172.19.0.3"));

  const [db] = page.origin.networks[1].neighbors;
  list(running.map((one) => (one.id === db.id ? { ...one, state: "exited" } : one)));
  assert.deepEqual(texts(), before.filter((text) => !text.startsWith("shop-db-1")));
  list(running.filter(({ id }) => id === db.id));
  assert.deepEqual(texts(), ["shop-db-1 · 172.20.0.3", "shop-db-1 · 172.19.0.2"]);
  list([]);
  assert.deepEqual(valueIn(page.networkTab, "reaches()"), [], "a network with no neighbor has no list");
  list([], { state: "not-reachable" });
  assert.deepEqual(texts(), before, "an engine that is away says nothing");
  list([], { more: 1 });
  assert.deepEqual(texts(), before, "the list names only a part of the containers");
  assert.equal(page.reads.length, reads, "the engine is not read again");
});
