// Unit tests for the record of uses of the vault modal (assets/ui/wb-vault-uses.ts), and the
// shared replies of the verbs of the CLI. Node runs no Alpine over the markup, so a test reads
// a binding from the part and runs it on the scope of the component, with the `x-for` variable.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, valueIn } from "./harness.mjs";

const PART = "wb-vault-dialog.part.html";

after(() => {
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

const tick = () => new Promise((r) => { setImmediate(r); });

const withRecord = (scope, record) =>
  new Proxy(scope, {
    has: (target, key) => key === "record" || Reflect.has(target, key),
    get: (target, key) => (key === "record" ? record : Reflect.get(target, key)),
  });

// One page with the vault dialog and the record section, the project `o/r` open and its
// vault open, and a daemon that answers `vault.secrets` with `secrets`.
async function page(secrets) {
  const loaded = loadShell();
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const uses = loadComponent("wbVaultUses", { from: loaded }).scope;
  const replies = {
    "vault.state": fixture("vault.state"),
    "vault.list": fixture("vault.list"),
    "vault.secrets": secrets,
  };
  loaded.window.WBDaemon.observe = (verb) =>
    Promise.resolve(replies[verb] ?? { status: "error", message: "no reply" });
  globalThis.WBDaemon = loaded.window.WBDaemon;
  loaded.state.$store.projects.setOpen("o/r");
  dialog.openVault();
  await tick();
  await tick();
  uses.sync();
  await tick();
  return { uses };
}

// The markup of the record section.
const sectionMarkup = () => {
  const html = partMarkup(PART);
  const m = html.match(/<section class="[^"]*\bvault-uses\b[^"]*"[\s\S]*?\n *<\/section>/u);
  assert.ok(m, `no record section in ${PART}`);
  return m[0];
};

// The text the span of class `cls` shows for `record`.
const shownText = (uses, cls, record) => {
  const span = sectionMarkup().match(new RegExp(`<span class="${cls}"[^>]*x-text="([^"]*)"`, "u"));
  assert.ok(span, `no span ${cls} in the record section`);
  return valueIn(withRecord(uses, record), span[1]);
};

test("the record of uses shows secret program time and origin", async () => {
  const reply = fixture("vault.secrets--uses");
  const { uses } = await page(reply);
  assert.equal(uses.records.length, reply.uses.length);
  assert.ok(uses.records.length > 0, "the fixture holds a use");
  for (const record of uses.records) {
    assert.equal(shownText(uses, "vault-use-secret", record), "api");
    assert.equal(shownText(uses, "vault-use-command", record), "node build.js");
    assert.match(shownText(uses, "vault-use-time", record), /10\/12\/2026/u);
    assert.equal(shownText(uses, "vault-use-origin", record), "From a terminal");
  }
  const fromConsole = { ...uses.records[0], origin: "console-7", program: "", args: [], verb: "set" };
  assert.equal(shownText(uses, "vault-use-origin", fromConsole), "From console-7");
  assert.equal(shownText(uses, "vault-use-command", fromConsole), "Set from the command line");
});

test("a shell use shows in the record of uses with its profile", async () => {
  const reply = fixture("vault.secrets--uses");
  const shell = { ...reply.uses[0], verb: "shell", program: "pwsh", args: [], profile: "prod" };
  const { uses } = await page({ ...reply, uses: [shell] });
  assert.equal(uses.records.length, 1, "the shell use reads");
  const [record] = uses.records;
  assert.equal(shownText(uses, "vault-use-secret", record), "api");
  assert.equal(shownText(uses, "vault-use-command", record), "pwsh · profile prod");
  const bare = { ...record, program: "" };
  assert.equal(shownText(uses, "vault-use-command", bare), "Shell from the command line · profile prod");
});

test("a vault no command has used shows the empty line", async () => {
  const { uses } = await page(fixture("vault.secrets"));
  assert.equal(uses.records.length, 0);
  assert.equal(uses.isEmpty(), true);
});

test("vault.show: text fields have their values, a hidden field has none", () => {
  const reply = fixture("vault.show");
  assert.equal(reply.status, "ok");
  const [user, value] = reply.secret.fields;
  assert.equal(user.value, "ana");
  assert.equal(user.variable, "API_USER");
  assert.equal(value.kind, "hidden");
  assert.equal(value.value, null);
  assert.equal(value.variable, "API_VALUE");
});

test("vault.env: each variable has its name, its value and whether it is hidden", () => {
  const reply = fixture("vault.env");
  assert.equal(reply.status, "ok");
  for (const variable of reply.env) {
    assert.deepEqual(Object.keys(variable).toSorted(), ["hidden", "name", "value"]);
  }
  assert.deepEqual(
    reply.env.filter((v) => v.hidden).map((v) => v.name),
    ["API_VALUE"],
  );
});

test("vault.set: the reply is the secret with its new text value", () => {
  const reply = fixture("vault.set");
  assert.equal(reply.status, "ok");
  assert.equal(reply.secret.fields.find((f) => f.name === "user").value, "bea");
  assert.equal(reply.secret.fields.find((f) => f.name === "value").value, null);
});
