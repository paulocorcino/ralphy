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

test("vault.state: a vault file changed outside the daemon says changed, or gone", () => {
  for (const [reply, state] of [
    [fixture("vault.state--changed"), "changed"],
    [fixture("vault.state--gone"), "gone"],
  ]) {
    assert.equal(reply.status, "ok");
    assert.equal(reply.state, state);
    assert.equal(reply.entries, undefined);
    assert.equal(typeof reply.tracked, "boolean");
  }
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

test("vault.list: each entry has its path, state, last time and size; no content", () => {
  const reply = fixture("vault.list");
  assert.equal(reply.status, "ok");
  assert.equal(typeof reply.dropped, "number");
  assert.deepEqual(reply.warnings, []);
  for (const entry of reply.entries) {
    assert.deepEqual(Object.keys(entry).toSorted(), ["last", "path", "size", "state"]);
  }
});

test("vault.add: a tracked file comes back with the tracked warning and its path", () => {
  const reply = fixture("vault.add");
  assert.equal(reply.status, "ok");
  assert.deepEqual(reply.warnings, [{ kind: "tracked", path: "config/app.env" }]);
  assert.equal(reply.entries[0].path, "config/app.env");
});

test("vault.remove: the reply is the list without the entry", () => {
  const reply = fixture("vault.remove");
  assert.equal(reply.status, "ok");
  assert.deepEqual(reply.entries, []);
});

test("vault.ignore: the reply names the path added to .gitignore and whether git tracks it", () => {
  const reply = fixture("vault.ignore");
  assert.equal(reply.status, "ok");
  assert.equal(reply.ignored, "config/app.env");
  assert.equal(reply.tracked, false);
  assert.equal(fixture("vault.ignore--tracked").tracked, true);
});

/** The secrets of a vault reply: each field with its name, kind, variable, time and value. */
function assertSecrets(reply) {
  assert.equal(reply.status, "ok");
  for (const secret of reply.secrets) {
    assert.equal(typeof secret.name, "string");
    for (const field of secret.fields) {
      const keys = Object.keys(field).toSorted();
      assert.deepEqual(keys, ["env", "kind", "name", "set", "time", "value"]);
      if (field.kind === "hidden") assert.equal(field.value, null, "a list holds no hidden value");
    }
  }
}

test("vault.secrets: a text field has its value and a hidden field has none", () => {
  const reply = fixture("vault.secrets");
  assertSecrets(reply);
  const [user, value] = reply.secrets[0].fields;
  assert.equal(user.value, "ana");
  assert.equal(value.kind, "hidden");
  assert.equal(value.set, true);
});

test("vault.secret.save: the reply is the list of secrets", () => {
  assertSecrets(fixture("vault.secret.save"));
});

test("vault.reveal: the reply holds the value of one field", () => {
  const reply = fixture("vault.reveal");
  assert.equal(reply.status, "ok");
  assert.equal(typeof reply.value, "string");
});

test("vault.field.remove: the reply is the list without the field", () => {
  const reply = fixture("vault.field.remove");
  assertSecrets(reply);
  assert.deepEqual(
    reply.secrets[0].fields.map((field) => field.name),
    ["value"],
  );
});

test("vault.secret.remove: the reply is the list without the secret", () => {
  const reply = fixture("vault.secret.remove");
  assert.equal(reply.status, "ok");
  assert.deepEqual(reply.secrets, []);
});
test("vault.read: a text version comes as its text, with every version's hash, time and size", () => {
  const reply = fixture("vault.read");
  assert.equal(reply.status, "ok");
  assert.equal(reply.kind, "text");
  assert.equal(typeof reply.text, "string");
  assert.equal(reply.base64, undefined);
  assert.equal(reply.hash, reply.versions.at(-1).hash);
  for (const version of reply.versions) {
    assert.deepEqual(Object.keys(version).toSorted(), ["hash", "size", "time"]);
  }
});

test("vault.read: a binary version comes as its size, hash and dates, and base64 to download", () => {
  const reply = fixture("vault.read--binary");
  assert.equal(reply.kind, "binary");
  assert.equal(reply.text, undefined);
  assert.equal(typeof reply.base64, "string");
  assert.equal(typeof reply.size, "number");
  assert.equal(typeof reply.hash, "string");
  assert.ok(reply.versions.every((version) => typeof version.time === "string"));
});

test("vault.restore: without the confirmation nothing is written and the reply names the target", () => {
  const reply = fixture("vault.restore--confirm");
  assert.equal(reply.restored, false);
  assert.equal(reply.ask, "confirm");
  assert.equal(reply.target, "config/app.env");
});

test("vault.restore: over a file the reply asks again with the two texts", () => {
  const reply = fixture("vault.restore--overwrite");
  assert.equal(reply.restored, false);
  assert.equal(reply.ask, "overwrite");
  assert.equal(reply.difference.kind, "text");
  assert.notEqual(reply.difference.file, reply.difference.version);
});

test("vault.restore: a written restore names its target", () => {
  const reply = fixture("vault.restore");
  assert.equal(reply.restored, true);
  assert.equal(reply.ask, undefined);
  assert.equal(reply.target, "config/app.env.restored");
});

test("vault.sides: a merge conflict offers ours and theirs, with the paths and names of each", () => {
  const reply = fixture("vault.sides");
  assert.equal(reply.conflict, true);
  assert.deepEqual(
    reply.sides.map((side) => side.side),
    ["ours", "theirs"],
  );
  for (const side of reply.sides) {
    assert.deepEqual(Object.keys(side).toSorted(), ["entries", "opens", "secrets", "side"]);
  }
});

test("vault.sides: a vault changed outside offers the disk and the saved copy, with counts", () => {
  const reply = fixture("vault.sides--changed");
  assert.equal(reply.conflict, true);
  assert.deepEqual(
    reply.sides.map((side) => side.side),
    ["disk", "saved"],
  );
  for (const side of reply.sides) {
    const keys = ["entries", "modified", "opens", "secrets", "side"];
    assert.deepEqual(Object.keys(side).toSorted(), keys);
    assert.equal(typeof side.entries, "number");
    assert.equal(typeof side.secrets, "number");
  }
});

test("vault.pick: the reply names the picked side, the state and the files captured again", () => {
  const reply = fixture("vault.pick");
  assert.equal(reply.picked, "theirs");
  assert.equal(reply.state, "open");
  assert.equal(typeof reply.recaptured, "number");
});

test("vault.other: the items only the other side holds come as paths, sizes and names", () => {
  const reply = fixture("vault.other");
  assert.equal(reply.other, true);
  assert.equal(reply.opens, true);
  assert.deepEqual(Object.keys(reply.entries[0]).toSorted(), ["path", "size"]);
  assert.deepEqual(Object.keys(reply.secrets[0]), ["name"]);
});

test("vault.copy: the reply is what only the other side still holds", () => {
  const reply = fixture("vault.copy");
  assert.equal(reply.other, true);
  assert.deepEqual(reply.secrets, []);
});

test("vault.discard: the reply says the other side was deleted", () => {
  const reply = fixture("vault.discard");
  assert.equal(reply.discarded, true);
});

test("vault.cloud.send: the reply carries the cloud object of the send", () => {
  const reply = fixture("vault.cloud.send");
  assert.equal(reply.status, "ok");
  assert.equal(reply.cloud.available, true);
  assert.equal(reply.cloud.state, "sent");
  assert.equal(typeof reply.cloud.sent_at, "string");
  assert.equal(typeof reply.cloud.vault_space, "boolean");
  assert.equal(reply.cloud.excluded, false);
});

test("vault.cloud.exclude: the reply carries the cloud object with the exclusion", () => {
  const reply = fixture("vault.cloud.exclude");
  assert.equal(reply.status, "ok");
  assert.equal(reply.cloud.excluded, true);
  assert.equal(typeof reply.cloud.vault_space, "boolean");
});

test("vault.cloud.pick: the reply carries the cloud object with no conflict left", () => {
  const reply = fixture("vault.cloud.pick");
  assert.equal(reply.status, "ok");
  assert.deepEqual(reply.cloud.conflict, []);
  assert.equal(reply.cloud.state, "sent");
});
