// Unit tests for the conflict choice (assets/ui/wb-vault-conflict.ts).
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, partMarkup } from "./harness.mjs";
import { WBMonaco } from "../assets/ui/wb-monaco.ts";
import { PART, REAL_MONACO, bindingOf, opened, sentTo } from "./vault-page.mjs";

after(() => {
  Object.assign(WBMonaco, REAL_MONACO);
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

test("an unmerged vault asks to pick one side", async () => {
  const page = await opened({
    "vault.sides": fixture("vault.sides"),
    "vault.pick": fixture("vault.pick"),
  });
  await page.conflict.check();
  assert.equal(page.conflict.choosing(), true);
  const labels = page.conflict.sides.map((side) => page.conflict.sideLabel(side));
  assert.deepEqual(labels, ["This branch", "Merged branch"]);
  assert.equal(page.conflict.countText(page.conflict.sides[0]), "1 file · 0 secrets");
  await page.conflict.pick(page.conflict.sides[1]);
  assert.deepEqual(sentTo(page.calls, "vault.pick"), [
    { repo: "o/r", side: "theirs" },
  ]);
  assert.equal(page.conflict.choosing(), false);
  assert.equal(page.conflict.hasPicked(), true);
});

// The box of each side: the markup inside the `x-for` of the sides.
function sideBox() {
  const choice = partMarkup(PART).match(/<div class="vault-choice"[^>]*>([\s\S]*?)<\/template>/u);
  assert.ok(choice, `no .vault-choice card in ${PART}`);
  assert.match(choice[1], /<template x-for="side in sides"/u);
  return choice[1];
}

test("a changed vault shows two boxes, and Keep this sends the side", async () => {
  const page = await opened({
    "vault.state": fixture("vault.state--changed"),
    "vault.sides": fixture("vault.sides--changed"),
    "vault.pick": { status: "ok", picked: "saved", state: "open" },
  });
  await page.conflict.check();
  assert.equal(page.conflict.choosing(), true);
  assert.match(sideBox(), /<span[^>]*x-text="sideLabel\(side\)"/u);
  const labels = page.conflict.sides.map((side) => page.conflict.sideLabel(side));
  assert.deepEqual(labels, ["File on disk", "Last saved by Ralphy"]);
  assert.equal(page.conflict.countText(page.conflict.sides[1]), "1 file · 0 secrets");
  assert.equal(bindingOf("Keep this", "@click"), "pick(side)");
  await page.conflict.pick(page.conflict.sides[1]);
  assert.deepEqual(sentTo(page.calls, "vault.pick"), [{ repo: "o/r", side: "saved" }]);
});

test("a deleted vault shows Restore, which sends the saved side", async () => {
  const page = await opened({
    "vault.state": fixture("vault.state--gone"),
    "vault.sides": fixture("vault.sides--changed"),
    "vault.pick": { status: "ok", picked: "saved", state: "open" },
  });
  await page.conflict.check();
  assert.equal(page.conflict.choosing(), false, "a deleted vault shows no two boxes");
  assert.equal(page.conflict.restoreShown(), true);
  const notice = partMarkup(PART).match(
    /<div class="vault-notice"[^>]*x-show="restoreShown\(\)"[^>]*>\s*<span[^>]*>([^<]*)<\/span>/u,
  );
  assert.ok(notice, "no notice of a deleted vault");
  assert.equal(notice[1], "⚠ The vault file was deleted.");
  assert.equal(bindingOf("Restore", "@click"), "restore()");
  await page.conflict.restore();
  assert.deepEqual(sentTo(page.calls, "vault.pick"), [{ repo: "o/r", side: "saved" }]);
});

test("a merge conflict shows the same two boxes", async () => {
  const page = await opened({ "vault.sides": fixture("vault.sides") });
  await page.conflict.check();
  assert.equal(page.conflict.choosing(), true);
  const keep = sideBox().match(/<button\b[^>]*>Keep this<\/button>/gu) ?? [];
  assert.equal(keep.length * page.conflict.sides.length, 2, "two Keep this buttons");
  const labels = page.conflict.sides.map((side) => page.conflict.sideLabel(side));
  assert.deepEqual(labels, ["This branch", "Merged branch"]);
});

test("a vault without a conflict offers no side", async () => {
  const page = await opened({ "vault.sides": { status: "ok", conflict: false, sides: [] } });
  await page.conflict.check();
  assert.equal(page.conflict.choosing(), false);
});

test("a pick waits while an earlier other side is kept", async () => {
  const page = await opened({
    "vault.sides": fixture("vault.sides"),
    "vault.other": fixture("vault.other"),
    "vault.discard": fixture("vault.discard"),
  });
  await page.conflict.check();
  assert.equal(page.conflict.pickBlocked(), true);
  await page.conflict.discard();
  assert.equal(page.conflict.pickBlocked(), false);
  assert.equal(sentTo(page.calls, "vault.discard").length, 1);
});

test("an item only in the other side has copy into the vault", async () => {
  const page = await opened({
    "vault.other": fixture("vault.other"),
    "vault.copy": fixture("vault.copy"),
  });
  await page.conflict.check();
  const items = page.conflict.otherItems();
  assert.deepEqual(items.map((item) => page.conflict.itemText(item)), [
    "config/app.env · 13 bytes",
    "deploy-key · secret",
  ]);
  assert.equal(page.conflict.copyBlocked(), false);
  assert.match(partMarkup(PART), /@click="copy\(item\)"[^>]*>Copy into the vault<\/button>/u);
  await page.conflict.copy(items[0]);
  await page.conflict.copy(items[1]);
  assert.deepEqual(sentTo(page.calls, "vault.copy"), [
    { repo: "o/r", path: "config/app.env" },
    { repo: "o/r", secret: "deploy-key" },
  ]);
});

test("the other side of another identity shows no copy", async () => {
  const page = await opened({
    "vault.sides": fixture("vault.sides"),
    "vault.other": fixture("vault.other--closed"),
  });
  await page.conflict.check();
  assert.equal(page.conflict.otherClosed(), true);
  assert.equal(page.conflict.otherOpens(), false);
  assert.equal(page.conflict.copyBlocked(), true);
  assert.equal(page.conflict.hasOther(), true, "Discard shows while the vault is closed");
  assert.equal(page.conflict.pickBlocked(), true);
});

test("a failed read of the sides says why", async () => {
  const page = await opened({ "vault.other": fixture("vault.other--closed") });
  await page.conflict.check();
  assert.deepEqual(page.conflict.sides, []);
  assert.notEqual(page.conflict.error, "");
});

test("a failed read of the other side keeps the pick blocked and says why", async () => {
  let reads = 0;
  const page = await opened({
    "vault.sides": fixture("vault.sides"),
    "vault.other": () => {
      reads += 1;
      return reads === 1 ? fixture("vault.other") : { status: "error", message: "no reply" };
    },
  });
  await page.conflict.check();
  await page.conflict.check();
  assert.equal(page.conflict.pickBlocked(), true);
  assert.notEqual(page.conflict.error, "");
});

test("the right password clears the ask for it and shows the sides", async () => {
  const again = {
    status: "error",
    failure: {
      domain: "daemon",
      code: "vault-password-again",
      text: { cause: "The vault on this computer needs its password again." },
    },
  };
  let granted = false;
  const page = await opened({
    "vault.state": () => ({ ...fixture("vault.state"), granted }),
    "vault.open": () => {
      granted = true;
      return { ...fixture("vault.open"), granted };
    },
    "vault.sides": () => (granted ? fixture("vault.sides") : again),
    "vault.other": () => (granted ? { status: "ok", other: false } : again),
  });
  await page.conflict.check();
  assert.equal(page.store.state, "needs-password");
  assert.equal(page.conflict.shown(), false, "the password form asks, not this card");
  page.dialog.password = "the right password";
  const sent = [];
  const { dispatchEvent } = globalThis.window;
  globalThis.window.dispatchEvent = (event) => sent.push(event.type);
  try {
    await page.dialog.submitOpen();
  } finally {
    globalThis.window.dispatchEvent = dispatchEvent;
  }
  assert.deepEqual(sent, ["workbench:vault-unlocked"]);
  assert.match(partMarkup(PART), /x-data="wbVaultConflict"[^>]*@workbench:vault-unlocked\.window="read\(\)"/u);
  await page.conflict.read();
  assert.equal(page.conflict.errorShown(), false);
  assert.equal(page.conflict.choosing(), true, "a conflict hidden by the password shows");
});
