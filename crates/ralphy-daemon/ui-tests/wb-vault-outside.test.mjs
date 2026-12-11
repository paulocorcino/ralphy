// Unit tests for "Add a file from this computer" in the vault modal
// (assets/ui/wb-vault-outside.ts), and for the modal of a project on a peer.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, valueIn } from "./harness.mjs";

const PART = "wb-vault-dialog.part.html";
const PEER_REPO = "01ARZ3NDEKTSV4RRFFQ69G5FAV/o/r";
const PEER_CAUSE = "the vault of a project on another computer is not available here yet";
const PEER_REFUSAL = {
  status: "error",
  message: PEER_CAUSE,
  failure: { domain: "daemon", code: "vault-on-a-peer", text: { cause: PEER_CAUSE } },
};

after(() => {
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => { setImmediate(r); });
};

const HOME = {
  status: "ok",
  start: "/home/me",
  dir: { path: "/home/me", root: null, added: false },
  entries: [{ name: "notes", repo: false, added: false }],
  files: ["key.pem", "token.env"],
  more: 0,
};

const NOTES = {
  status: "ok",
  dir: { path: "/home/me/notes", root: null, added: false },
  entries: [],
  files: ["deep.env"],
  more: 0,
};

// The modal over `repo`, with the vault state and every other verb answered
// by `replies`; a `dir.list` reply is a function of its payload.
async function page(replies, repo = "o/r") {
  const loaded = loadShell();
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const outside = loadComponent("wbVaultOutside", { from: loaded }).scope;
  const conflict = loadComponent("wbVaultConflict", { from: loaded }).scope;
  const calls = [];
  loaded.window.WBDaemon.observe = (verb, payload) => {
    calls.push({ verb, payload });
    const reply = replies[verb] ?? { status: "error", message: "no reply" };
    return Promise.resolve(typeof reply === "function" ? reply(payload) : reply);
  };
  globalThis.WBDaemon = loaded.window.WBDaemon;
  loaded.state.$store.projects.setOpen(repo);
  dialog.openVault();
  await settle();
  return { dialog, outside, conflict, calls, store: loaded.state.$store.vault };
}

const folders = (payload) => (payload.path === "/home/me/notes/" ? NOTES : HOME);

const openVault = () => ({
  "vault.state": fixture("vault.state"),
  "vault.list": fixture("vault.list"),
  "vault.add": fixture("vault.add"),
  "dir.list": folders,
});

const labels = (outside) => outside.rows().map((row) => row.label);

test("add a file from this computer lists files and folders", async () => {
  const p = await page(openVault());
  await p.outside.begin();
  const listed = p.calls.filter((c) => c.verb === "dir.list");
  assert.equal(listed.length, 1);
  assert.equal(listed[0].payload.files, true);
  assert.equal(listed[0].payload.path, undefined);
  assert.equal(listed[0].payload.daemon, undefined);
  assert.deepEqual(labels(p.outside), ["..", "notes/", "key.pem", "token.env"]);
  assert.equal(p.outside.text, "/home/me/");
  const folder = p.outside.rows().find((row) => row.label === "notes/");
  await p.outside.pick(folder);
  assert.equal(p.calls.filter((c) => c.verb === "dir.list").at(-1).payload.path, "/home/me/notes/");
  assert.deepEqual(labels(p.outside), ["..", "deep.env"]);
});

test("picking a file adds it with its absolute path", async () => {
  const p = await page(openVault());
  await p.outside.begin();
  assert.equal(p.outside.addBlocked(), true);
  await p.outside.pick(p.outside.rows().find((row) => row.label === "notes/"));
  await p.outside.pick(p.outside.rows().find((row) => row.label === "deep.env"));
  assert.equal(p.outside.text, "/home/me/notes/deep.env");
  assert.equal(p.outside.addBlocked(), false);
  await p.outside.add();
  const added = p.calls.filter((c) => c.verb === "vault.add");
  assert.equal(added.length, 1);
  assert.equal(added[0].payload.path, "/home/me/notes/deep.env");
  assert.equal(p.outside.picking, false);
});

test("the vault of a project on another computer is not available there yet", async () => {
  const p = await page({ "vault.state": PEER_REFUSAL }, PEER_REPO);
  assert.equal(p.store.error, "The vault of a project on another computer is not available here yet.");
  assert.equal(p.dialog.showCreate(), false);
  assert.equal(p.dialog.showOpen(), false);
  assert.equal(p.dialog.showList(), false);
  const section = partMarkup(PART).match(/<section[^>]*x-data="wbVaultOutside"[^>]*x-show="([^"]*)"/u);
  assert.ok(section, "the picker section has an x-show");
  assert.equal(valueIn(p.outside, section[1]), false);
  assert.deepEqual(p.calls.map((c) => c.verb), ["vault.state"]);
});

// Every vault verb is refused on a peer, so the conflict card's own reads
// fail for the cause the top of the modal already shows.
test("the modal of a project on another computer shows the cause once", async () => {
  const refused = { "vault.state": PEER_REFUSAL, "vault.sides": PEER_REFUSAL };
  const p = await page({ ...refused, "vault.other": PEER_REFUSAL }, PEER_REPO);
  await p.conflict.check();
  assert.equal(p.conflict.error, p.store.error);
  const card = partMarkup(PART).match(/<section[^>]*x-data="wbVaultConflict"[^>]*x-show="([^"]*)"/u);
  assert.ok(card, "the conflict card has an x-show");
  assert.equal(valueIn(p.conflict, card[1]), false, "the conflict card hides the same cause");
  // Control: a failure of the conflict card's own shows in the card.
  p.conflict.error = "The daemon did not answer.";
  assert.equal(valueIn(p.conflict, card[1]), true);
});

test("the picker says how many names the list left out", async () => {
  const cut = { ...HOME, more: 2, more_files: 5 };
  const p = await page({ ...openVault(), "dir.list": () => cut });
  await p.outside.begin();
  assert.equal(p.outside.hasMore(), true);
  assert.equal(p.outside.moreText(), "7 more not listed. Type to filter.");
  const line = partMarkup(PART).match(/x-show="(hasMore\(\))" x-text="(moreText\(\))"/u);
  assert.ok(line, "the picker shows the count");
  const whole = await page(openVault());
  await whole.outside.begin();
  assert.equal(whole.outside.hasMore(), false);
});
