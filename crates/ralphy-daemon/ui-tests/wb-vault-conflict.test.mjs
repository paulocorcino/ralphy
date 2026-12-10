// Unit tests for the conflict choice (assets/ui/wb-vault-conflict.ts).
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, partMarkup } from "./harness.mjs";
import { WBMonaco } from "../assets/ui/wb-monaco.ts";
import { PART, REAL_MONACO, opened, sentTo } from "./vault-page.mjs";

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
  assert.equal(page.conflict.unmerged(), true);
  const labels = page.conflict.sides.map((side) => page.conflict.sideLabel(side));
  assert.deepEqual(labels, ["Ours", "Theirs"]);
  assert.equal(page.conflict.sideText(page.conflict.sides[0]), "1 file and 0 secrets.");
  await page.conflict.pick(page.conflict.sides[1]);
  assert.deepEqual(sentTo(page.calls, "vault.pick"), [
    { repo: "o/r", side: "theirs" },
  ]);
  assert.equal(page.conflict.unmerged(), false);
  assert.equal(page.conflict.hasPicked(), true);
});

test("a vault without a conflict offers no side", async () => {
  const page = await opened({ "vault.sides": { status: "ok", conflict: false, sides: [] } });
  await page.conflict.check();
  assert.equal(page.conflict.unmerged(), false);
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
