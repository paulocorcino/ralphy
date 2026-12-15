// Unit tests for the cloud row of the vault modal (assets/ui/wb-vault-cloud.ts). Node runs no
// Alpine over the markup, so a test reads a binding from the part and runs it on the scope.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, valueIn } from "./harness.mjs";

const PART = "wb-vault-dialog.part.html";
const VAULT_ID = "0b8c6f3e-2d4a-4f6b-9c1e-7a5d3b2e1f00";

after(() => {
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

const tick = () => new Promise((r) => { setImmediate(r); });

const cloudOf = (extra) => ({
  available: true,
  vault_id: VAULT_ID,
  state: "none",
  sent_at: null,
  error: null,
  ...extra,
});

const minutesAgo = (n) => new Date(Date.now() - n * 60000).toISOString();

// The modal open over a vault whose `vault.state` carries `cloud`; `send` answers `vault.cloud.send`.
async function page(cloud, send = fixture("vault.cloud.send")) {
  const loaded = loadShell();
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const row = loadComponent("wbVaultCloud", { from: loaded }).scope;
  const calls = [];
  const gate = { release: () => {} };
  const replies = {
    "vault.state": { ...fixture("vault.state"), cloud },
    "vault.list": fixture("vault.list"),
  };
  loaded.window.WBDaemon.observe = async (verb, payload) => {
    calls.push({ verb, payload });
    if (verb === "vault.cloud.exclude") return fixture("vault.cloud.exclude");
    if (verb === "vault.cloud.pick") return fixture("vault.cloud.pick");
    if (verb === "vault.cloud.send") {
      await new Promise((r) => { gate.release = r; });
      return send;
    }
    return replies[verb] ?? { status: "error", message: "no reply" };
  };
  globalThis.WBDaemon = loaded.window.WBDaemon;
  loaded.state.$store.projects.setOpen("o/r");
  dialog.openVault();
  await tick();
  await tick();
  return { row, calls, gate, modals: loaded.state.$store.modals };
}

const sectionMarkup = () => {
  const html = partMarkup(PART);
  const m = html.match(/<section class="[^"]*\bvault-cloud\b[^"]*"([^>]*)>([\s\S]*?)<\/section>/u);
  assert.ok(m, `no cloud row in ${PART}`);
  return { open: m[1], body: m[2] };
};

const bound = (text, attr) => {
  const m = text.match(new RegExp(`${attr}="([^"]*)"`, "u"));
  assert.ok(m, `no ${attr} in the cloud row`);
  return m[1];
};

const isShown = (row) => Boolean(valueIn(row, bound(sectionMarkup().open, "x-show")));
const rowText = (row) => valueIn(row, bound(sectionMarkup().body.match(/<p\b[^>]*>/u)[0], "x-text"));

test("the vault modal hides the cloud row without a provider", async () => {
  const { row } = await page(cloudOf({ available: false, vault_id: null }));
  assert.equal(isShown(row), false);
});

test("the vault modal shows when the vault was sent", async () => {
  const { row } = await page(cloudOf({ state: "sent", sent_at: minutesAgo(3) }));
  assert.equal(isShown(row), true);
  assert.equal(rowText(row), "Sent 3 minutes ago");
});

test("send now sends the vault and shows it is pending", async () => {
  const now = new Date().toISOString();
  const answer = { status: "ok", cloud: cloudOf({ state: "sent", sent_at: now }) };
  const { row, calls, gate } = await page(cloudOf(), answer);
  const click = bound(sectionMarkup().body.match(/<button\b[^>]*>/u)[0], "@click");
  const running = valueIn(row, click);
  await tick();
  const sent = calls.filter((c) => c.verb === "vault.cloud.send");
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0].payload, { repo: "o/r" });
  assert.match(rowText(row), /^Sending/u);
  gate.release();
  await running;
  assert.equal(rowText(row), "Sent a moment ago");
});

test("the vault modal shows a failed send with its reason", async () => {
  const { row } = await page(cloudOf({ state: "failed", error: "The storage is full." }));
  assert.equal(rowText(row), "Failed: The storage is full.");
});

test("the vault modal says since when a change is pending", async () => {
  const since = "2026-12-14T09:00:00Z";
  const { row } = await page(cloudOf({ state: "sent", sent_at: minutesAgo(90), pending_since: since }));
  assert.equal(rowText(row), `Pending since ${new Date(since).toLocaleString()}`);
});

test("the vault modal excludes its checkout from sending", async () => {
  const { row, calls } = await page(cloudOf({ vault_space: true }));
  const box = sectionMarkup().body.match(/<input\b[^>]*>/u)[0];
  assert.equal(Boolean(valueIn(row, bound(box, ":checked"))), false);
  await valueIn(row, bound(box, "@change"));
  const sent = calls.filter((c) => c.verb === "vault.cloud.exclude");
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0].payload, { repo: "o/r", excluded: true });
  assert.equal(Boolean(valueIn(row, bound(box, ":checked"))), true);
  assert.equal(rowText(row), "This vault is not sent.");
});

const TWO = [
  { version: "v-7", host: "laptop", created: "2026-12-12T10:00:00Z" },
  { version: "v-8", host: "desktop", created: "2026-12-13T11:30:00Z" },
];

const conflictMarkup = () => {
  const m = sectionMarkup().body.match(/<div\b[^>]*vault-cloud-conflict[\s\S]*/u);
  assert.ok(m, "no conflict block in the cloud row");
  return m[0];
};

test("the vault modal shows a conflict with both versions", async () => {
  const { row } = await page(cloudOf({ state: "sent", conflict: TWO }));
  const block = conflictMarkup();
  assert.equal(Boolean(valueIn(row, bound(block.match(/<div\b[^>]*>/u)[0], "x-show"))), true);
  const versions = valueIn(row, bound(block.match(/<template\b[^>]*>/u)[0], "x-for").replace(/^.* in /u, ""));
  assert.equal(versions.length, 2);
  const label = bound(block.match(/<span\b[^>]*x-text[^>]*>/u)[0], "x-text");
  const text = versions.map((v) => valueIn(row, label.replace("item", JSON.stringify(v)))).join("|");
  assert.match(text, /laptop/u);
  assert.match(text, /desktop/u);
  assert.match(text, /2026/u);
});

test("keep this version asks then picks it", async () => {
  const { row, calls, modals } = await page(cloudOf({ state: "sent", conflict: TWO }));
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
