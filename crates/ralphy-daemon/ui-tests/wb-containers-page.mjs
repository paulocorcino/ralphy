// The Containers tab and its detail pane on one page, for the tests of the pane. The bindings run
// from wb-containers.part.html and wb-containers-detail.part.html.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { UI, fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, swapFetch, valueIn } from "./harness.mjs";
import { flush } from "./wb-daemon-fixture.mjs";

export const LIST = partMarkup("wb-containers.part.html");
export const PANE = partMarkup("wb-containers-detail.part.html");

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
// `command` answers a verb. A `detail` that is a promise is a read that is not answered yet.
export async function openPage(t) {
  const page = { sent: [], list: fixture("api-containers"), detail: fixture("api-containers-detail"), tails: [], command: () => ({}) };
  swapFetch(t, async (url, init) => {
    if (String(url) === "/api/command") return reply(await page.command(JSON.parse(init.body)));
    if (String(url).startsWith("/api/containers/detail")) {
      page.sent.push(String(url));
      return reply(await page.detail);
    }
    if (String(url).startsWith("/api/containers")) return reply(page.list);
    return reply({}, 404);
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
  return Object.assign(page, { tab, pane, shell, window: shell.window });
}
