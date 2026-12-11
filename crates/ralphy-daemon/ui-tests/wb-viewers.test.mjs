// Unit tests for assets/ui/wb-viewers.ts, the table of the file viewers by
// kind, and for the image viewer's address on the file bytes route
// (assets/ui/wb-file-bytes.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { VIEWERS } from "../assets/ui/wb-viewers.ts";
import { classify } from "../assets/ui/wb-file-paths.ts";
import { fetchContent } from "../assets/ui/wb-tabs-store-open.ts";
import { createViewer } from "../assets/ui/wb-file-viewer.ts";
import {
  createVendorLoader,
  loadVendorScript,
  VENDOR_FAILURE_TEXT,
} from "../assets/ui/wb-vendor-load.ts";
import { loadMermaid } from "../assets/ui/wb-dbml-draw.ts";
import { idLookups } from "./fake-document.mjs";

// An element that remembers one child per selector, so a test reads back the
// `<img>` the pane wrote.
function fakeEl(tag) {
  const found = new Map();
  const el = {
    tag,
    style: {},
    dataset: {},
    className: "",
    innerHTML: "",
    textContent: "",
    children: [],
    classList: { add() {}, remove() {}, toggle: () => false, contains: () => false }, // own: a no-op, toggle answers false
    append(...kids) {
      el.children.push(...kids);
    },
    querySelector(sel) {
      if (!found.has(sel)) found.set(sel, fakeEl(sel));
      return found.get(sel);
    },
    querySelectorAll: () => [],
    addEventListener() {},
    setAttribute() {},
  };
  return el;
}

function fakeViewer() {
  const mount = fakeEl("viewers");
  const window = {
    WB: { emit() {} },
    addEventListener() {},
    matchMedia: () => ({ matches: false }),
  };
  const document = {
    ...idLookups((id) => (id === "viewers" ? mount : null)),
    createElement: (tag) => fakeEl(tag),
    addEventListener() {},
    dispatchEvent() {},
  };
  const viewer = createViewer(window, document, { messages: { flash() {} } });
  return { viewer, mount };
}

test("an image tab's image address is the file bytes route with repo, path and checkout", () => {
  const { viewer, mount } = fakeViewer();
  viewer.open({
    id: "t1",
    project: "me/proj",
    path: "docs/a b.png",
    ftype: "image",
    checkout: "feat x",
    content: "",
  });
  const img = mount.children[0].querySelector(".img-canvas");
  const url = new URL(img.src, "http://daemon");
  assert.equal(url.pathname, "/api/file/bytes");
  assert.equal(url.searchParams.get("repo"), "me/proj");
  assert.equal(url.searchParams.get("path"), "docs/a b.png");
  assert.equal(url.searchParams.get("checkout"), "feat x");
});

test("a new kind in the table opens with its own builder and reads no verb", async () => {
  const built = [];
  VIEWERS.testkind = {
    extensions: ["tkx"],
    build: (_host, rec) => {
      built.push(rec.path);
    },
  };
  const verbs = [];
  globalThis.WBDaemon = {
    observe: (verb) => {
      verbs.push(verb);
      return Promise.resolve({ status: "ok", content: "" });
    },
    readImage: () => {
      verbs.push("file.image");
      return Promise.resolve(null);
    },
    withCheckout: (p) => p,
  };
  try {
    assert.equal(classify("x/data.TKX"), "testkind");
    const store = { closeTab() {} };
    const body = await fetchContent(store, {
      project: "p",
      path: "x/data.tkx",
      ftype: "testkind",
      checkout: null,
    });
    assert.notEqual(body, null);
    assert.deepEqual(verbs, []);
    const { viewer } = fakeViewer();
    viewer.open({ id: "t2", project: "p", path: "x/data.tkx", ftype: "testkind", ...body });
    assert.deepEqual(built, ["x/data.tkx"]);
  } finally {
    delete VIEWERS.testkind;
    delete globalThis.WBDaemon;
  }
});

test("an extension outside the table and the code kinds is still refused as binary", () => {
  for (const name of ["a.7z", "b.exe", "c.rar", "d.MKV"]) {
    assert.equal(classify(name), "binary", name);
  }
  assert.equal(classify("main.rs"), "code");
});

test("an avif file classifies as image", () => {
  assert.equal(classify("photo.avif"), "image");
  assert.equal(classify("PHOTO.AVIF"), "image");
});

test("loadVendor imports a path once: a second load of it returns the same promise", async () => {
  const asked = [];
  const loadVendor = createVendorLoader((path) => {
    asked.push(path);
    return Promise.resolve({ path });
  });
  const first = loadVendor("./vendor/lib/a.mjs");
  assert.equal(loadVendor("./vendor/lib/a.mjs"), first);
  assert.deepEqual(await first, { ok: true, module: { path: "./vendor/lib/a.mjs" } });
  assert.equal(loadVendor("./vendor/lib/a.mjs"), first, "a finished load is shared too");
  loadVendor("./vendor/lib/b.mjs");
  assert.deepEqual(asked, ["./vendor/lib/a.mjs", "./vendor/lib/b.mjs"]);
});

test("loadVendor turns a failed import into the viewer's failure text, not a throw", async () => {
  let calls = 0;
  const loadVendor = createVendorLoader(() => {
    calls += 1;
    return Promise.reject(new Error("404"));
  });
  const outcome = await loadVendor("./vendor/lib/missing.mjs");
  assert.deepEqual(outcome, { ok: false, text: VENDOR_FAILURE_TEXT });
  await loadVendor("./vendor/lib/missing.mjs");
  assert.equal(calls, 2, "after a failure, the next open tries again");
});

// An element whose `fire` plays the browser's `load` or `error` on it.
function scriptElement(tag) {
  const listeners = new Map();
  return {
    tag,
    src: "",
    addEventListener: (type, fn) => listeners.set(type, fn),
    fire: (type) => listeners.get(type)(),
  };
}

// A document whose `<head>` keeps the `<script>` elements appended to it.
function scriptDocument() {
  const scripts = [];
  return { scripts, createElement: scriptElement, head: { append: (el) => scripts.push(el) } };
}

test("the vendor script loader adds one script per path", async () => {
  const doc = scriptDocument();
  const first = loadVendorScript(doc, "vendor/lib.js");
  const second = loadVendorScript(doc, "vendor/lib.js");
  assert.equal(second, first, "the second load shares the first");
  assert.equal(doc.scripts.length, 1);
  assert.equal(doc.scripts[0].tag, "script");
  assert.equal(doc.scripts[0].src, "vendor/lib.js");
  doc.scripts[0].fire("load");
  await Promise.all([first, second]);
  await loadVendorScript(doc, "vendor/lib.js");
  assert.equal(doc.scripts.length, 1, "a finished load is shared too");
});

test("a failed vendor script load is forgotten", async () => {
  const doc = scriptDocument();
  const failed = loadVendorScript(doc, "vendor/lib.js");
  doc.scripts[0].fire("error");
  await assert.rejects(failed);
  const retry = loadVendorScript(doc, "vendor/lib.js");
  assert.equal(doc.scripts.length, 2, "the next call adds a new script");
  doc.scripts[1].fire("load");
  await retry;
});

function monacoDefine() {}

const blob = () => Promise.resolve({});

// A window with Monaco's `define` whose `fetch` warms the cache and records the path.
function amdWindow(ok = true) {
  const fetched = [];
  const fetch = (path) => {
    fetched.push(path);
    return Promise.resolve({ ok, status: ok ? 200 : 404, blob });
  };
  return { fetched, define: monacoDefine, fetch };
}

const settle = () =>
  new Promise((resolve) => {
    setTimeout(resolve, 0);
  });

test("a script loaded without an AMD define hides define only while it loads", async () => {
  for (const outcome of ["load", "error"]) {
    const doc = scriptDocument();
    const win = amdWindow();
    const define = win.define;
    const load = loadVendorScript(doc, "vendor/lib.js", { withoutAmdDefine: win });
    await settle();
    assert.deepEqual(win.fetched, ["vendor/lib.js"], "the cache is warmed first");
    assert.equal(doc.scripts.length, 1);
    assert.equal(win.define, undefined, `define is hidden before the ${outcome}`);
    doc.scripts[0].fire(outcome);
    await (outcome === "load" ? load : assert.rejects(load));
    assert.equal(win.define, define, `define is back after the ${outcome}`);
  }
  const doc = scriptDocument();
  const win = amdWindow(false);
  await assert.rejects(loadVendorScript(doc, "vendor/lib.js", { withoutAmdDefine: win }));
  assert.equal(doc.scripts.length, 0, "a failed warm-up adds no script");
  assert.equal(typeof win.define, "function", "a failed warm-up leaves define alone");
});

test("a script that cannot be added gives define back", async () => {
  const doc = scriptDocument();
  doc.head.append = () => {
    throw new Error("no head");
  };
  const win = amdWindow();
  await assert.rejects(loadVendorScript(doc, "vendor/lib.js", { withoutAmdDefine: win }));
  assert.equal(win.define, monacoDefine);
});

test("a mermaid run that sets no mermaid fails, and the next call loads it again", async () => {
  const win = { ...amdWindow(), document: scriptDocument() };
  const failed = loadMermaid(win);
  await settle();
  win.document.scripts[0].fire("load");
  await assert.rejects(failed);
  const retry = loadMermaid(win);
  await settle();
  assert.equal(win.document.scripts.length, 2, "the next call adds a new script");
  win.mermaid = {};
  win.document.scripts[1].fire("load");
  await retry;
});
