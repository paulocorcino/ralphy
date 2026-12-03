// The menu and mounted tree key share the delete gesture and confirmation.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";

const mac = process.argv.includes("stage4-mac");
if (mac) Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
const { page, mountedTreeOptions, FILES_REF } = await import("./wb-files-fixture.mjs");
const { deleteEntries } = await import("../assets/ui/wb-delete.ts");

const entry = (path, isFolder = false) => ({ path, title: path.split("/").at(-1), isFolder });

test("menu and mounted delete keys share targets, protections and confirmation", async () => {
  const { files, window, shell } = page();
  const document = globalThis.document;
  files.$store.projects.setOpen(FILES_REF);
  const options = mountedTreeOptions(files, window, document);
  const root = { title: "root", parent: null, data: {}, isSelected: () => false };
  let selected = [];
  const tree = { getSelectedNodes: (stop) => (assert.equal(stop, true), selected) };
  const node = (path, picked = false, folder = false) => {
    let parent = root;
    for (const title of path.split("/").slice(0, -1)) parent = { title, parent, data: { folder: true } };
    return { title: path.split("/").at(-1), parent, data: { folder },
      children: folder ? [] : null, isSelected: () => picked, tree };
  };
  const a = node("a.txt", true);
  const src = node("src", true, true);
  const child = node("src/child.txt", true);
  const other = node("c.txt");
  const sent = [];
  window.WB = { emit: (action, detail) => sent.push({ action, ...detail }) };
  let items;
  shell.$store.tabs.renderMenu = (_x, _y, rows) => (items = rows);
  const key = (row, init = {}) => options.keydown({ tree, node: row, event: { key: "Delete", ...init } });
  const menu = (row) => {
    files.showMenu(0, 0, row);
    const item = items.find((candidate) => candidate.label?.startsWith("Delete"));
    item.run();
    return item.label;
  };
  const emitted = (run) => {
    sent.length = 0;
    run();
    return [...sent];
  };
  const expected = (entries) => [{ action: "delete", project: FILES_REF, entries }];
  selected = [a, src];
  assert.equal(menu(a), "Delete 2 items");
  assert.deepEqual(sent, expected([entry("a.txt"), entry("src", true)]));
  for (const [row, entries] of [
    [a, [entry("a.txt"), entry("src", true)]],
    [other, [entry("c.txt")]],
    [child, [entry("src", true)]],
  ]) {
    if (row === child) selected = [src]; // Wunderbaum's stopOnParents drops the child.
    const fromMenu = emitted(() => menu(row));
    const fromKey = emitted(() => assert.equal(key(row), false));
    assert.deepEqual(fromMenu, expected(entries));
    assert.deepEqual(fromKey, fromMenu);
  }
  selected = [a, src];
  const fromKey = emitted(() => key(a))[0];
  const writes = [];
  const messages = { askInShell: () => Promise.resolve(false), flash: () => {} };
  const aim = { repo: FILES_REF, aimed: (payload) => ({ ...payload, checkout: "topic" }) };
  const realDaemon = globalThis.WBDaemon;
  globalThis.WBDaemon = { write: (verb, payload) => (writes.push([verb, payload]), Promise.resolve({})) };
  try {
    await deleteEntries(fromKey, aim, messages);
    assert.deepEqual(writes, []);
    messages.askInShell = () => Promise.resolve(true);
    await deleteEntries(fromKey, aim, messages);
    assert.deepEqual(writes, [
      ["file.delete", { repo: FILES_REF, path: "a.txt", checkout: "topic" }],
      ["file.delete", { repo: FILES_REF, path: "src", checkout: "topic" }],
    ]);
  } finally { globalThis.WBDaemon = realDaemon; }

  for (const bad of [root, ...[".git", ".GIT/config", ".ralphy", ".ralphy/notes/x.note", "src/.RaLpHy/x"].map((path) => node(path, true))]) {
    selected = [a, bad];
    for (const row of [a, bad]) {
      assert.deepEqual(emitted(() => menu(row)), []);
      assert.deepEqual(emitted(() => assert.equal(key(row), undefined)), []);
    }
  }
  selected = [a, src];
  const plain = emitted(() => assert.equal(key(a), false));
  assert.deepEqual(plain, expected([entry("a.txt"), entry("src", true)]));
  const chord = emitted(() => assert.equal(key(a, { key: "Backspace", metaKey: true }), mac ? false : undefined));
  assert.deepEqual(chord, mac ? plain : []);
  for (const init of [
    { ctrlKey: true }, { altKey: true }, { shiftKey: true }, { metaKey: true },
    { key: "Backspace" }, { key: "Backspace", metaKey: true, shiftKey: true },
    { key: "F2" }, { key: "Enter" },
  ]) assert.deepEqual(emitted(() => assert.equal(key(a, init), undefined)), []);
  assert.deepEqual(emitted(() => assert.equal(key(null), undefined)), []);

  const realElement = globalThis.Element;
  class Field {
    constructor(kind) { this.kind = kind; }
    closest(selector) {
      return selector.split(",").map((part) => part.trim()).includes(this.kind) ? this : null;
    }
  }
  globalThis.Element = Field;
  try {
    for (const kind of ["input", "textarea", "[contenteditable]"]) {
      assert.deepEqual(emitted(() => assert.equal(key(a, { target: new Field(kind) }), undefined)), []);
    }
    assert.deepEqual(emitted(() => assert.equal(key(a, { target: new Field("div") }), false)), plain);
  } finally { globalThis.Element = realElement; }

  if (!mac) {
    execFileSync(process.execPath, ["--input-type=module", "-e",
      `Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true }); await import(${JSON.stringify(import.meta.url)});`,
      "stage4-mac"], { stdio: "pipe", timeout: 30000 });
  }
});
