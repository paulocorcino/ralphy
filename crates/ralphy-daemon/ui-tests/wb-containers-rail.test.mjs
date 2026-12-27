// Unit tests for the rail button of the Containers tab (wb-containers-rail.ts), with the
// bindings of index.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, loadComponent, partMarkup, runIn, swapFetch, valueIn } from "./harness.mjs";

const INDEX = partMarkup("index.html");
const BUTTON = INDEX.slice(INDEX.indexOf('x-data="wbContainersRail"')).split("</button>")[0];
const attr = (name) => BUTTON.match(new RegExp(`\\s${name}="([^"]*)"`, "u"))[1];

test("the rail button asks for the Containers tab", () => {
  const { scope, window } = loadComponent("wbContainersRail", { window: fakeWindow() });
  assert.equal(valueIn(scope, attr(":title")), "Containers");
  runIn(scope, attr("@click"));
  const [asked] = window.events.filter((e) => e.type === "workbench:tab-open");
  assert.deepEqual(asked.detail.tab, {
    id: "containers",
    kind: "containers",
    title: "Containers",
    icon: "bi bi-box",
    closable: true,
  });
});

test("a page load with the view off says so on the rail button", async (t) => {
  const sent = [];
  swapFetch(t, (url) => {
    if (String(url).startsWith("/api/containers")) sent.push(String(url));
    const off = { daemons: [{ daemon: null, state: "off", engines: [] }] };
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(off) });
  });
  const { scope } = loadComponent("wbContainersRail", { window: fakeWindow() });
  scope.init();
  await new Promise((done) => {
    setImmediate(done);
  });
  assert.deepEqual(sent, ["/api/containers?local=1&only=state"]);
  assert.equal(valueIn(scope, attr(":title")), "Containers: turned off in Settings");
});
