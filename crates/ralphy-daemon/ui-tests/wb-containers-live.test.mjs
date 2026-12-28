// Unit tests for the live part of the Containers tab (assets/ui/wb-containers.ts): the
// `containers` channel, the load of the rows and of the host header. The bindings run from
// wb-containers.part.html; the frames are the goldens `containers-dirty` and `containers-load`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, partMarkup, runIn, swapFetch, valueIn } from "./harness.mjs";
import { channelsOf, closeChannel, flush, pageSockets, pushFrame } from "./wb-daemon-fixture.mjs";

const MARKUP = partMarkup("wb-containers.part.html");
const HIDDEN_CLOSE_MS = 30000;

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

const reply = (body, status = 200) => ({ ok: status === 200, status, json: () => Promise.resolve(body) });

// The tab in front on a page with a fake socket. Each read waits in `reads` until `answer`.
async function livePage(t, { environment = "Windows 11", pageIs = "visible" } = {}) {
  const sockets = pageSockets();
  const reads = [];
  swapFetch(t, (url) => {
    // The page reads other routes too.
    if (!String(url).startsWith("/api/containers")) return Promise.resolve(reply({}, 404));
    // The counts are a read of their own, which these tests do not count.
    if (String(url).endsWith("kind=counts")) return Promise.resolve(reply(fixture("api-containers--counts")));
    return new Promise((resolve) => {
      reads.push(resolve);
    });
  });
  // A read that no test answered must not wait for the page's deadline.
  t.after(() => reads.forEach((resolve) => resolve(reply(fixture("api-containers")))));
  const loaded = loadComponent("wbContainers", { window: fakeWindow() });
  const { scope: tab, shell, window, document } = loaded;
  window.WBDaemon = sockets.d;
  document.visibilityState = pageIs;
  shell.$store.projects.fleetThis = { environment, os: "windows", daemon_name: "pc" };
  // Run the `x-effect` of the tab with `active` in front.
  const front = (active) => {
    shell.$store.tabs.active = active;
    sockets.withFakes(() => runIn(tab, binding("containers-tab", "x-effect")));
  };
  const visibility = (state) => {
    document.visibilityState = state;
    sockets.withFakes(() => runIn(tab, binding("containers-tab", "@visibilitychange.document")));
  };
  const answer = async () => {
    reads.at(-1)(reply(fixture("api-containers")));
    await flush();
  };
  front("containers");
  const ws = sockets.sockets[0];
  // The read of the tab, then the one of the channel that opens.
  if (pageIs === "visible") {
    await answer();
    sockets.open(ws);
    await answer();
  }
  const send = (verb, name) => sockets.withFakes(() => sockets.push(ws, "containers", verb, fixture(name)));
  return { ...sockets, tab, shell, ws, reads, front, visibility, answer, send };
}

const host = (page) => valueIn(page.tab, "hosts()")[0];
const rows = (page) => host(page).engines.flatMap((e) => e.groups.flatMap((g) => g.rows));
const cells = (page, name) => {
  const c = rows(page).find((row) => row.name === name);
  const scope = withLocals(page.tab, { c });
  return [
    valueIn(scope, binding("container-cpu-value", "x-text")),
    Boolean(valueIn(scope, binding("container-cpu-spark", "x-show"))),
    valueIn(scope, binding("container-memory", "x-text")),
  ];
};
const closes = (page) => page.ws.sent.filter((f) => f.verb === "channel.close").map((f) => f.payload.channel);
const lastRetry = (page, ms) => page.timers.filter((timer) => timer.ms === ms).at(-1);

test("the tab opens one containers channel and closes it when it hides", async (t) => {
  const page = await livePage(t);
  const [first, ...others] = channelsOf(page.ws, "containers");
  assert.equal(others.length, 0);
  const open = page.ws.sent.find((f) => f.payload.channel === first);
  assert.equal(open.payload.level, "list");
  assert.equal(valueIn(page.tab, binding("containers-live", "x-show")), true);
  assert.equal(valueIn(page.tab, binding("containers-live-text", "x-text")), "Live · 1 host");
  page.front("consoles");
  assert.deepEqual(closes(page), [first]);
  assert.equal(valueIn(page.tab, binding("containers-live", "x-show")), false);

  page.front("containers");
  const second = channelsOf(page.ws, "containers").at(-1);
  await page.answer();
  await page.answer();
  // A page hidden for a moment keeps its channel.
  page.visibility("hidden");
  page.visibility("visible");
  page.withFakes(() => lastRetry(page, HIDDEN_CLOSE_MS).fn());
  assert.deepEqual(closes(page), [first]);
  page.visibility("hidden");
  assert.deepEqual(closes(page), [first]);
  page.withFakes(() => lastRetry(page, HIDDEN_CLOSE_MS).fn());
  assert.deepEqual(closes(page), [first, second]);
  const before = page.reads.length;
  page.visibility("visible");
  assert.equal(channelsOf(page.ws, "containers").length, 3);
  assert.equal(page.reads.length, before + 1, "what changed while it was closed is read");
});

test("a dirty frame reads the list again", async (t) => {
  const page = await livePage(t);
  const { key } = host(page).engines[1];
  runIn(page.tab, `toggle('${key}')`);
  const before = page.reads.length;
  page.send("containers.dirty", "containers-dirty");
  assert.equal(page.reads.length, before + 1);
  page.send("containers.dirty", "containers-dirty");
  page.send("containers.dirty", "containers-dirty");
  assert.equal(page.reads.length, before + 1, "one read at a time");
  await page.answer();
  assert.equal(page.reads.length, before + 2, "the frames that came during the read make one more");
  await page.answer();
  assert.equal(page.reads.length, before + 2);
  assert.equal(valueIn(page.tab, `opened('${key}')`), false, "the fold is kept");
});

test("a row shows the CPU and memory of the last frame", async (t) => {
  const page = await livePage(t);
  assert.deepEqual(cells(page, "shop-db-1"), ["—", false, "—"]);
  page.send("containers.load", "containers-load");
  assert.deepEqual(cells(page, "shop-db-1"), ["150.0 %", true, "64 MB"]);
  assert.deepEqual(cells(page, "scratch"), ["—", false, "—"]);
  const next = fixture("containers-load");
  next.engines[0].containers = [{ ...next.engines[0].containers[1], cpu: 3.21, memory: 1288490189 }];
  page.withFakes(() => pushFrame(page.ws, "containers", "containers.load", next));
  assert.deepEqual(cells(page, "shop-db-1"), ["3.2 %", true, "1.2 GB"]);
});

test("the host header shows the load of the machine, not a sum", async (t) => {
  const page = await livePage(t);
  const load = (h) => valueIn(withLocals(page.tab, { h }), binding("containers-host-load", "x-text"));
  assert.equal(load(host(page)), "");
  page.shell.$store.machine.take(fixture("machine-meter"));
  page.send("containers.load", "containers-load");
  assert.equal(load(host(page)), "CPU 37 % · Mem 6.0/16.0 GB");
});

test("a WSL host says its load is the virtual machine's", async (t) => {
  for (const [environment, wanted] of [
    ["WSL Ubuntu", "WSL virtual machine"],
    ["Windows 11", ""],
  ]) {
    const page = await livePage(t, { environment });
    page.shell.$store.machine.take(fixture("machine-meter"));
    const h = withLocals(page.tab, { h: host(page) });
    assert.equal(valueIn(h, binding("containers-host-load", ":title")), wanted, environment);
  }
});

test("each open of the channel reads the list", async (t) => {
  const page = await livePage(t);
  assert.equal(page.reads.length, 2, "the first open too");
  const [first] = channelsOf(page.ws, "containers");
  closeChannel(page, page.ws, first, "overflow");
  assert.equal(valueIn(page.tab, binding("containers-live", "x-show")), false);
  assert.equal(page.reads.length, 2);
  page.withFakes(() => lastRetry(page, 3000).fn());
  assert.equal(channelsOf(page.ws, "containers").length, 2);
  assert.equal(page.reads.length, 3);
});

test("a page that loads hidden reads the engines when it shows", async (t) => {
  const page = await livePage(t, { pageIs: "hidden" });
  assert.equal(page.reads.length, 0);
  page.visibility("visible");
  assert.equal(page.reads.length, 1);
});

test("Refresh spins only for a read that the user asked for", async (t) => {
  const page = await livePage(t);
  const spins = () => [
    valueIn(page.tab, binding("side-refresh", ":class")).spinning,
    valueIn(page.tab, binding("side-refresh", ":disabled")),
  ];
  const before = page.reads.length;
  page.send("containers.dirty", "containers-dirty");
  assert.equal(page.reads.length, before + 1, "an automatic read runs");
  assert.deepEqual(spins(), [false, false]);
  runIn(page.tab, binding("side-refresh", "@click"));
  assert.deepEqual(spins(), [true, true]);
  await page.answer();
  assert.deepEqual(spins(), [true, true], "the read of the user is the next one");
  await page.answer();
  assert.deepEqual(spins(), [false, false]);
});
