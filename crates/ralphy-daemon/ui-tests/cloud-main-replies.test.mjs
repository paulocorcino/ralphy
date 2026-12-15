// The replies a peer gives its main daemon, which the daemon's tests pin in
// `fixtures/api-cloud-storage-main-*.json`: daemons of later versions read these fields, so a
// field renamed in the daemon fails its Rust test first, then here.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

const VAULT_FIELDS = [
  "repo",
  "checkout",
  "rel",
  "folder",
  "remote",
  "vault_id",
  "size",
  "hash",
  "state",
  "sent_at",
  "error",
  "last_version",
  "sent_hash",
  "pending_since",
];

test("the replies a main daemon reads from a peer keep their fields", () => {
  const list = fixture("api-cloud-storage-main-vaults");
  assert.equal(typeof list.vault_space, "boolean");
  assert.equal(typeof list.own_connection, "boolean");
  assert.equal(typeof list.host, "string");
  assert.ok("main" in list, "the vault list names the holder of the claim");
  assert.ok(list.main === null || typeof list.main === "string", String(list.main));
  assert.ok(Array.isArray(list.vaults));
  const vault = list.vaults[0];
  for (const field of VAULT_FIELDS) {
    assert.ok(field in vault, `the vault list names ${field}`);
  }
  assert.equal(vault.rel, "");
  assert.equal(vault.checkout, null);
  assert.ok(["none", "sent", "pending", "failed"].includes(vault.state), vault.state);
  assert.ok(
    vault.pending_since === null || typeof vault.pending_since === "string",
    String(vault.pending_since),
  );

  const bytes = fixture("api-cloud-storage-main-vault");
  for (const field of ["vault_id", "hash", "bytes"]) {
    assert.equal(typeof bytes[field], "string", field);
  }

  assert.equal(fixture("api-cloud-storage-main-result").state, "sent");
});

test("the reply of a cloud claim keeps its fields", () => {
  const claim = fixture("api-cloud-storage-main");
  assert.equal(typeof claim.held_by, "string");
});
