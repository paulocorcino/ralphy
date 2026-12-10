// Unit tests for the secrets section of the vault modal (assets/ui/wb-vault-secrets.ts).
// Node runs no Alpine over the markup, so a test reads a binding from the part and
// runs it on the scope of the component, with the loop variables of its `x-for`.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";

const PART = "wb-vault-dialog.part.html";
const REVEALED = "correct-horse-vault-hidden-fixtures";

after(() => {
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
  delete globalThis.navigator;
});

const tick = () => new Promise((r) => { setImmediate(r); });

// The scope with each name of `locals` bound, as an `x-for` binds its variable.
const withLocals = (scope, locals) =>
  new Proxy(scope, {
    has: (target, key) => key in locals || Reflect.has(target, key),
    get: (target, key) => (key in locals ? locals[key] : Reflect.get(target, key)),
  });

// One page with the vault dialog and the secrets section, the project `o/r` open, the
// vault open, and a daemon that answers each verb with `replies[verb]`.
async function page(replies = {}) {
  const loaded = loadShell();
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const secrets = loadComponent("wbVaultSecrets", { from: loaded }).scope;
  const calls = [];
  const all = {
    "vault.state": fixture("vault.state"),
    "vault.list": fixture("vault.list"),
    "vault.secrets": fixture("vault.secrets"),
    "vault.reveal": fixture("vault.reveal"),
    ...replies,
  };
  loaded.window.WBDaemon.observe = (verb, payload) => {
    calls.push({ verb, payload });
    return Promise.resolve(all[verb] ?? { status: "error", message: "no reply" });
  };
  globalThis.WBDaemon = loaded.window.WBDaemon;
  loaded.state.$store.projects.setOpen("o/r");
  dialog.openVault();
  await tick();
  await tick();
  secrets.sync();
  await tick();
  return { dialog, secrets, calls };
}

// The value of attribute `attr` on the first tag of `html` that matches `tag`.
function attrOf(html, tag, attr) {
  const found = html.match(tag);
  assert.ok(found, `no tag ${tag} in the markup`);
  const value = found[0].match(new RegExp(`\\s${attr.replaceAll(".", "\\.")}="([^"]*)"`, "u"));
  assert.ok(value, `the tag ${found[0]} has no ${attr}`);
  return value[1];
}

// The markup of the secrets section.
const sectionMarkup = () => {
  const html = partMarkup(PART);
  const m = html.match(/<section class="[^"]*\bvault-secrets\b[^"]*"[\s\S]*?\n {10}<\/section>/u);
  assert.ok(m, `no secrets section in ${PART}`);
  return m[0];
};

// The `x-text` binding of the span of class `cls` in the section.
const textBinding = (cls) => {
  const span = sectionMarkup().match(new RegExp(`<span class="${cls}"[^>]*x-text="([^"]*)"`, "u"));
  assert.ok(span, `no span ${cls} in the section`);
  return span[1];
};

// The tag of the first button of the section whose text is `label`.
const buttonTag = (label) => {
  const m = sectionMarkup().match(new RegExp(`<button\\b[^>]*>\\s*${label}\\s*</button>`, "u"));
  assert.ok(m, `no button ${label} in the section`);
  return m[0];
};

const shownText = (secrets, secret, field) =>
  valueIn(withLocals(secrets, { secret, field }), textBinding("vault-field-value"));

const api = () => fixture("vault.secrets").secrets[0];
const fieldNamed = (name) => api().fields.find((f) => f.name === name);

// Runs `body` with a clipboard that keeps what it is given.
async function withClipboard(body) {
  const written = [];
  const real = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", {
    value: { clipboard: { writeText: (text) => Promise.resolve(written.push(text)) } },
    configurable: true,
  });
  try {
    await body(written);
  } finally {
    if (real) Object.defineProperty(globalThis, "navigator", real);
    else delete globalThis.navigator;
  }
}

test("a hidden field is masked until show", async () => {
  const { secrets, calls } = await page();
  const hidden = fieldNamed("value");
  assert.match(shownText(secrets, api(), hidden), /^•+$/u);
  assert.equal(calls.some((c) => c.verb === "vault.reveal"), false);
  runIn(withLocals(secrets, { secret: api(), field: hidden }), attrOf(buttonTag("Show"), /^<button[^>]*>/u, "@click"));
  await tick();
  const reveal = calls.find((c) => c.verb === "vault.reveal");
  assert.deepEqual(reveal.payload, { repo: "o/r", secret: "api", field: "value" });
  assert.equal(shownText(secrets, api(), hidden), REVEALED);
});

test("a text field shows its value", async () => {
  const { secrets, calls } = await page();
  assert.equal(shownText(secrets, api(), fieldNamed("user")), "ana");
  assert.equal(calls.some((c) => c.verb === "vault.reveal"), false);
});

test("copy puts the field value on the clipboard", async () => {
  const { secrets } = await page();
  await withClipboard(async (written) => {
    await secrets.copy(api(), fieldNamed("user"));
    await secrets.copy(api(), fieldNamed("value"));
    assert.deepEqual(written, ["ana", REVEALED]);
  });
  assert.match(shownText(secrets, api(), fieldNamed("value")), /^•+$/u, "Copy does not show the value");
});

test("a new secret starts with one hidden field named value", async () => {
  const { secrets } = await page();
  runIn(secrets, attrOf(buttonTag("New secret"), /^<button[^>]*>/u, "@click"));
  assert.equal(valueIn(secrets, "editing()"), true);
  assert.deepEqual(
    secrets.form.rows.map((r) => ({ name: r.name, kind: r.kind })),
    [{ name: "value", kind: "hidden" }],
  );
});

test("a variable name used twice in one secret is refused in the form", async () => {
  const { secrets } = await page();
  secrets.newSecret();
  secrets.form.name = "api";
  secrets.addField();
  secrets.form.rows[0].env = "API_KEY";
  secrets.form.rows[1].name = "token";
  secrets.form.rows[1].env = "API_KEY";
  const save = attrOf(buttonTag("Save"), /^<button[^>]*>/u, ":disabled");
  assert.equal(valueIn(secrets, save), true);
  const clash = valueIn(secrets, textBinding("vault-form-clash"));
  assert.match(clash, /value/u);
  assert.match(clash, /token/u);
  secrets.form.rows[1].env = "API_TOKEN";
  assert.equal(valueIn(secrets, save), false);
});

test("a value left empty in the form is not sent, and a typed one is", async () => {
  const saved = { ...fixture("vault.secret.save") };
  const { secrets, calls } = await page({ "vault.secret.save": saved });
  secrets.edit(api());
  secrets.form.rows.find((r) => r.name === "value").value = "correct-horse-vault-typed";
  await secrets.save();
  const { payload } = calls.find((c) => c.verb === "vault.secret.save");
  assert.deepEqual(payload, {
    repo: "o/r",
    secret: "api",
    fields: [
      { name: "user", kind: "text", env: "API_USER" },
      { name: "value", kind: "hidden", value: "correct-horse-vault-typed" },
    ],
  });
  assert.equal(secrets.editing(), false);
});

test("a shown value is cleared when the modal closes", async () => {
  const { dialog, secrets } = await page();
  await secrets.toggle(api(), fieldNamed("value"));
  assert.equal(shownText(secrets, api(), fieldNamed("value")), REVEALED);
  const close = attrOf(sectionMarkup(), /<section[^>]*>/u, "@workbench:vault-close.window");
  dialog.close();
  runIn(secrets, close);
  assert.match(shownText(secrets, api(), fieldNamed("value")), /^•+$/u);
  assert.equal(JSON.stringify(secrets.revealed).includes(REVEALED), false);
});
