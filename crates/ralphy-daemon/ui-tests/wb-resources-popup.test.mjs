// Unit tests for the detached Resources popup (assets/ui/wb-resources.ts,
// detached-resources-main.ts): Detach in a Resources tab opens the popup of
// the same machine and keeps the tab, and the popup's component holds its
// own `detail` channel on the popup page's own socket, with no tab store.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { MODULE_COMPONENTS } from "./harness-components.mjs";
import { pageSockets } from "./wb-daemon-fixture.mjs";
import { popupMachine, wbResources } from "../assets/ui/wb-resources.ts";

const PART = "wb-resources.part.html";
const SUMMARY_PART = "wb-machine-summary.part.html";
const PEER = { key: "01XYZ", daemon: "01XYZ", local: false, header: true, environment: "Ubuntu", rows: [] };

// The value of `attr` on the first tag of `markup` whose class list has `cls`.
function binding(markup, cls, attr) {
  const tag = markup.split("<").find((t) => new RegExp(`class="(?:[^"]*\\s)?${cls}(?:[\\s"])`, "u").test(t));
  assert.ok(tag, `the markup has an element of class ${cls}`);
  const value = tag.match(new RegExp(`\\s${attr.replaceAll(/[$]/gu, "\\$&")}="([^"]*)"`, "u"));
  assert.ok(value, `the ${cls} element has ${attr}`);
  return value[1];
}

// Chart steps that draw nothing.
const NO_CHARTS = {
  load: () => new Promise(() => {}),
  style() {},
  computed: () => ({ getPropertyValue: () => "" }),
  shown: () => false,
  onShown: () => () => {},
};

// The component `wbResources(NO_CHARTS, popup)` on `loaded`, with `magics`.
function resources(loaded, popup, magics) {
  const real = MODULE_COMPONENTS.wbResources;
  MODULE_COMPONENTS.wbResources = () => wbResources(NO_CHARTS, popup);
  try {
    return loadComponent("wbResources", { from: loaded, magics }).scope;
  } finally {
    MODULE_COMPONENTS.wbResources = real;
  }
}

// A file viewer that paints nothing; the result puts the real one back.
function stubViewer() {
  const real = globalThis.WBViewer;
  globalThis.WBViewer = { setActive() {}, width: () => 1280, open() {}, close() {}, jumpTo() {}, find() {}, repath() {} };
  return async () => {
    await new Promise((r) => {
      setImmediate(r);
    });
    globalThis.WBViewer = real;
  };
}

test("Detach opens the popup of the same machine", async () => {
  const opened = [];
  const loaded = loadShell({
    window: fakeWindow({
      open: (...args) => {
        opened.push(args);
        return {};
      },
    }),
  });
  const { state, window } = loaded;
  window.WBView = { patch() {}, read: () => null };
  const restore = stubViewer();
  try {
    state.$store.tabs.init();
    state.$store.machine.take(fixture("machine-meter"));
    runIn({ $store: state.$store, g: PEER }, binding(partMarkup(SUMMARY_PART), "machine-summary-expand", "@click"));
    const tab = resources(loaded, null);
    const markup = partMarkup(PART);
    assert.equal(Boolean(valueIn(tab, binding(markup, "resources-detach", "x-show"))), true, "Detach shows on the desk");

    runIn(tab, binding(markup, "resources-detach", "@click"));
    assert.equal(opened.length, 1, "one window opens");
    const [url, target, features] = opened[0];
    assert.equal(url, "resources?daemon=01XYZ");
    assert.equal(target, "_blank");
    assert.match(features, /\bpopup\b/u, "a popup window, not a tab of the browser");
    assert.equal(popupMachine(new URL(url, "http://127.0.0.1/").search), "01XYZ", "the popup reads the same machine");

    const kept = state.$store.tabs.tabs.filter((t) => t.kind === "resources").map((t) => t.id);
    assert.deepEqual(kept, ["resources:01XYZ"], "the tab stays in the main window");
    assert.equal(state.$store.tabs.active, "resources:01XYZ", "and stays the active tab");
  } finally {
    await restore();
  }
});

test("the popup subscribes on its own socket", async () => {
  const sockets = pageSockets();
  const loaded = loadShell({ window: fakeWindow() });
  const { state, window } = loaded;
  // The popup page's own door, as its entry module creates it.
  window.WBDaemon = sockets.d;
  const restore = stubViewer();
  try {
    // The popup has no tab store: a read of `$store.tabs` fails the test.
    const $store = new Proxy(
      { machine: state.$store.machine },
      {
        get(stores, name) {
          if (name === "tabs") throw new Error("the popup read $store.tabs");
          return Reflect.get(stores, name);
        },
      },
    );
    const tab = resources(loaded, popupMachine("?daemon=01XYZ"), { $store });
    const markup = partMarkup(PART);
    assert.equal(Boolean(valueIn(tab, binding(markup, "resources-tab", "x-show"))), true, "the tab shows");
    assert.equal(Boolean(valueIn(tab, binding(markup, "resources-detach", "x-show"))), false, "the popup has no Detach");

    sockets.withFakes(() => runIn(tab, binding(markup, "resources-tab", "x-effect")));
    assert.equal(sockets.sockets.length, 1, "the popup's door opens its socket");
    const ws = sockets.sockets[0];
    sockets.open(ws);
    const opens = ws.sent.filter((f) => f.channel === 0 && f.verb === "channel.open").map((f) => f.payload);
    const detail = opens.filter((p) => p.level === "detail").map((p) => [p.daemon, p.view]);
    assert.deepEqual(detail, [["01XYZ", "performance"]], "one detail channel of the popup's machine");
    assert.equal(opens.filter((p) => p.level === "meter").length, 1, "and the meter, for CPU and memory");
  } finally {
    await restore();
  }
});
