// The vault replies the daemon's tests pin in `fixtures/vault.*.json`: the fields the
// vault dialog reads. A field renamed in the daemon fails its Rust test first, then here.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture } from "./harness.mjs";

test("vault.state: an open vault names its state, its entries and the attributes line", () => {
  const reply = fixture("vault.state");
  assert.equal(reply.status, "ok");
  assert.equal(reply.state, "open");
  assert.ok(Array.isArray(reply.entries));
  assert.equal(typeof reply.gitattributes, "boolean");
});

test("vault.state: a checkout without a vault says none and lists no entries", () => {
  const reply = fixture("vault.state--none");
  assert.equal(reply.status, "ok");
  assert.equal(reply.state, "none");
  assert.equal(reply.gitattributes, false);
  assert.equal(reply.entries, undefined);
});

test("vault.create: a new vault is open", () => {
  const reply = fixture("vault.create");
  assert.equal(reply.status, "ok");
  assert.equal(reply.state, "open");
});

test("vault.open: an opened vault lists the paths of its entries", () => {
  const reply = fixture("vault.open");
  assert.equal(reply.status, "ok");
  assert.equal(reply.state, "open");
  assert.ok(Array.isArray(reply.entries));
});

test("vault.open: a wrong password is a catalog failure with a message to show", () => {
  const reply = fixture("vault.open--wrong-password");
  assert.equal(reply.status, "error");
  assert.equal(reply.failure.domain, "daemon");
  assert.equal(reply.failure.code, "vault-wrong-password");
  assert.equal(reply.message, reply.failure.text.cause);
  assert.ok(!reply.message.includes("correct-horse"), "the reply never holds a password");
});

test("vault.attributes: the reply says the binary line is in .gitattributes", () => {
  const reply = fixture("vault.attributes");
  assert.equal(reply.status, "ok");
  assert.equal(reply.gitattributes, true);
});

test("vault.check: a right answer says right", () => {
  const reply = fixture("vault.check");
  assert.equal(reply.status, "ok");
  assert.equal(reply.right, true);
});

test("vault.check: a wrong answer is an ok reply that says it is not right", () => {
  const reply = fixture("vault.check--wrong");
  assert.equal(reply.status, "ok");
  assert.equal(reply.right, false);
});

test("vault.password: the vault stays open with its new password", () => {
  const reply = fixture("vault.password");
  assert.equal(reply.status, "ok");
  assert.equal(reply.state, "open");
});
