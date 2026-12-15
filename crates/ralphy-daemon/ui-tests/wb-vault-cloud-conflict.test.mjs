// Unit tests for the cloud conflict card of the vault modal
// (assets/ui/wb-vault-cloud-conflict.ts). Node runs no Alpine over the markup, so a test reads a
// binding from the part and runs it on the scope.
import { test } from "node:test";
import assert from "node:assert/strict";
import { partMarkup, valueIn } from "./harness.mjs";
import { bound, cloudOf, page } from "./vault-cloud-page.mjs";

const PART = "wb-vault-dialog.part.html";

const TWO = [
  { version: "v-7", host: "laptop", created: "2026-12-12T10:00:00Z" },
  { version: "v-8", host: "desktop", created: "2026-12-13T11:30:00Z" },
];

const conflictMarkup = () => {
  const m = partMarkup(PART).match(/<section class="[^"]*\bvault-cloud-conflict\b[\s\S]*?<\/section>/u);
  assert.ok(m, "no cloud conflict block in the vault modal");
  return m[0];
};

test("the vault modal shows a conflict with both versions", async () => {
  const { conflict: row } = await page(cloudOf({ state: "sent", conflict: TWO }));
  const block = conflictMarkup();
  assert.equal(Boolean(valueIn(row, bound(block.match(/<section\b[^>]*>/u)[0], "x-show"))), true);
  const versions = valueIn(row, bound(block.match(/<template\b[^>]*>/u)[0], "x-for").replace(/^.* in /u, ""));
  assert.equal(versions.length, 2);
  const label = bound(block.match(/<span\b[^>]*x-text[^>]*>/u)[0], "x-text");
  const text = versions.map((v) => valueIn(row, label.replace("item", JSON.stringify(v)))).join("|");
  assert.match(text, /laptop/u);
  assert.match(text, /desktop/u);
  assert.match(text, /2026/u);
});

test("keep this version asks then picks it", async () => {
  const { conflict: row, calls, modals } = await page(cloudOf({ state: "sent", conflict: TWO }));
  const asked = [];
  let answer = false;
  modals.askConfirm = (o) => (asked.push(o), Promise.resolve(answer));
  const click = bound(conflictMarkup().match(/<button\b[^>]*>/u)[0], "@click").replace(
    "item",
    JSON.stringify(TWO[1]),
  );
  await valueIn(row, click);
  assert.equal(asked.length, 1);
  assert.match(asked[0].message, /deleted/u);
  assert.equal(calls.filter((c) => c.verb === "vault.cloud.pick").length, 0);
  answer = true;
  await valueIn(row, click);
  const picks = calls.filter((c) => c.verb === "vault.cloud.pick");
  assert.equal(picks.length, 1);
  assert.deepEqual(picks[0].payload, { repo: "o/r", version: "v-8" });
});
