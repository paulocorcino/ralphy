// Unit tests for the rail button of the Containers tab (wb-containers-rail.ts), with the
// bindings of index.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, loadComponent, partMarkup, runIn, valueIn } from "./harness.mjs";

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
