// Unit tests for the Origin tab of a container (assets/ui/wb-containers-origin.ts) and for Show
// values (wb-containers-reveal.ts), over the golden replies `api-containers-origin`,
// `api-containers-origin--rebuilt` and `engine.container.reveal`. The bindings run from
// wb-containers-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, runIn, valueIn } from "./harness.mjs";
import { PANE, binding, openPage, withLocals } from "./wb-containers-page.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

const HERE = fixture("api-containers").daemons[0].daemon;

// The pane on the Origin tab of `shop-db-1`, with the tabs that the editor was asked to open.
async function originPage(t, origin = "api-containers-origin") {
  const page = await openPage(t);
  page.origin = fixture(origin);
  const tab = page.nest("wbContainersOrigin", "containers-read");
  const opened = [];
  page.shell.state.$store.tabs.openTab = (open) => opened.push(open);
  page.front();
  await page.select("shop-db-1");
  assert.deepEqual(page.reads, [], "Overview reads no origin");
  runIn(page.pane, binding(PANE, "containers-tab-origin", "@click"));
  await flush();
  const shown = (cls) => Boolean(valueIn(tab, binding(PANE, cls, "x-show")));
  return Object.assign(page, { originTab: tab, opened, shown });
}

test("Origin opens the compose file of a project", async (t) => {
  const page = await originPage(t);
  const { daemon, engine, id } = fixture("api-containers-detail");
  assert.deepEqual(page.reads, [`/api/containers/origin?daemon=${daemon}&engine=${engine}&id=${id}`]);
  assert.equal(page.shown("containers-compose"), true);
  assert.equal(page.shown("containers-no-source"), false);
  assert.equal(page.shown("containers-rebuilt"), false);
  assert.deepEqual(valueIn(page.originTab, "composeRows()"), [
    { label: "Project", text: "shop" },
    { label: "File", text: "acme/shop · deploy/compose.yaml" },
    { label: "Service", text: "api" },
    { label: "Build", text: "api/Dockerfile" },
  ]);
  runIn(page.originTab, binding(PANE, "containers-open-compose", "@click"));
  runIn(page.originTab, binding(PANE, "containers-open-dockerfile", "@click"));
  assert.deepEqual(page.opened, [
    { project: "acme/shop", path: "deploy/compose.yaml", title: "compose.yaml", ftype: "code" },
    { project: "acme/shop", path: "api/Dockerfile", title: "Dockerfile", ftype: "code" },
  ]);

  // A file of a peer is a file of a project of that peer.
  const peer = "01ARZ3NDEKTSV4RRFFQ69G5FB1";
  page.originTab.follow({ view: "origin", detail: null, local: false, target: { daemon: peer, engine, id } });
  await flush();
  runIn(page.originTab, binding(PANE, "containers-open-compose", "@click"));
  assert.equal(page.opened.at(-1).project, `${peer}/acme/shop`);
  assert.ok(page.reads.at(-1).includes(`daemon=${peer}&`), "the read names the peer");
});

test("a container with no source shows what was rebuilt", async (t) => {
  const page = await originPage(t, "api-containers-origin--rebuilt");
  const golden = fixture("api-containers-origin--rebuilt");
  assert.equal(page.shown("containers-no-source"), true);
  assert.equal(page.shown("containers-rebuilt"), true);
  assert.equal(valueIn(page.originTab, "composeFile()"), "");
  assert.equal(valueIn(page.originTab, "dockerfile()"), "");
  const rows = valueIn(page.originTab, "rebuilt()");
  assert.deepEqual(rows.map(({ text, lost }) => ({ text, lost })), golden.rebuilt.lines);
  const marked = rows.filter((l) => valueIn(withLocals(page.originTab, { l }), "l.lost"));
  assert.deepEqual(marked.map((l) => l.text), ["# Earlier build stages are not kept in an image.", "COPY package.json ./"]);
  assert.equal(valueIn(page.originTab, "run()"), golden.run);
  const shell = () => valueIn(page.originTab, binding(PANE, "containers-run-shell", "x-text"));
  for (const [name, text] of [["powershell", "For PowerShell"], ["posix", "For a POSIX shell"], [undefined, ""]]) {
    page.originTab.take({ ...golden, run_shell: name });
    assert.equal(shell(), text);
  }
  assert.equal(valueIn(page.originTab, "imageFacts()"), "200 MB · 11 layers");
  assert.deepEqual(valueIn(page.originTab, "changes()").map((c) => [c.kind, c.path]), [
    ["Changed", "/srv/settings.json"],
    ["Added", "/srv/out/report.pdf"],
    ["Deleted", "/srv-old"],
  ]);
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
  await valueIn(page.originTab, binding(PANE, "containers-copy-run", "@click"));
  assert.deepEqual(copied, [golden.run]);
});

const VALUE = "postgres://sa:forbidden=env@db/shop";

// The pane with a container whose environment the reveal golden has, and the verbs it sent.
async function revealPage(t, answer = () => fixture("engine.container.reveal")) {
  const page = await openPage(t);
  const detail = structuredClone(fixture("api-containers-detail"));
  detail.container.environment = [{ name: "DATABASE_URL", value: { masked: true } }];
  detail.container.mounts = [{ kind: "bind", name: null, source: { masked: true }, destination: "/app/src", read_only: true }];
  page.detail = detail;
  page.asked = [];
  page.command = (body) => {
    page.asked.push(body);
    return answer(body);
  };
  page.value = () => valueIn(page.pane, "environment()")[0]?.value;
  page.show = async () => {
    runIn(page.pane, binding(PANE, "containers-show-values", "@click"));
    await flush();
  };
  await page.select("shop-db-1");
  return page;
}

test("shown values go when the container changes", async (t) => {
  let held = null;
  const page = await revealPage(t, () => held ?? fixture("engine.container.reveal"));
  const mask = page.value();
  await page.show();
  const { daemon, engine, id } = fixture("api-containers-detail");
  assert.equal(page.asked[0].verb, "engine.container.reveal");
  assert.deepEqual(page.asked[0].payload, { daemon, engine, id });
  assert.equal(daemon, HERE);
  assert.equal(page.value(), VALUE);
  assert.equal(valueIn(page.pane, "canShowValues()"), false);
  const command = () => valueIn(page.pane, "facts()").find((f) => f.label === "Command").text;
  assert.equal(command(), "docker-entrypoint.sh node dist/server.js --token=forbidden-argument");
  assert.equal(valueIn(page.pane, "mounts()")[0].source, "/forbidden/bind source");
  assert.ok(valueIn(page.pane, "labels()").some((l) => l.value === "forbidden-label-value"));

  const gone = async (what, change) => {
    await page.show();
    assert.equal(page.value(), VALUE, `shown before ${what}`);
    await change();
    await flush();
    assert.equal(page.pane.values, null, what);
  };
  await gone("Hide values", () => runIn(page.pane, binding(PANE, "containers-hide-values", "@click")));
  await gone("another tab", () => runIn(page.pane, binding(PANE, "containers-tab-logs", "@click")));
  runIn(page.pane, "showTab('overview')");
  await gone("a hidden page", () => {
    const before = globalThis.document.visibilityState;
    Object.defineProperty(globalThis.document, "visibilityState", { configurable: true, value: "hidden" });
    runIn(page.pane, binding(PANE, "containers-detail", "@visibilitychange.document"));
    Object.defineProperty(globalThis.document, "visibilityState", { configurable: true, value: before });
  });
  await gone("the tab behind another one", () => runIn(page.pane, "hold({ on: false })"));
  const ready = page.detail;
  page.detail = { ...ready, state: "not-read", container: undefined, failure: { state: "stopped" } };
  await gone("a container that cannot be read", () => page.tab.load());
  page.detail = ready;
  await page.tab.load();
  await flush();
  await gone("another container", () => page.select("cache"));
  assert.equal(page.value(), mask);
  assert.equal(command(), "docker-entrypoint.sh ••••••••");
  assert.deepEqual(valueIn(page.pane, "labels()"), []);

  // An answer that comes after the selection changed is dropped.
  await page.select("shop-db-1");
  let answer;
  held = new Promise((resolve) => { answer = () => resolve(fixture("engine.container.reveal")); });
  await page.show();
  await page.select("cache");
  answer();
  await flush();
  assert.equal(page.pane.values, null, "a late answer");
  assert.equal(page.pane.revealing, false);
});

test("a refused reveal says why in words about a container", async (t) => {
  const refusal = { status: "error", failure: { domain: "vault", code: "vault-secret-in-clear", text: { cause: "the vault asks for a safe connection" } } };
  let answer = refusal;
  const page = await revealPage(t, () => answer);
  const line = () => valueIn(page.pane, binding(PANE, "containers-reveal-error", "x-text"));
  await page.show();
  assert.equal(line(), "The values are not shown over this connection.");
  answer = { status: "error", engine_text: "the engine said this", failure: { domain: "containers", code: "containers-no-engine", text: { cause: "the engine is no longer here" } } };
  await page.show();
  assert.equal(line(), "Could not show the values: the engine is no longer here.");
  assert.equal(page.pane.revealText, "the engine said this");
  assert.equal(page.pane.values, null);
});

test("only a change of the shown container reads its origin again", async (t) => {
  const page = await originPage(t);
  const list = async (fresh) => {
    await page.tab.load(fresh);
    await flush();
    return page.reads.length;
  };
  page.list = structuredClone(fixture("api-containers"));
  page.list.daemons[0].engines[0].containers.pop();
  assert.equal(await list(false), 1, "another container changed");

  page.detail = structuredClone(fixture("api-containers-detail"));
  page.detail.container.started += 60;
  assert.equal(await list(false), 2, "it started again");
  page.detail = structuredClone(page.detail);
  page.detail.container.networks = [...page.detail.container.networks, "extra"];
  assert.equal(await list(false), 3, "it joined a network");
  assert.equal(await list(true), 4, "Refresh");
});

test("the origin is read again when its engine comes back", async (t) => {
  const page = await originPage(t);
  const detail = async (change) => {
    page.detail = { ...fixture("api-containers-detail"), ...change };
    await page.tab.load();
    await flush();
  };
  const away = { state: "not-read", container: undefined, failure: { state: "stopped" } };
  const started = structuredClone(fixture("api-containers-detail").container);
  started.started += 60;
  await detail(away);
  assert.equal(page.reads.length, 1, "nothing to read while the engine is away");
  await detail({});
  assert.equal(page.reads.length, 1, "the same container has the same origin");
  await detail(away);
  await detail({ container: started });
  assert.equal(page.reads.length, 2, "it started while the engine was away");

  // The origin could not be read, and the engine says nothing of the container either.
  page.origin = { ...fixture("api-containers-origin"), ...away };
  await detail(away);
  await page.tab.load(true);
  await flush();
  assert.equal(page.reads.length, 3);
  assert.equal(valueIn(page.originTab, "ready()"), false);
  page.origin = fixture("api-containers-origin");
  await detail({ container: started });
  assert.equal(page.reads.length, 4);
  assert.equal(valueIn(page.originTab, "ready()"), true);
  assert.equal(page.originTab.notice, "");
});

test("a late origin of another container is dropped", async (t) => {
  const page = await originPage(t);
  let answer;
  page.origin = new Promise((resolve) => { answer = () => resolve(fixture("api-containers-origin--rebuilt")); });
  await page.select("cache");
  page.origin = fixture("api-containers-origin");
  await page.select("shop-db-1");
  answer();
  await flush();
  assert.equal(page.reads.length, 3);
  assert.equal(page.shown("containers-rebuilt"), false, "the origin of shop-db-1 stays");
  assert.equal(valueIn(page.originTab, "composeFile()"), "deploy/compose.yaml");
});
