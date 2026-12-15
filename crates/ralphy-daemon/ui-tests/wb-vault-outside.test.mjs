// Unit tests for "Add a file from this computer" in the vault modal
// (assets/ui/wb-vault-outside.ts), and for the modal of a project on a peer.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, valueIn } from "./harness.mjs";

const PART = "wb-vault-dialog.part.html";
const PEER_REPO = "01ARZ3NDEKTSV4RRFFQ69G5FAV/o/r";
const AGAIN = "the vault on this computer needs its password again";
const OLDER = "Ralphy on WSL is older and cannot open this vault";
const PEER_REFUSAL = {
  status: "error",
  message: `${OLDER}. Upgrade Ralphy on WSL.`,
  failure: {
    domain: "daemon",
    code: "vault-peer-older",
    text: { cause: OLDER, remedy: "Upgrade Ralphy on WSL." },
  },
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

test("a vault open on another computer asks for its password here", async () => {
  const state = { status: "ok", state: "open", gitattributes: true, warnings: [], granted: false };
  const opened = { status: "ok", state: "open", entries: [], granted: true };
  const p = await page({
    "vault.state": state,
    "vault.open": opened,
    "vault.list": { ...fixture("vault.list"), granted: true },
  }, PEER_REPO);
  assert.equal(p.store.state, "needs-password");
  assert.equal(p.dialog.showOpen(), true);
  assert.equal(p.dialog.showList(), false);
  assert.equal(
    p.dialog.openNote(),
    "The vault is open on the other computer. Enter its password to use it from this computer.",
  );
  assert.equal(p.outside.visible(), false);
  p.dialog.password = "correct-horse-battery";
  await p.dialog.submitOpen();
  await settle();
  assert.equal(p.store.state, "open");
  assert.equal(p.dialog.showList(), true);
  assert.deepEqual(p.calls.map((c) => c.verb), ["vault.state", "vault.open", "vault.list"]);
  assert.equal(p.calls[1].payload.repo, PEER_REPO);
});

test("a verb the other computer refuses without the password asks for it again", async () => {
  const again = {
    status: "error",
    message: AGAIN,
    failure: { domain: "daemon", code: "vault-password-again", text: { cause: AGAIN } },
  };
  const p = await page({ ...openVault(), "vault.list": again }, PEER_REPO);
  assert.equal(p.store.state, "needs-password");
  assert.equal(p.dialog.showOpen(), true);
  assert.equal(p.store.error, "The vault on this computer needs its password again.");
});

test("the picker of a project on a peer lists the files of the peer", async () => {
  const p = await page(openVault(), PEER_REPO);
  await p.outside.begin();
  const listed = p.calls.filter((c) => c.verb === "dir.list");
  assert.equal(listed.length, 1);
  assert.equal(listed[0].payload.files, true);
  assert.equal(listed[0].payload.daemon, "01ARZ3NDEKTSV4RRFFQ69G5FAV");
  assert.equal(listed[0].payload.repo, PEER_REPO);
});

test("an older peer is named with the advice to upgrade it", async () => {
  const older = {
    status: "error",
    message: `${OLDER}. Upgrade Ralphy on WSL.`,
    failure: {
      domain: "daemon",
      code: "vault-peer-older",
      text: { cause: OLDER, remedy: "Upgrade Ralphy on WSL." },
    },
  };
  const p = await page({ "vault.state": older }, PEER_REPO);
  assert.equal(
    p.store.error,
    "Ralphy on WSL is older and cannot open this vault. Upgrade Ralphy on WSL.",
  );
  assert.equal(p.dialog.showCreate(), false);
  assert.equal(p.dialog.showOpen(), false);
  assert.equal(p.dialog.showList(), false);
  const section = partMarkup(PART).match(/<section[^>]*x-data="wbVaultOutside"[^>]*x-show="([^"]*)"/u);
  assert.ok(section, "the picker section has an x-show");
  assert.equal(valueIn(p.outside, section[1]), false);
});

// An older peer refuses every vault verb, so the conflict card's own reads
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

test("the path above the list opens each of its folders", async () => {
  const p = await page(openVault());
  await p.outside.begin();
  assert.deepEqual(p.outside.crumbs().map((c) => c.name), ["/", "home", "me"]);
  await p.outside.openCrumb(p.outside.crumbs()[1]);
  assert.equal(p.calls.filter((c) => c.verb === "dir.list").at(-1).payload.path, "/home/");
});

test("Up, Down and Enter open a folder, then add a file", async () => {
  const p = await page(openVault());
  await p.outside.begin();
  p.outside.down();
  p.outside.down();
  assert.equal(p.outside.rows()[p.outside.active].label, "notes/");
  await p.outside.enter();
  assert.deepEqual(labels(p.outside), ["..", "deep.env"]);
  assert.equal(p.outside.active, -1, "a new folder starts with no active row");
  p.outside.down();
  p.outside.down();
  p.outside.down();
  assert.equal(p.outside.active, 1, "Down stops at the last row");
  await p.outside.enter();
  const added = p.calls.filter((c) => c.verb === "vault.add");
  assert.deepEqual(added.map((c) => c.payload.path), ["/home/me/notes/deep.env"]);
});

test("each row has its icon, and a file already in the vault says Added", async () => {
  const p = await page(openVault());
  await p.outside.begin();
  p.store.entries = ["/home/me/key.pem"];
  const shown = p.outside.rows().map((row) => [row.label, p.outside.rowIcon(row), p.outside.rowMark(row)]);
  assert.deepEqual(shown, [
    ["..", "arrow-up", "Up one folder"],
    ["notes/", "folder", ""],
    ["key.pem", "file", "Added"],
    ["token.env", "file", ""],
  ]);
});

test("an empty vault says how to add a file of the project and of another folder", async () => {
  const p = await page(openVault());
  p.store.entries = [];
  assert.equal(p.outside.waysShown(), true);
  const part = partMarkup(PART);
  assert.match(part, /In the file tree, right-click a file\. Then click “Add to vault”\./u);
  const ways = part.slice(part.indexOf('class="vault-ways"'), part.indexOf('class="sec-card vault-pick"'));
  assert.match(ways, /<button class="head-act" @click="begin\(\)"/u);
  await p.outside.begin();
  assert.equal(p.outside.waysShown(), false, "the picker takes the place of the two lines");
  p.outside.cancel();
  p.store.entries = ["/home/me/key.pem"];
  assert.equal(p.outside.waysShown(), false, "a vault with files does not show them");
});
