// Unit tests for Restore and Restore to (assets/ui/wb-vault-restore.ts).
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";
import { WBMonaco } from "../assets/ui/wb-monaco.ts";
import { REAL_MONACO, sentTo, viewed } from "./vault-page.mjs";

after(() => {
  Object.assign(WBMonaco, REAL_MONACO);
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

test("restore shows its target and asks first", async () => {
  const page = await viewed({
    "vault.read": fixture("vault.read"),
    "vault.restore": (payload) => {
      const target = payload.target ?? "config/app.env";
      const reply = payload.confirm === true ? "vault.restore" : "vault.restore--confirm";
      return { ...fixture(reply), target };
    },
  });
  page.answers.confirms.push(false);
  await page.restore.restore();
  assert.equal(page.asked.confirms.length, 1);
  assert.match(page.asked.confirms[0].message, /config\/app\.env/u);
  assert.equal(sentTo(page.calls, "vault.restore").length, 1);
  assert.equal(sentTo(page.calls, "vault.restore")[0].confirm, undefined);
  await page.restore.restore();
  const sent = sentTo(page.calls, "vault.restore");
  assert.equal(sent.at(-1).confirm, true);
  assert.equal(sent.at(-1).overwrite, undefined);
  assert.equal(page.restore.done, "Restored to config/app.env.");
  page.answers.confirms.push(false);
  page.answers.prompt = "copies/app.env";
  await page.restore.restoreTo();
  assert.match(page.asked.confirms.at(-1).message, /“copies\/app\.env”/u);
});

test("restore to sends the typed path as the target", async () => {
  const page = await viewed({
    "vault.read": fixture("vault.read"),
    "vault.restore": fixture("vault.restore--confirm"),
  });
  page.answers.confirms.push(false);
  page.answers.prompt = "copies/app.env";
  await page.restore.restoreTo();
  assert.equal(page.asked.prompts.length, 1);
  assert.equal(sentTo(page.calls, "vault.restore")[0].target, "copies/app.env");
});

test("restore over an existing file shows the difference and asks again", async () => {
  const page = await viewed({
    "vault.read": fixture("vault.read"),
    "vault.restore": (payload) => {
      if (payload.overwrite === true) return fixture("vault.restore");
      return payload.confirm === true
        ? fixture("vault.restore--overwrite")
        : fixture("vault.restore--confirm");
    },
  });
  await page.restore.restore();
  assert.equal(page.asked.confirms.length, 2);
  const [, second] = page.asked.confirms;
  assert.match(second.message, /^“config\/app\.env” exists/u);
  assert.match(second.message, /- TOKEN=edited/u);
  assert.match(second.message, /\+ TOKEN=new/u);
  assert.equal(second.danger, true);
  assert.equal(sentTo(page.calls, "vault.restore").at(-1).overwrite, true);
});

test("a restore that the second confirmation refuses writes nothing", async () => {
  const page = await viewed({
    "vault.read": fixture("vault.read"),
    "vault.restore": (payload) =>
      payload.confirm === true
        ? fixture("vault.restore--overwrite")
        : fixture("vault.restore--confirm"),
  });
  page.answers.confirms.push(true, false);
  await page.restore.restore();
  assert.equal(page.asked.confirms.length, 2);
  assert.equal(sentTo(page.calls, "vault.restore").some((p) => p.overwrite === true), false);
  assert.equal(page.restore.done, "");
});
