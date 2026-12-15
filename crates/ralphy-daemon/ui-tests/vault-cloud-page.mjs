// The vault modal over a vault whose `vault.state` carries `cloud`, for the
// tests of the cloud row (wb-vault-cloud.test.mjs) and the cloud conflict card
// (wb-vault-cloud-conflict.test.mjs).
import { after } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell } from "./harness.mjs";

const VAULT_ID = "0b8c6f3e-2d4a-4f6b-9c1e-7a5d3b2e1f00";

after(() => {
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

export const tick = () => new Promise((r) => { setImmediate(r); });

export const cloudOf = (extra) => ({
  available: true,
  vault_space: true,
  vault_id: VAULT_ID,
  state: "none",
  sent_at: null,
  error: null,
  ...extra,
});

export const minutesAgo = (n) => new Date(Date.now() - n * 60000).toISOString();

// The modal open over a vault whose `vault.state` carries `cloud`; `send` answers `vault.cloud.send`.
export async function page(cloud, send = fixture("vault.cloud.send")) {
  const loaded = loadShell();
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const row = loadComponent("wbVaultCloud", { from: loaded }).scope;
  const conflict = loadComponent("wbVaultCloudConflict", { from: loaded }).scope;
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
  return { row, conflict, calls, gate, modals: loaded.state.$store.modals };
}

// The expression of `attr` in the tag `text`.
export const bound = (text, attr) => {
  const m = text.match(new RegExp(`${attr}="([^"]*)"`, "u"));
  assert.ok(m, `no ${attr} in ${text}`);
  return m[1];
};
