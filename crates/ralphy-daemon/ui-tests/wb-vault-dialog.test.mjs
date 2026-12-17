// Unit tests for assets/ui/wb-vault-dialog.ts and wb-vault-store.ts: the vault
// button of the FILES bar, the vault modal and the store `vault` behind it.
// Node runs no Alpine over the markup, so a test reads a binding from the part
// and runs it on the component's scope, as Alpine would.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";

const PART = "wb-vault-dialog.part.html";

const tick = () => new Promise((r) => { setImmediate(r); });

// One page with the files and the vault dialog, the project `o/r` open, and a
// daemon that answers each vault verb with `replies[verb]`. `calls` keeps
// every verb and payload the page sent; `dispatched` every `$dispatch` of the
// files.
function page(replies = {}) {
  const loaded = loadShell();
  const dispatched = [];
  const magics = { $dispatch: (name) => dispatched.push(name) };
  const files = loadComponent("wbFiles", { from: loaded, magics }).scope;
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const calls = [];
  loaded.window.WBDaemon.observe = (verb, payload) => {
    calls.push({ verb, payload });
    return Promise.resolve(replies[verb] ?? { status: "error", message: "no reply" });
  };
  loaded.state.$store.projects.setOpen("o/r");
  return { files, dialog, calls, dispatched, window: loaded.window };
}

// The modal open, the store holding the `vault.state` reply `state`.
async function shownWith(state, replies = {}) {
  const p = page({ "vault.state": state, ...replies });
  p.dialog.openVault();
  await tick();
  return p;
}

// The value of attribute `attr` on the first tag of `html` that matches `tag`.
function attrOf(html, tag, attr) {
  const found = html.match(tag);
  assert.ok(found, `no tag ${tag} in the markup`);
  const value = found[0].match(new RegExp(`\\s${attr.replaceAll(".", "\\.")}="([^"]*)"`, "u"));
  assert.ok(value, `the tag ${found[0]} has no ${attr}`);
  return value[1];
}

// The `<section>` of the modal with class `cls`: its `x-show` and its inner markup.
function section(cls) {
  const html = partMarkup(PART);
  const m = html.match(new RegExp(`<section class="[^"]*\\b${cls}\\b[^"]*"([^>]*)>([\\s\\S]*?)</section>`, "u"));
  assert.ok(m, `no section ${cls} in ${PART}`);
  const show = m[1].match(/x-show="([^"]*)"/u);
  assert.ok(show, `the section ${cls} has no x-show`);
  return { show: show[1], body: m[2] };
}

// The autocomplete hints of the fields of the section with class `cls`.
const fillHints = (cls) => section(cls).body.match(/autocomplete="[^"]*"/gu) ?? [];
const shown = (dialog, cls) => Boolean(valueIn(dialog, section(cls).show));
const passwordFields = (body) => (body.match(/<input\b[^>]*type="password"[^>]*>/gu) ?? []).length;
// The foot button whose text is `label`, as its whole tag and text.
const footButton = (label) => {
  const m = partMarkup(PART).match(new RegExp(`<button\\b[^>]*>\\s*${label}\\s*</button>`, "u"));
  assert.ok(m, `no button ${label} in ${PART}`);
  return m[0];
};

test("the vault button opens the vault modal", async () => {
  const { files, dialog, calls, dispatched } = page({ "vault.state": fixture("vault.state--none") });
  const click = attrOf(partMarkup("wb-files.part.html"), /<button\b[^>]*>\s*<svg x-icon="'vault'">/u, "@click.stop");
  runIn(files, click);
  assert.deepEqual(dispatched, ["workbench:vault-open"]);
  const root = /<div class="vault-dialog"[^\n]*/u;
  runIn(dialog, attrOf(partMarkup(PART), root, "@workbench:vault-open.window"));
  await tick();
  const scrim = attrOf(partMarkup(PART), /<div class="modal-scrim"[^\n]*/u, "x-bind");
  const binding = valueIn(dialog, scrim);
  assert.equal(binding["x-show"].call(dialog), true, "the scrim shows the modal");
  assert.deepEqual(calls[0], { verb: "vault.state", payload: { repo: "o/r" } });
});

test("with no vault the modal offers to create one", async () => {
  const { dialog } = await shownWith(fixture("vault.state--none"));
  assert.equal(shown(dialog, "vault-create"), true);
  assert.equal(passwordFields(section("vault-create").body), 2);
  assert.equal(shown(dialog, "vault-open"), false);
  assert.equal(shown(dialog, "vault-list"), false);
  assert.equal(valueIn(dialog, attrOf(footButton("Create"), /<button\b[^>]*>/u, "x-show")), true);
});

test("create stays disabled until both passwords match and have 15 characters", async () => {
  const { dialog, calls } = await shownWith(fixture("vault.state--none"), {
    "vault.create": fixture("vault.create"),
  });
  const disabled = () => valueIn(dialog, attrOf(footButton("Create"), /<button\b[^>]*>/u, ":disabled"));
  const short = "correct-horse-1";
  dialog.password = short.slice(0, 14);
  dialog.confirm = short.slice(0, 14);
  assert.equal(disabled(), true, "14 characters");
  dialog.password = short;
  dialog.confirm = `${short.slice(0, 14)}2`;
  assert.equal(disabled(), true, "two different passwords");
  dialog.confirm = short;
  assert.equal(disabled(), false, "15 characters, the same twice");
  await dialog.submitCreate();
  const sent = calls.find((c) => c.verb === "vault.create");
  assert.deepEqual(sent.payload, { repo: "o/r", password: short, confirm: short });
  assert.equal(dialog.password, "", "the password is not kept after the request");
  assert.equal(shown(dialog, "vault-list"), true, "a new vault is open");
});

test("the create form ticks each password rule as it is met", () => {
  const { dialog } = page();
  const ticked = () => [dialog.lengthClass().met, dialog.matchClass().met];
  assert.deepEqual(ticked(), [false, false]);
  dialog.password = "fifteen-chars-ok";
  assert.deepEqual(ticked(), [true, false]);
  dialog.confirm = "fifteen-chars-ok";
  assert.deepEqual(ticked(), [true, true]);
  assert.equal(dialog.matchIcon(), "circle-check");
});

test("the create form shows the two warnings", () => {
  const text = section("vault-create").body.replaceAll(/<[^>]*>/gu, " ").replaceAll(/\s+/gu, " ");
  assert.match(text, /no way to recover a lost password/u);
  assert.match(text, /Anyone with a copy of the vault file can try passwords without limit/u);
});

test("a vault git tracks shows Remove from git, and after it Commit to finish", async () => {
  const { dialog, calls } = await shownWith({ ...fixture("vault.state"), tracked: true }, {
    "changes.untrack": { status: "ok" },
  });
  const git = section("vault-git");
  const line = () => valueIn(dialog, attrOf(git.body, /<span\b[^>]*>/u, "x-text"));
  const remove = footButton("Remove from git");
  const removeShown = () => valueIn(dialog, attrOf(remove, /<button\b[^>]*>/u, "x-show"));
  assert.equal(shown(dialog, "vault-git"), true);
  assert.equal(line(), "⚠ This vault is saved in git.");
  assert.equal(removeShown(), true);
  runIn(dialog, attrOf(remove, /<button\b[^>]*>/u, "@click"));
  await tick();
  assert.deepEqual(calls.at(-1), {
    verb: "changes.untrack",
    payload: { repo: "o/r", paths: [".ralphy.vault"] },
  });
  assert.equal(shown(dialog, "vault-git"), true);
  assert.equal(line(), "✓ Removed from git. Commit to finish.");
  assert.equal(removeShown(), false);
});

test("a vault git does not track shows no git line", async () => {
  const { dialog } = await shownWith(fixture("vault.state"));
  assert.equal(dialog.$store.vault.state, "open");
  assert.equal(shown(dialog, "vault-git"), false);
});

test("a closed vault asks for the password", async () => {
  const closed = { status: "ok", state: "closed" };
  const { dialog, calls } = await shownWith(closed, {
    "vault.open": fixture("vault.open--wrong-password"),
  });
  assert.equal(shown(dialog, "vault-open"), true);
  assert.equal(passwordFields(section("vault-open").body), 1);
  assert.equal(shown(dialog, "vault-create"), false);
  assert.equal(valueIn(dialog, attrOf(footButton("Open"), /<button\b[^>]*>/u, "x-show")), true);
  dialog.password = "correct-horse-vault-closed";
  await dialog.submitOpen();
  assert.deepEqual(calls.at(-1).payload, { repo: "o/r", password: "correct-horse-vault-closed" });
  assert.equal(dialog.$store.vault.error, "The password does not open this vault.");
  assert.equal(dialog.password, "");
  assert.equal(shown(dialog, "vault-open"), true, "a wrong password leaves it closed");
});

test("a click on the vault file at the root opens the vault modal, not a tab", () => {
  const { files, window } = page();
  const opened = [];
  window.dispatchEvent = (e) => opened.push(e.type === "workbench:vault-open" ? "vault" : e.type);
  const root = { title: "", parent: null };
  files.openFile({ title: ".ralphy.vault", parent: root, data: {} });
  assert.deepEqual(opened, ["vault"]);
  assert.equal(files.$store.tabs.tabs.length, 1, "no tab opened");
});

test("an open vault shows an empty list", async () => {
  const { dialog } = await shownWith(fixture("vault.state"));
  const list = section("vault-list");
  assert.equal(shown(dialog, "vault-list"), true);
  const empty = list.body.match(/<p class="vault-empty" x-show="([^"]*)">([^<]*)<\/p>/u);
  assert.ok(empty, "the list has an empty text");
  assert.equal(valueIn(dialog, empty[1]), true);
  assert.match(empty[2], /no files yet/u);
});

test("a browser saves the vault password under the project, and fills it to open", async () => {
  const { dialog } = await shownWith(fixture("vault.state"));
  const html = partMarkup(PART);
  const account = html.match(/<input class="vault-account"[^>]*>/gu) ?? [];
  assert.equal(account.length, 1, "one user name for every password field");
  assert.match(account[0], /autocomplete="username"/u);
  assert.equal(valueIn(dialog, attrOf(account[0], /.*/u, ":value")), "Ralphy vault · o/r");
  assert.deepEqual(fillHints("vault-create"), ['autocomplete="new-password"', 'autocomplete="new-password"']);
  assert.deepEqual(fillHints("vault-open"), ['autocomplete="current-password"']);
  const check = html.match(/<div class="vault-check"[\s\S]*?<\/div>\s*<\/div>/u);
  assert.ok(check, "no check form");
  assert.match(check[0], /autocomplete="current-password"/u);
});
