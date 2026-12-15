// The cloud storage reply the daemon's test pins in `fixtures/api-cloud-storage.json`: the
// fields Settings reads. A field renamed in the daemon fails its Rust test first, then here.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

test("api-cloud-storage: the reply has this daemon's provider and connection, and the peers", () => {
  const reply = fixture("api-cloud-storage");
  assert.equal(reply.local.provider, "google-drive");
  assert.equal(reply.local.connection.state, "connected");
  assert.equal(typeof reply.local.connection.account, "string");
  assert.equal(typeof reply.local.vault_space, "boolean");
  assert.deepEqual(
    reply.peers.map((p) => p.cloud.state),
    ["served", "own-connection", "sent-by", "no-answer", "update"],
  );
  for (const peer of reply.peers) {
    assert.equal(typeof peer.daemon_id, "string");
    assert.equal(typeof peer.name, "string");
    assert.equal("connection" in peer, false, "a peer row has no connection of its own");
  }
  const [served, , sentBy] = reply.peers;
  assert.equal(typeof served.cloud.vault_space, "boolean");
  const vault = served.cloud.vaults[0];
  assert.equal(typeof vault.folder, "string");
  assert.equal(typeof vault.state, "string");
  assert.equal(typeof vault.sent_at, "string");
  assert.ok("error" in vault);
  assert.equal(typeof sentBy.cloud.main, "string");
});

test("api-cloud-storage-space: the reply is the switch of the vault space", () => {
  assert.equal(fixture("api-cloud-storage-space").vault_space, true);
});

test("api-cloud-storage-connect: the reply is the connection, with the code to type", () => {
  const reply = fixture("api-cloud-storage-connect");
  assert.equal(reply.state, "waiting");
  assert.equal(typeof reply.user_code, "string");
  assert.equal(typeof reply.verify_url, "string");
});

test("api-cloud-storage-disconnect: the reply is the connection, disconnected", () => {
  assert.equal(fixture("api-cloud-storage-disconnect").state, "disconnected");
});

test("api-cloud-storage-copies: each copy has its label, its first host and its versions", () => {
  const copy = fixture("api-cloud-storage-copies").copies[0];
  assert.equal(typeof copy.copy, "string");
  assert.equal(typeof copy.label.folder, "string");
  assert.equal(typeof copy.origin_host, "string");
  const version = copy.versions[0];
  assert.equal(typeof version.version, "string");
  assert.equal(typeof version.host, "string");
  assert.equal(version.head, true);
});

test("api-cloud-storage-install: the reply names the vault file and the backup", () => {
  const reply = fixture("api-cloud-storage-install");
  assert.equal(typeof reply.installed, "string");
  assert.equal(reply.backup, null);
});

test("api-cloud-storage-open: the reply lists the entries of the opened copy", () => {
  const entry = fixture("api-cloud-storage-open").entries[0];
  assert.equal(typeof entry.path, "string");
  assert.equal(typeof entry.state, "string");
  assert.equal(typeof entry.size, "number");
});

test("api-cloud-storage-restore-entry: the reply says whether the entry was written", () => {
  const reply = fixture("api-cloud-storage-restore-entry");
  assert.equal(reply.restored, true);
  assert.equal(reply.ask, null);
  assert.equal(typeof reply.target, "string");
});

test("api-cloud-storage-delete: the reply counts the deleted objects", () => {
  assert.equal(typeof fixture("api-cloud-storage-delete").deleted, "number");
});
