// The Containers tab and its detail pane on one page, for the tests of the pane. The bindings run
// from wb-containers.part.html and wb-containers-detail.part.html.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { UI, fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, swapFetch, valueIn } from "./harness.mjs";
import { flush, pageSockets } from "./wb-daemon-fixture.mjs";

export const LIST = partMarkup("wb-containers.part.html");
export const PANE = partMarkup("wb-containers-detail.part.html");
export const OBJECTS = partMarkup("wb-containers-objects.part.html");
export const OBJECT_PANE = partMarkup("wb-containers-object-detail.part.html");

// The value of `attr` on the first tag of `markup` whose class list has `cls`.
export function binding(markup, cls, attr) {
  const tag = markup.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// The words of a union of wb-containers-wire.d.ts.
export function union(name) {
  const source = readFileSync(join(UI, "wb-containers-wire.d.ts"), "utf8");
  const body = source.match(new RegExp(`export type ${name} =([^;]*);`, "u"))[1];
  return [...body.matchAll(/"([^"]+)"/gu)].map((m) => m[1]);
}

// A scope that adds other names to another scope.
export const withLocals = (scope, locals) =>
  new Proxy(locals, {
    get: (own, k) => (k in own ? own[k] : scope[k]),
    has: (own, k) => k in own || k in scope,
    // A method that the markup calls writes its own component, not the added names.
    set: (_, k, v) => Reflect.set(scope, k, v),
  });

const reply = (body, status = 200) => ({ ok: status === 200, status, json: () => Promise.resolve(body) });

// Run each `@workbench:…window` binding of `markup` on `scope`, as Alpine does.
export function listen(window, markup, scope) {
  for (const [, name, expr] of markup.matchAll(/@(workbench:[\w-]+)\.window="([^"]*)"/gu)) {
    window.addEventListener(name, (e) => runIn(withLocals(scope, { $event: e }), expr));
  }
}

// The tab and its pane on one page. `list` and `detail` are what their routes answer now, and
// `command` answers a verb. A `detail` or `origin` that is a promise is a read that is not
// answered yet.
export async function openPage(t) {
  const page = {
    sent: [],
    list: fixture("api-containers"),
    detail: fixture("api-containers-detail"),
    origin: fixture("api-containers-origin"),
    reads: [],
    // The plan of a removal, and the reads that asked for it.
    plan: fixture("api-containers-removal"),
    planned: [],
    // The replies of the images, volumes and networks, and the reads that asked for them.
    objects: Object.fromEntries(["images", "volumes", "networks"].map((k) => [k, fixture(`api-containers--${k}`)])),
    asked: [],
    // The reply of the counts, and how many reads asked for it.
    counts: fixture("api-containers--counts"),
    countReads: 0,
    tails: [],
    command: () => ({}),
  };
  swapFetch(t, async (url, init) => {
    if (String(url) === "/api/command") return reply(await page.command(JSON.parse(init.body)));
    if (String(url).startsWith("/api/containers/removal")) {
      page.planned.push(String(url));
      return reply(await page.plan);
    }
    if (String(url).startsWith("/api/containers/detail")) {
      page.sent.push(String(url));
      return reply(await page.detail);
    }
    if (String(url).startsWith("/api/containers/origin")) {
      page.reads.push(String(url));
      return reply(await page.origin);
    }
    const kind = new URL(String(url), "http://page").searchParams.get("kind");
    if (kind === "counts") {
      page.countReads += 1;
      return reply(page.counts);
    }
    if (String(url).startsWith("/api/containers") && kind !== null) {
      page.asked.push(kind);
      return reply(await page.objects[kind]);
    }
    if (String(url).startsWith("/api/containers")) return reply(page.list);
    return reply({}, 404);
  });
  const shell = loadShell({ window: fakeWindow() });
  shell.state.$store.projects.fleetThis = { environment: "Windows 11", os: "windows", daemon_name: "pc" };
  const tab = loadComponent("wbContainers", { from: shell }).scope;
  const pane = loadComponent("wbContainersDetail", { from: shell }).scope;
  // The pane's own events, and the one by which it asks the list to drop its selection.
  listen(shell.window, PANE.split("containers-detail-head")[0], pane);
  shell.window.addEventListener("workbench:containers-deselect", () => {
    runIn(tab, binding(LIST, "containers-tab", "@workbench:containers-deselect.window"));
  });
  shell.window.addEventListener("workbench:containers-operated", () => {
    runIn(tab, binding(LIST, "containers-tab", "@workbench:containers-operated.window"));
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
  // The component nested in the pane on the element of class `cls`, as Alpine sets it up.
  page.nest = (name, cls) => {
    const nested = loadComponent(name, { from: shell }).scope;
    const tag = PANE.split("<").find((one) => new RegExp(`class="${cls}"`, "u").test(one));
    listen(shell.window, tag, nested);
    return nested;
  };
  // A page at another address than loopback, as through a dev tunnel.
  page.at = (hostname) => {
    shell.window.location = { hostname, protocol: "https:", host: hostname, pathname: "/", search: "" };
  };
  page.at("localhost");
  // The Containers tab comes to the front, as when the operator opens it.
  page.front = () => {
    const sockets = pageSockets();
    const real = shell.window.WBDaemon;
    shell.window.WBDaemon = sockets.d;
    sockets.withFakes(() => runIn(tab, "hold()"));
    shell.window.WBDaemon = real;
  };
  return Object.assign(page, { tab, pane, shell, window: shell.window });
}

// The tab on the list `kind`, with the components of the lists and of their pane beside it.
export async function objectsPage(t, kind) {
  const page = await openPage(t);
  page.list = fixture("api-containers--objects");
  page.shell.state.$store.tabs.active = "containers";
  const lists = loadComponent("wbContainersObjects", { from: page.shell }).scope;
  const paned = loadComponent("wbContainersObjectDetail", { from: page.shell }).scope;
  listen(page.window, OBJECTS, lists);
  listen(page.window, OBJECT_PANE, paned);
  listen(page.window, LIST.split("containers-bar")[0].replace(/@workbench:containers-deselect[^\n]*/u, ""), page.tab);
  await page.tab.load();
  await flush();
  const button = LIST.split("<").find((tag) => tag.includes('@click="showList('));
  // Click the segment of the list `name`.
  const show = async (name) => {
    const s = valueIn(page.tab, "segments()").find((one) => one.list === name);
    runIn(withLocals(page.tab, { s }), button.match(/@click="([^"]*)"/u)[1]);
    await flush();
  };
  if (kind) await show(kind);
  const sections = () => valueIn(lists, "sections()");
  // The rows of the first host, as their texts.
  const rows = () =>
    sections()[0].rows.map((r) => [r.name, ...r.cells.map((c) => c.text || c.chips.map((x) => x.text).join(" "))]);
  const choose = async (name) => {
    const s = sections()[0];
    const r = s.rows.find((row) => row.name === name);
    runIn(withLocals(lists, { s, r }), binding(OBJECTS, "containers-object-row", "@click"));
    await flush();
  };
  const table = (title) =>
    valueIn(paned, "tables()")
      .find((one) => one.title === title)
      ?.rows.map((row) => row.cells.map((c) => c.text));
  return Object.assign(page, { lists, paned, show, sections, rows, choose, table });
}
