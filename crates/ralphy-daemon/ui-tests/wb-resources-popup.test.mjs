// Unit tests for the detached Resources window (assets/ui/wb-resources.ts,
// wb-resources-window.ts, detached-resources-main.ts): Detach moves the tab of
// a machine to a window, closing the window brings it back, and the window's
// component holds its own `detail` channel on its page's own socket, with no
// tab store.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fakeWindow, fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { MODULE_COMPONENTS } from "./harness-components.mjs";
import { pageSockets } from "./wb-daemon-fixture.mjs";
import { wbResources } from "../assets/ui/wb-resources.ts";
import { rememberView, windowMachine, windowView } from "../assets/ui/wb-resources-window.ts";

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

// The component `wbResources(NO_CHARTS, own)` on `loaded`, with `magics`.
function resources(loaded, own, magics) {
  const real = MODULE_COMPONENTS.wbResources;
  MODULE_COMPONENTS.wbResources = () => wbResources(NO_CHARTS, own);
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

// The fake window that Detach opens: it shows `url` until its page changes it.
function openedWindow(url) {
  return {
    closed: false,
    focused: 0,
    location: { search: new URL(url, "http://127.0.0.1/").search },
    focus() {
      this.focused += 1;
    },
  };
}

// The desk with the Resources tab of PEER open. `tick()` runs the look at the
// open windows once; `blocked` makes the browser refuse a window.
async function desk(run, { blocked = false } = {}) {
  const page = { opened: [], look: null };
  const loaded = loadShell({
    window: fakeWindow({
      open: (...args) => {
        page.opened.push(args);
        if (blocked) return null;
        page.win = openedWindow(args[0]);
        return page.win;
      },
      setInterval: (fn) => {
        page.look = fn;
        return 7;
      },
      clearInterval: () => {
        page.look = null;
      },
    }),
  });
  const { state, window } = loaded;
  window.WBView = { patch() {}, read: () => null };
  const restore = stubViewer();
  const markup = partMarkup(PART);
  try {
    const tabs = state.$store.tabs;
    tabs.init();
    state.$store.machine.take(fixture("machine-meter"));
    const expand = (g = PEER) => {
      runIn({ $store: state.$store, g }, binding(partMarkup(SUMMARY_PART), "machine-summary-expand", "@click"));
    };
    expand();
    const tab = resources(loaded, null);
    await run({
      ...page,
      page,
      state,
      tabs,
      tab,
      expand,
      detach: () => {
        runIn(tab, binding(markup, "resources-detach", "@click"));
      },
      tick: () => page.look?.(),
      ids: () => tabs.tabs.map((t) => t.id),
    });
  } finally {
    await restore();
  }
}

test("Detach moves the tab to a window of the same machine and view", () =>
  desk(({ page, tab, tabs, detach, ids }) => {
    assert.equal(Boolean(valueIn(tab, binding(partMarkup(PART), "resources-detach", "x-show"))), true);
    tab.choose({ sub: "ports", item: "disk:SSD 1 & 2", range: "5m", eachCore: true });
    detach();
    assert.equal(page.opened.length, 1, "one window opens");
    const [url, target, features] = page.opened[0];
    assert.equal(target, "_blank");
    assert.match(features, /\bpopup\b/u, "a popup window, not a tab of the browser");
    assert.match(url, /^resources\?/u, "the route of the window's page");
    const { search } = new URL(url, "http://127.0.0.1/");
    assert.equal(windowMachine(search), "01XYZ", "the window reads the same machine");
    assert.deepEqual(windowView(search), { sub: "ports", item: "disk:SSD 1 & 2", range: "5m", eachCore: true });
    assert.deepEqual(ids(), ["consoles"], "the tab left the page");
    assert.equal(tabs.active, "consoles");
  }));

test("closing the window brings the tab back with its last view, beside the active tab", () =>
  desk(({ page, tab, tabs, detach, tick, ids }) => {
    detach();
    // What `rememberView` does in the window.
    const history = {
      replaceState(_s, _t, url) {
        page.win.location.search = new URL(url, "http://127.0.0.1/").search;
      },
    };
    rememberView({ history }, "01XYZ", { sub: "top", item: "memory", range: "1h", eachCore: false });
    tick();
    assert.deepEqual(ids(), ["consoles"], "an open window keeps the tab");
    page.win.closed = true;
    tick();
    assert.deepEqual(ids(), ["consoles", "resources:01XYZ"], "the tab is back");
    assert.equal(tabs.active, "consoles", "the active tab stays");
    assert.equal(page.look, null, "no window is looked at any more");
    tabs.activate("resources:01XYZ");
    assert.deepEqual(tab.viewOf("01XYZ"), { sub: "top", item: "memory", range: "1h", eachCore: false });
  }));

test("a window that reloads or left for another site keeps its last view", () =>
  desk(({ page, tab, detach, tick, ids }) => {
    tab.choose({ sub: "ports" });
    detach();
    page.win.location.search = "";
    tick();
    Object.defineProperty(page.win, "location", {
      get() {
        throw new Error("SecurityError");
      },
    });
    tick();
    assert.deepEqual(ids(), ["consoles"]);
    page.win.closed = true;
    tick();
    assert.equal(tab.viewOf("01XYZ").sub, "ports");
  }));

test("two detached machines come back one by one", () =>
  desk(({ page, expand, detach, tick, ids }) => {
    detach();
    const first = page.win;
    expand({ ...PEER, key: "02ABC", daemon: "02ABC" });
    detach();
    const second = page.win;
    assert.deepEqual(ids(), ["consoles"]);
    first.closed = true;
    tick();
    assert.deepEqual(ids(), ["consoles", "resources:01XYZ"]);
    second.closed = true;
    tick();
    assert.deepEqual(ids(), ["consoles", "resources:01XYZ", "resources:02ABC"]);
    assert.equal(page.look, null);
  }));

test("Expand of a detached tab brings its window to the front", () =>
  desk(({ page, tabs, detach, expand, ids }) => {
    detach();
    expand();
    assert.equal(page.win.focused, 1);
    assert.equal(page.opened.length, 1, "no second window");
    assert.deepEqual(ids(), ["consoles"], "and no second copy in the page");
    // Closed, and not looked at yet: the tab opens in the page, once.
    page.win.closed = true;
    expand();
    assert.equal(page.win.focused, 1);
    assert.deepEqual(ids(), ["consoles", "resources:01XYZ"]);
    assert.equal(tabs.active, "resources:01XYZ");
  }));

test("a window the browser refuses leaves the tab in place and says so", () =>
  desk(
    ({ state, tabs, detach, ids }) => {
      const said = [];
      state.$store.modals.flash = (text) => said.push(text);
      detach();
      assert.deepEqual(ids(), ["consoles", "resources:01XYZ"]);
      assert.equal(tabs.active, "resources:01XYZ");
      assert.deepEqual(said, ["Could not detach: the browser blocked the window."]);
    },
    { blocked: true },
  ));

test("a window names its machine and view, and a wrong part is the first view", () => {
  assert.equal(windowMachine(""), "local");
  assert.equal(windowMachine("?daemon="), "local");
  const first = { sub: "performance", item: "cpu", range: "60s", eachCore: false };
  assert.deepEqual(windowView("?daemon=local"), first);
  assert.deepEqual(windowView("?sub=x&item=disk:&range=2h&cores=1"), first);
  assert.equal(windowView("?item=gpu:1").item, "gpu:1");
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
    const chosen = [];
    const search = "?daemon=01XYZ&sub=top";
    const own = { key: windowMachine(search), view: windowView(search), chose: (view) => chosen.push(view) };
    const tab = resources(loaded, own, { $store });
    const markup = partMarkup(PART);
    assert.equal(Boolean(valueIn(tab, binding(markup, "resources-tab", "x-show"))), true, "the tab shows");
    assert.equal(Boolean(valueIn(tab, binding(markup, "resources-detach", "x-show"))), false, "the popup has no Detach");

    sockets.withFakes(() => runIn(tab, binding(markup, "resources-tab", "x-effect")));
    assert.equal(sockets.sockets.length, 1, "the popup's door opens its socket");
    const ws = sockets.sockets[0];
    sockets.open(ws);
    const opens = ws.sent.filter((f) => f.channel === 0 && f.verb === "channel.open").map((f) => f.payload);
    const detail = opens.filter((p) => p.level === "detail").map((p) => [p.daemon, p.view]);
    assert.deepEqual(detail, [["01XYZ", "top"]], "one detail channel of the popup's machine, on its first view");
    assert.equal(opens.filter((p) => p.level === "meter").length, 1, "and the meter, for CPU and memory");
    tab.setSubTab("ports");
    assert.deepEqual(chosen.map((view) => view.sub), ["ports"], "the window hears each choice");
  } finally {
    await restore();
  }
});

test("the window of a tab reads the meter with no store of projects", () => {
  const { state, window } = loadShell({ window: fakeWindow() });
  const { store } = window.Alpine;
  window.Alpine.store = (name) => (name === "projects" ? undefined : store(name));
  state.$store.machine.take(fixture("machine-meter"));
  assert.ok(state.$store.machine.entries.local);
});
