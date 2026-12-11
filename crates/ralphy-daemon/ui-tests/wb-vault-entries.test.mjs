// Unit tests for the vault entries in the ADE: the "Add to vault" row of the
// file tree menu, the mark of a file in the vault, and the entry list of the
// vault modal (assets/ui/wb-vault-entries.ts). Node runs no Alpine over the
// markup, so a test reads a binding from the part and runs it on the scope of
// the component, with the loop variable of its `x-for`, as Alpine would.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { treeMenu } from "../assets/ui/wb-files-menu.ts";

const PART = "wb-vault-dialog.part.html";

after(() => {
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

const tick = () => new Promise((r) => { setImmediate(r); });

// The scope with the name `name` bound to `value`, as an `x-for` binds its variable.
const withLocal = (scope, name, value) =>
  new Proxy(scope, {
    has: (target, key) => key === name || Reflect.has(target, key),
    get: (target, key) => (key === name ? value : Reflect.get(target, key)),
  });

// One page with the files, the vault dialog and the entry list, the project
// `o/r` open, and a daemon that answers each verb with `replies[verb]`.
// `calls` keeps every verb and payload the page sent; `tree` is the level
// each `tree.list` answers.
function page(replies = {}, tree = []) {
  const loaded = loadShell();
  const magics = { $dispatch: () => {} };
  const files = loadComponent("wbFiles", { from: loaded, magics }).scope;
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const entries = loadComponent("wbVaultEntries", { from: loaded }).scope;
  const calls = [];
  loaded.window.WBDaemon.observe = (verb, payload) => {
    calls.push({ verb, payload });
    if (verb === "tree.list") return Promise.resolve({ status: "ok", entries: tree });
    return Promise.resolve(replies[verb] ?? { status: "error", message: "no reply" });
  };
  globalThis.WBDaemon = loaded.window.WBDaemon;
  loaded.state.$store.projects.setOpen("o/r");
  return { files, dialog, entries, calls, store: loaded.state.$store };
}

// The modal open over a vault that is open and keeps `list`.
async function opened(list, replies = {}) {
  const p = page({ "vault.state": fixture("vault.state"), "vault.list": list, ...replies });
  p.dialog.openVault();
  await tick();
  await tick();
  return p;
}

// The `<li class="vault-entry">` of the list: the markup of one row.
const rowMarkup = () => {
  const row = partMarkup(PART).match(/<li class="vault-entry">([\s\S]*?)<\/li>/u);
  assert.ok(row, `no entry row in ${PART}`);
  return row[1];
};

// The text a span of class `cls` in the row shows for `entry`.
function rowText(entries, entry, cls) {
  const span = rowMarkup().match(new RegExp(`<span class="${cls}"[^>]*x-text="([^"]*)"`, "u"));
  assert.ok(span, `no span ${cls} in the row`);
  return valueIn(withLocal(entries, "entry", entry), span[1]);
}

// The attribute `attr` of the first button of `html` whose text is `label`.
function buttonAttr(html, label, attr) {
  const button = html.match(
    new RegExp(`<button\\b([^>]*title="${label}"[^>]*|[^>]*(?=>\\s*${label}\\s*</button>))>`, "u"),
  );
  assert.ok(button, `no button ${label}`);
  const value = button[1].match(new RegExp(`${attr.replace(".", "\\.")}="([^"]*)"`, "u"));
  assert.ok(value, `the button ${label} has no ${attr}`);
  return value[1];
}

const sectionMarkup = () => {
  const found = partMarkup(PART).match(/<section class="[^"]*vault-entry-list[^"]*"[^>]*>([\s\S]*?)<\/section>/u);
  assert.ok(found, `no entry list section in ${PART}`);
  return found[1];
};

test("add to vault is in the menu of a file and not of a folder", async () => {
  const { calls, store } = page({ "vault.add": fixture("vault.add") });
  const menu = { isFolder: (n) => Boolean(n.folder), relPath: (n) => n?.rel ?? "", $store: store };
  const rows = (node) => treeMenu(menu, node).filter((r) => r.label === "Add to vault");
  assert.equal(rows({ rel: "config/app.env", folder: false, startEditTitle() {} }).length, 1);
  assert.equal(rows({ rel: "config", folder: true, startEditTitle() {} }).length, 0);
  assert.equal(rows({ rel: ".git/config", folder: false, startEditTitle() {} }).length, 0);
  assert.equal(rows({ rel: ".ralphy/notes.md", folder: false, startEditTitle() {} }).length, 0);
  assert.equal(rows(null).length, 0, "the empty space of the tree is the root, not a file");
  rows({ rel: "config/app.env", folder: false, startEditTitle() {} })[0].run();
  await tick();
  assert.deepEqual(calls.at(-1), {
    verb: "vault.add",
    payload: { repo: "o/r", path: "config/app.env" },
  });
});

test("the vault file has no row that renames, copies or moves it", () => {
  const { store } = page({});
  const menu = { isFolder: (n) => Boolean(n.folder), relPath: (n) => n?.rel ?? "", $store: store };
  const labels = (rel) => treeMenu(menu, { rel, folder: false }).map((r) => r.label);
  const vault = labels(".ralphy.vault");
  for (const label of ["Rename…", "Duplicate", "Move to…", "Add to vault"]) {
    assert.ok(!vault.includes(label), `the vault file offers ${label}`);
  }
  assert.ok(vault.includes("Open") && vault.includes("Delete"));
  assert.ok(labels("sub/.ralphy.vault").includes("Rename…"), "only the root file is the vault");
});

test("a file in the vault has the tree mark", async () => {
  const level = [
    { name: "app.env", dir: false },
    { name: "other.txt", dir: false },
  ];
  const replies = { "vault.state": fixture("vault.state"), "vault.list": fixture("vault.list") };
  const { files, dialog } = page(replies, level);
  dialog.openVault();
  await tick();
  await tick();
  const rows = await files.fetchTreeLevel("config");
  assert.deepEqual(
    rows.map((r) => [r.title, r.classes]),
    [
      ["app.env", "wb-vault"],
      ["other.txt", undefined],
    ],
  );
});

test("the entry list shows path state and the time of the last version", async () => {
  const list = fixture("vault.list--three");
  const { entries, store } = await opened(list);
  assert.equal(valueIn(entries, "shown()"), true);
  assert.equal(store.vault.list.length, 3);
  for (const entry of list.entries) {
    assert.equal(rowText(entries, entry, "vault-entry-path"), entry.path);
    assert.equal(rowText(entries, entry, "vault-entry-state").length > 0, entry.state !== "current");
    assert.match(rowText(entries, entry, "vault-entry-last"), /^\d{1,2} Dec 2026, \d\d:\d\d$/u);
  }
});

test("the view of a file takes the place of the list", async () => {
  const { entries, store } = await opened(fixture("vault.list--three"));
  assert.equal(entries.shown(), true);
  store.vault.viewed = fixture("vault.read");
  assert.equal(entries.shown(), false);
});

test("each state shows in the list", async () => {
  const list = fixture("vault.list--three");
  const { entries } = await opened(list);
  const [current, over, missing] = list.entries.map((e) => rowText(entries, e, "vault-entry-state"));
  assert.deepEqual(list.entries.map((e) => e.state), ["current", "over-limit", "missing"]);
  assert.match(over, /^Not saved: the file is too large or the vault is full\./u);
  assert.match(missing, /not on disk/iu);
  assert.equal(current, "", "a kept file shows no state word");
  assert.notEqual(over, missing);
  const binding = rowMarkup().match(/:class="([^"]*)"/u)[1];
  const care = (entry) => valueIn(withLocal(entries, "entry", entry), binding);
  assert.equal(care(list.entries[0]), "");
  assert.notEqual(care(list.entries[1]), "");
  assert.notEqual(care(list.entries[2]), "");
});

test("a tracked file shows the warning with add to gitignore", async () => {
  const { entries, calls } = await opened(fixture("vault.add"));
  const [warning] = entries.$store.vault.warnings;
  assert.deepEqual(warning, { kind: "tracked", path: "config/app.env" });
  const section = sectionMarkup();
  const scope = withLocal(entries, "warning", warning);
  const line = section.match(/<p class="sec-note vault-warning" x-text="([^"]*)"/u);
  assert.match(valueIn(scope, line[1]), /config\/app\.env is tracked by git/u);
  assert.equal(valueIn(scope, buttonAttr(section, "Add to \\.gitignore", "x-show")), true);
  assert.equal(
    valueIn(withLocal(entries, "warning", { kind: "vault-ignored" }), buttonAttr(section, "Add to \\.gitignore", "x-show")),
    false,
    "the other warning has no such button",
  );
  calls.length = 0;
  runIn(scope, buttonAttr(section, "Add to \\.gitignore", "@click"));
  await tick();
  assert.deepEqual(calls, [{ verb: "vault.ignore", payload: { repo: "o/r", path: "config/app.env" } }]);
});

test("the modal says how many earlier versions were dropped", async () => {
  const { entries } = await opened({ ...fixture("vault.list"), dropped: 3 });
  const dropped = sectionMarkup().match(/<p class="sec-note vault-dropped" x-show="([^"]*)" x-text="([^"]*)"/u);
  assert.ok(dropped, "the section has a dropped line");
  assert.equal(valueIn(entries, dropped[1]), true);
  assert.match(valueIn(entries, dropped[2]), /\b3 earlier versions were dropped/u);
  const none = await opened(fixture("vault.list"));
  assert.equal(valueIn(none.entries, dropped[1]), false, "no line when nothing was dropped");
});

test("remove takes an entry out and says the file stays on disk", async () => {
  const list = fixture("vault.list");
  const { entries, calls, store } = await opened(list, { "vault.remove": fixture("vault.remove") });
  const asked = [];
  let answer = false;
  store.modals.askConfirm = (opts) => {
    asked.push(opts);
    return Promise.resolve(answer);
  };
  const click = buttonAttr(rowMarkup(), "Remove", "@click");
  const scope = withLocal(entries, "entry", list.entries[0]);
  runIn(scope, click);
  await tick();
  assert.match(asked[0].message, /file stays on disk/u);
  assert.equal(calls.some((c) => c.verb === "vault.remove"), false, "a refusal removes nothing");
  answer = true;
  runIn(scope, click);
  await tick();
  assert.deepEqual(calls.at(-1), { verb: "vault.remove", payload: { repo: "o/r", path: "config/app.env" } });
  assert.deepEqual(store.vault.list, [], "the entry is out of the list");
});

test("add to gitignore on a tracked file offers to stop tracking it", async () => {
  const replies = {
    "vault.ignore": fixture("vault.ignore--tracked"),
    "changes.untrack": { status: "ok" },
  };
  const { entries, calls, store } = await opened(fixture("vault.add"), replies);
  const asked = [];
  let answer = false;
  store.modals.askConfirm = (opts) => {
    asked.push(opts);
    return Promise.resolve(answer);
  };
  const scope = withLocal(entries, "warning", store.vault.warnings[0]);
  const click = buttonAttr(sectionMarkup(), "Add to \\.gitignore", "@click");
  runIn(scope, click);
  await tick();
  await tick();
  assert.equal(asked.length, 1, "the modal asks before git stops tracking the file");
  assert.match(asked[0].message, /config\/app\.env is in \.gitignore now, but git still tracks it/u);
  assert.match(asked[0].message, /The file stays on disk\./u);
  assert.match(asked[0].message, /old commits still hold it/u);
  assert.equal(calls.some((c) => c.verb === "changes.untrack"), false, "a no stops nothing");
  answer = true;
  calls.length = 0;
  runIn(scope, click);
  await tick();
  await tick();
  await tick();
  assert.deepEqual(calls.map((c) => c.verb), ["vault.ignore", "changes.untrack", "vault.list"]);
  assert.deepEqual(calls[1].payload, { repo: "o/r", paths: ["config/app.env"] });
});

test("add to gitignore on a file git does not track asks nothing more", async () => {
  const replies = { "vault.ignore": fixture("vault.ignore") };
  const { entries, calls, store } = await opened(fixture("vault.add"), replies);
  let asked = 0;
  store.modals.askConfirm = () => {
    asked += 1;
    return Promise.resolve(true);
  };
  calls.length = 0;
  const scope = withLocal(entries, "warning", store.vault.warnings[0]);
  runIn(scope, buttonAttr(sectionMarkup(), "Add to \\.gitignore", "@click"));
  await tick();
  await tick();
  assert.equal(asked, 0);
  assert.deepEqual(calls.map((c) => c.verb), ["vault.ignore"]);
});

test("a refused stop of tracking shows its cause and reads no list", async () => {
  const replies = {
    "vault.ignore": fixture("vault.ignore--tracked"),
    "changes.untrack": fixture("changes.untrack--not-tracked"),
  };
  const { entries, calls, store } = await opened(fixture("vault.add"), replies);
  store.modals.askConfirm = () => Promise.resolve(true);
  calls.length = 0;
  const scope = withLocal(entries, "warning", store.vault.warnings[0]);
  runIn(scope, buttonAttr(sectionMarkup(), "Add to \\.gitignore", "@click"));
  await tick();
  await tick();
  await tick();
  assert.deepEqual(calls.map((c) => c.verb), ["vault.ignore", "changes.untrack"]);
  assert.match(store.vault.error, /git does not track config\/app\.env/iu);
});
