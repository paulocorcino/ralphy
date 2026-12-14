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
  assert.ok(Array.isArray(reply.peers));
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
