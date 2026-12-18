// Unit tests for assets/ui/wb-client-view.ts — the per-client view record's read
// normalisation. Runs the real source against a `localStorage` that holds one
// string: the module touches nothing else at load.
import { test } from "node:test";
import assert from "node:assert/strict";
import { WBView } from "../assets/ui/wb-client-view.ts";

// The module reads the bare `localStorage` when `read` or `patch` runs, so
// the fake is installed on `globalThis` for the calls that follow it.
function useStorage(storage) {
  Object.defineProperty(globalThis, "localStorage", { value: storage, configurable: true, writable: true });
}

function viewOf(raw) {
  useStorage({
    getItem: () => raw,
    setItem() {},
  });
  return WBView;
}
const record = (split) => JSON.stringify({ v: 1, split });

// The slot (ADR-0037 §3c) is read STRICTLY: the shapes `toStored` writes come
// back as they are, and anything else is "no slot" — a hand-edited or
// half-written record must not reach `--wb-split` or name a tab.
test("a stored pin comes back with its file and ratio; a mirror with its ratio only", () => {
  assert.deepEqual(viewOf(record({ kind: "pin", project: "o/r", path: "b.js", checkout: null, ratio: 0.6 })).read().split, {
    kind: "pin",
    project: "o/r",
    path: "b.js",
    checkout: null,
    ratio: 0.6,
  });
  assert.deepEqual(viewOf(record({ kind: "pin", project: "o/r", path: "b.js", checkout: "wt", ratio: null })).read().split, {
    kind: "pin",
    project: "o/r",
    path: "b.js",
    checkout: "wt",
    ratio: null,
  });
  assert.deepEqual(viewOf(record({ kind: "mirror", ratio: 0.35 })).read().split, { kind: "mirror", ratio: 0.35 });
});

test("a ratio outside the divider's range, or not a number, is dropped — the kind survives", () => {
  assert.equal(viewOf(record({ kind: "mirror", ratio: 5 })).read().split.ratio, null);
  assert.equal(viewOf(record({ kind: "mirror", ratio: 0.19 })).read().split.ratio, null);
  assert.equal(viewOf(record({ kind: "mirror", ratio: 0.81 })).read().split.ratio, null);
  assert.equal(viewOf(record({ kind: "mirror", ratio: "0.5" })).read().split.ratio, null);
  assert.equal(viewOf(record({ kind: "mirror", ratio: 0.2 })).read().split.ratio, 0.2);
  assert.equal(viewOf(record({ kind: "mirror", ratio: 0.8 })).read().split.ratio, 0.8);
});

test("a pin without a file, an unknown kind, or a non-object is no slot", () => {
  for (const bad of [
    { kind: "pin", path: "b.js" },
    { kind: "pin", project: "o/r" },
    { kind: "pin", project: 1, path: "b.js" },
    { kind: "group", id: "x" },
    [{ kind: "mirror" }],
    "mirror",
    7,
    null,
  ]) {
    assert.equal(viewOf(record(bad)).read().split, null, JSON.stringify(bad));
  }
  assert.equal(viewOf(JSON.stringify({ v: 1 })).read().split, null, "absent is null, not undefined");
});

test("a non-string checkout on a pin reads as the primary", () => {
  assert.equal(viewOf(record({ kind: "pin", project: "o/r", path: "b.js", checkout: 3 })).read().split.checkout, null);
});

// The column list (ADR-0051 §8, columns amendment) is window ids only: any
// other entry drops, and a value that is not a list is "no columns".
test("columns reads as a list of strings, or null", () => {
  assert.deepEqual(viewOf(JSON.stringify({ v: 1, columns: ["a", 2, "b"] })).read().columns, ["a", "b"]);
  assert.equal(viewOf(JSON.stringify({ v: 1, columns: "x" })).read().columns, null);
  assert.equal(viewOf(JSON.stringify({ v: 1 })).read().columns, null, "absent is null, not undefined");
});

const readColumns = (columns) => viewOf(JSON.stringify({ v: 1, columns })).read().columns;

// Rows (ADR-0051 §8, rows amendment): a column is a list of ids; its other
// entries drop, and a column that is neither a list nor an id drops.
test("columns reads a grid of ids, next to the flat list stored before rows", () => {
  assert.deepEqual(readColumns([["a", 1, "b"], ["c"]]), [["a", "b"], ["c"]]);
  assert.deepEqual(readColumns(["a", ["b", "c"], 3, { x: 1 }]), ["a", ["b", "c"]]);
});

test("columnDir reads right or down, anything else is null", () => {
  const read = (columnDir) => viewOf(JSON.stringify({ v: 1, columnDir })).read().columnDir;
  assert.equal(read("down"), "down");
  assert.equal(read("right"), "right");
  assert.equal(read("up"), null);
  assert.equal(viewOf(JSON.stringify({ v: 1 })).read().columnDir, null, "absent is null, not undefined");
});

test("font reads as an integer from 10 to 28, anything else is null", () => {
  const read = (font) => viewOf(JSON.stringify({ v: 1, font })).read().font;
  assert.equal(read(10), 10);
  assert.equal(read(28), 28);
  assert.equal(read(9), null);
  assert.equal(read(29), null);
  assert.equal(read(12.5), null);
  assert.equal(read("12"), null);
  assert.equal(viewOf(JSON.stringify({ v: 1 })).read().font, null, "absent is null, not undefined");
});

test("keys reads on or off, anything else is null", () => {
  const read = (keys) => viewOf(JSON.stringify({ v: 1, keys })).read().keys;
  assert.equal(read("on"), "on");
  assert.equal(read("off"), "off");
  assert.equal(read("auto"), null);
  assert.equal(read(true), null);
  assert.equal(viewOf(JSON.stringify({ v: 1 })).read().keys, null, "absent is null, not undefined");
});

// The startup-command and relaunch settings are gone: an old record's
// `command` and `relaunch` are not read, and the next write leaves them out.
test("a legacy command and relaunch are dropped on read and on the next patch", () => {
  let written = null;
  useStorage({
    getItem: () => JSON.stringify({ v: 1, command: "htop", relaunch: true, keys: "on" }),
    setItem: (_key, value) => {
      written = JSON.parse(value);
    },
  });
  assert.equal("command" in WBView.read(), false);
  assert.equal("relaunch" in WBView.read(), false);
  WBView.patch({ keys: "on" });
  assert.equal("command" in written, false);
  assert.equal("relaunch" in written, false);
  assert.equal(written.keys, "on", "the other fields survive");
});

const readFields = (fields) => viewOf(JSON.stringify({ v: 1, ...fields })).read();

// A record an older build wrote may hold a tab of another shape: only a tab
// that names its file comes back, and `active` is a string or null.
test("tabs read as the file tabs the shell stored; active as a string or null", () => {
  const tab = { project: "o/r", path: "a.md", title: "a.md", kind: "markdown", checkout: null };
  const stored = readFields({ tabs: [tab, { ...tab, path: 3 }, { ...tab, kind: undefined }, "a.md", null], active: "file:o/r:a.md" });
  assert.deepEqual(stored.tabs, [tab]);
  assert.equal(stored.active, "file:o/r:a.md");
  assert.deepEqual(readFields({ tabs: "a.md", active: 4 }).tabs, []);
  assert.equal(readFields({ active: 4 }).active, null);
});

const tabs = (consoleTabs) => viewOf(JSON.stringify({ v: 1, consoleTabs })).read().consoleTabs;

// A console tab (ADR-0037 §3d) is read with its grid. One stored before the
// grid is a grid of its one console, with no id: the store gives it the id it
// had. A grid of another shape drops the tab.
test("a console tab is read with its grid, and one stored before the grid is a grid of its console", () => {
  assert.deepEqual(tabs([{ id: "console:a-2", deskId: "a", title: "t", grid: [["a", "b"], ["c"]] }]), [
    { id: "console:a-2", deskId: "a", title: "t", grid: [["a", "b"], ["c"]] },
  ]);
  assert.deepEqual(tabs([{ deskId: "a", title: "t" }]), [{ id: null, deskId: "a", title: "t", grid: [["a"]] }]);
  assert.deepEqual(tabs([{ id: "x", deskId: "a", title: "t", grid: [[]] }]), []);
  assert.deepEqual(tabs([{ id: "x", deskId: "a", title: "t", grid: [["a", 3]] }]), []);
});

const notify = (fields) => viewOf(JSON.stringify({ v: 1, ...fields })).read().notify;

// "Notify me in this browser" is on only when the record holds a stored `true`.
test("the notification switch is read strictly: only a stored true is on", () => {
  assert.equal(notify({ notify: true }), true);
  for (const value of [false, "true", 1, null, {}]) assert.equal(notify({ notify: value }), false, String(value));
  assert.equal(notify({}), false, "absent is off");
});
