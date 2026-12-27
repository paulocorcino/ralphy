// Unit tests for the detail pane of the Containers tab (assets/ui/wb-containers-detail.ts), over
// the golden replies `api-containers` and `api-containers-detail`. The bindings run from
// wb-containers.part.html and wb-containers-detail.part.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, swapFetch, valueIn } from "./harness.mjs";
import { flush, pageSockets } from "./wb-daemon-fixture.mjs";

const LIST = partMarkup("wb-containers.part.html");
const PANE = partMarkup("wb-containers-detail.part.html");
const MASK = "••••••••";

// The value of `attr` on the first tag of `markup` whose class list has `cls`.
function binding(markup, cls, attr) {
  const tag = markup.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// A scope that adds other names to another scope.
const withLocals = (scope, locals) =>
  new Proxy(locals, {
    get: (own, k) => (k in own ? own[k] : scope[k]),
    has: (own, k) => k in own || k in scope,
    // A method that the markup calls writes its own component, not the added names.
    set: (_, k, v) => Reflect.set(scope, k, v),
  });

const reply = (body, status = 200) => ({ ok: status === 200, status, json: () => Promise.resolve(body) });

// Run each `@workbench:…window` binding of `markup` on `scope`, as Alpine does.
function listen(window, markup, scope) {
  for (const [, name, expr] of markup.matchAll(/@(workbench:[\w-]+)\.window="([^"]*)"/gu)) {
    window.addEventListener(name, (e) => runIn(withLocals(scope, { $event: e }), expr));
  }
}

// The tab and its pane on one page. `detail` is what the detail route answers now.
async function openPage(t) {
  const page = { sent: [], detail: fixture("api-containers-detail"), tails: [] };
  swapFetch(t, (url) => {
    if (String(url).startsWith("/api/containers/detail")) {
      page.sent.push(String(url));
      return Promise.resolve(reply(page.detail));
    }
    if (String(url).startsWith("/api/containers")) return Promise.resolve(reply(fixture("api-containers")));
    return Promise.resolve(reply({}, 404));
  });
  const shell = loadShell({ window: fakeWindow() });
  shell.state.$store.projects.fleetThis = { environment: "Windows 11", os: "windows", daemon_name: "pc" };
  const tab = loadComponent("wbContainers", { from: shell }).scope;
  const pane = loadComponent("wbContainersDetail", { from: shell }).scope;
  // The pane's own events, and the one by which it asks the list to drop its selection.
  listen(shell.window, PANE.split("containers-logs-host")[0], pane);
  shell.window.addEventListener("workbench:containers-deselect", () => {
    runIn(tab, binding(LIST, "containers-tab", "@workbench:containers-deselect.window"));
  });
  shell.window.addEventListener("workbench:containers-tail", (e) => page.tails.push(e.detail));
  await tab.load();
  await flush();
  // Click the row of the container `name`.
  page.select = async (name) => {
    for (const h of valueIn(tab, "hosts()")) {
      for (const e of h.engines) {
        const c = e.groups.flatMap((g) => g.rows).find((row) => row.name === name);
        if (c) runIn(withLocals(tab, { h, e, c }), binding(LIST, "container-row", "@click"));
      }
    }
    await flush();
  };
  return Object.assign(page, { tab, pane, window: shell.window });
}

const fact = (page, label) => valueIn(page.pane, "facts()").find((f) => f.label === label)?.text;
const shown = (page) => Boolean(valueIn(page.pane, binding(PANE, "containers-detail", "x-show")));

test("selecting a container opens its detail", async (t) => {
  const page = await openPage(t);
  assert.equal(shown(page), false);
  await page.select("shop-db-1");
  const { daemon, engine, id } = fixture("api-containers-detail");
  assert.deepEqual(page.sent, [`/api/containers/detail?daemon=${daemon}&engine=${engine}&id=${id}`]);
  assert.equal(shown(page), true);
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-name", "x-text")), "shop-db-1");
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-state", "x-text")), "Running");
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-health", "x-text")), "Healthy");
  assert.match(
    valueIn(page.pane, binding(PANE, "containers-detail-place", "x-text")),
    /Windows 11 · .+ Linux · shop \/ db · aaaaaaaaaaaa$/u,
  );
  assert.equal(fact(page, "Image"), "postgres:17");
  assert.equal(fact(page, "Command"), `docker-entrypoint.sh ${MASK}`);
  assert.equal(fact(page, "Restart"), "on-failure (at most 5) · restarted 2 times");
  assert.match(fact(page, "Health"), /^every 10 s · last OK /u);
  assert.equal(fact(page, "Limits"), "CPU 1.5 · Memory 512 MB · Processes 200");
  assert.deepEqual(valueIn(page.pane, "mounts()"), [
    { source: MASK, destination: "/etc/postgres", mode: "bind · ro" },
    { source: "shop_data", destination: "/var/lib/postgresql/data", mode: "volume · rw" },
  ]);

  // The list changed and the engine no longer has the container.
  page.detail = { ...page.detail, state: "no-container", container: undefined };
  await page.tab.load();
  await flush();
  assert.equal(page.sent.length, 2, "a new list reads the detail again");
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-note", "x-text")), "This container was removed.");
  assert.deepEqual(valueIn(page.pane, "facts()"), []);
  assert.equal(valueIn(page.pane, binding(PANE, "containers-detail-name", "x-text")), "shop-db-1");
});

test("an environment value is a mark of one length", async (t) => {
  const page = await openPage(t);
  await page.select("shop-db-1");
  assert.match(PANE, /x-for="v in environment\(\)"/u);
  const rows = valueIn(page.pane, "environment()").map((v) => {
    const scope = withLocals(page.pane, { v });
    return [
      valueIn(scope, binding(PANE, "containers-env-name", "x-text")),
      valueIn(scope, binding(PANE, "containers-env-value", "x-text")),
    ];
  });
  assert.deepEqual(rows, [
    ["POSTGRES_PASSWORD", MASK],
    ["PATH", MASK],
    ["EMPTY", MASK],
    ["NO_VALUE", "—"],
  ]);
});

test("Back returns from the detail to the list", async (t) => {
  const page = await openPage(t);
  await page.select("shop-db-1");
  const row = () => {
    const [h] = valueIn(page.tab, "hosts()");
    const e = h.engines.find((one) => one.groups.some((g) => g.rows.some((c) => c.name === "shop-db-1")));
    const c = e.groups.flatMap((g) => g.rows).find((one) => one.name === "shop-db-1");
    return valueIn(withLocals(page.tab, { h, e, c }), binding(LIST, "container-row", ":class"));
  };
  assert.equal(row(), "selected");
  runIn(page.pane, binding(PANE, "containers-detail-close", "@click"));
  assert.equal(shown(page), false);
  assert.equal(row(), "");
});

test("the pane asks for a log only on Logs while the tab is in front", async (t) => {
  const page = await openPage(t);
  const sockets = pageSockets();
  page.window.WBDaemon = sockets.d;
  sockets.withFakes(() => runIn(page.tab, "hold()"));
  await page.select("shop-db-1");
  const last = () => page.tails.at(-1).target?.id ?? null;
  assert.equal(last(), null, "Overview follows no log");
  runIn(page.pane, binding(PANE, "containers-tab-logs", "@click"));
  assert.equal(last(), fixture("api-containers-detail").id);
  assert.equal(page.tails.at(-1).running, true);
  sockets.withFakes(() => runIn(page.tab, "drop()"));
  assert.equal(last(), null, "the Containers tab is not in front");
});
