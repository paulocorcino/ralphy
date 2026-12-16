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
// vault open, and a daemon that answers each verb with `replies[verb]`, or with its result
// on the payload when it is a function.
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
    const reply = typeof all[verb] === "function" ? all[verb](payload) : all[verb];
    return Promise.resolve(reply ?? { status: "error", message: "no reply" });
  };
  globalThis.WBDaemon = loaded.window.WBDaemon;
  loaded.state.$store.projects.setOpen("o/r");
  dialog.openVault();
  await tick();
  await tick();
  secrets.sync();
  await tick();
  return { dialog, secrets, calls, modals: loaded.state.$store.modals };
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
  const m = html.match(/<section class="[^"]*\bvault-secrets\b[^"]*"[\s\S]*?\n *<\/section>/u);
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
  const m = sectionMarkup().match(
    new RegExp(`<button\\b[^>]*(?:title="${label}"[^>]*>[\\s\\S]*?|>\\s*${label}\\s*)</button>`, "u"),
  );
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
  const tag = partMarkup(PART).match(/<section class="vault-secrets"[^>]*>/u)[0];
  runIn(secrets, attrOf(tag, /^<section[^>]*>/u, "@workbench:vault-new-secret.window"));
  assert.equal(valueIn(secrets, "editing()"), true);
  assert.deepEqual(
    secrets.form.rows.map((r) => ({ name: r.name, kind: r.kind })),
    [{ name: "value", kind: "hidden" }],
  );
});

test("the empty line of the secrets goes while the form of a new secret is open", async () => {
  const { secrets } = await page({ "vault.secrets": { status: "ok", secrets: [], uses: [] } });
  const empty = sectionMarkup().match(/<p class="vault-empty" x-show="([^"]*)"/u)[1];
  assert.equal(valueIn(secrets, empty), true);
  secrets.newSecret();
  assert.equal(valueIn(secrets, empty), false);
});

test("a variable name used twice in one secret is refused in the form", async () => {
  const { secrets } = await page();
  secrets.newSecret();
  secrets.form.name = "billing";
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

// The tag of the first `tag` of the edit form whose markup matches `pattern`.
const formTag = (pattern) => {
  const m = sectionMarkup().match(pattern);
  assert.ok(m, `no ${pattern} in the form`);
  return m[0];
};

const fieldNameInput = () => formTag(/<input[^>]*placeholder="Field name"[^>]*>/u);

const lastFieldRefused = {
  status: "error",
  message: "a secret keeps at least one field. Remove the secret instead.",
  failure: {
    domain: "daemon",
    code: "vault-last-field",
    text: { cause: "a secret keeps at least one field", remedy: "Remove the secret instead." },
  },
};

test("the name of a field in the vault cannot change in the form", async () => {
  const { secrets } = await page();
  secrets.edit(api());
  secrets.addField();
  const readonly = attrOf(fieldNameInput(), /^<input[^>]*>/u, ":readonly");
  const [user, , added] = secrets.form.rows;
  assert.equal(valueIn(withLocals(secrets, { row: user }), readonly), true);
  assert.equal(valueIn(withLocals(secrets, { row: added }), readonly), false);
});

test("the fields dropped in the form are removed after the save, until a refusal", async () => {
  const three = structuredClone(fixture("vault.secrets"));
  three.secrets[0].fields.push({ ...three.secrets[0].fields[1], name: "pin" });
  const { secrets, calls } = await page({
    "vault.secrets": three,
    "vault.secret.save": three,
    "vault.field.remove": ({ field }) => (field === "user" ? lastFieldRefused : three),
  });
  secrets.edit(three.secrets[0]);
  secrets.form.rows = secrets.form.rows.filter((r) => r.name === "value");
  await secrets.save();
  const sent = calls.filter((c) => c.verb === "vault.secret.save" || c.verb === "vault.field.remove");
  assert.deepEqual(
    sent.map((c) => c.verb),
    ["vault.secret.save", "vault.field.remove"],
    "the save comes first, and the refusal stops the removal of pin",
  );
  assert.deepEqual(sent[1].payload, { repo: "o/r", secret: "api", field: "user" });
  assert.equal(secrets.error, "A secret keeps at least one field. Remove the secret instead.");
});

test("removing the last field of a secret removes the secret, after its confirm", async () => {
  const one = structuredClone(fixture("vault.secrets"));
  one.secrets[0].fields = one.secrets[0].fields.slice(0, 1);
  const { secrets, calls, modals } = await page({ "vault.secrets": one, "vault.secret.remove": one });
  const asked = [];
  modals.askConfirm = (options) => {
    asked.push(options.title);
    return Promise.resolve(true);
  };
  await secrets.removeField(one.secrets[0], one.secrets[0].fields[0]);
  assert.deepEqual(asked, ["Remove secret"]);
  const sent = calls.filter((c) => c.verb.endsWith(".remove"));
  assert.deepEqual(sent.map((c) => c.verb), ["vault.secret.remove"]);
  assert.deepEqual(sent[0].payload, { repo: "o/r", secret: "api" });
  assert.equal(secrets.error, "");
});

test("drop is disabled on the last row of the form", async () => {
  const { secrets } = await page();
  secrets.edit(api());
  const drop = attrOf(buttonTag("Drop"), /^<button[^>]*>/u, ":disabled");
  assert.equal(valueIn(secrets, drop), false);
  secrets.dropRow(secrets.form.rows[0]);
  assert.equal(valueIn(secrets, drop), true);
});

test("variable names that differ only in case clash in the form", async () => {
  const { secrets } = await page();
  secrets.newSecret();
  secrets.form.name = "other";
  secrets.addField();
  secrets.form.rows[0].env = "API";
  secrets.form.rows[1].name = "token";
  secrets.form.rows[1].env = "api";
  assert.match(valueIn(secrets, textBinding("vault-form-clash")), /value and token/u);
  const save = attrOf(buttonTag("Save"), /^<button[^>]*>/u, ":disabled");
  assert.equal(valueIn(secrets, save), true);
});

test("a new secret cannot take the name of a secret in the vault", async () => {
  const { secrets } = await page();
  secrets.newSecret();
  secrets.form.rows[0].value = "correct-horse-vault-taken";
  const taken = attrOf(formTag(/<p class="[^"]*vault-name-taken[^"]*"[^>]*>/u), /^<p[^>]*>/u, "x-show");
  const save = attrOf(buttonTag("Save"), /^<button[^>]*>/u, ":disabled");
  secrets.form.name = "api";
  assert.equal(valueIn(secrets, taken), true);
  assert.equal(valueIn(secrets, save), true);
  secrets.form.name = "other";
  assert.equal(valueIn(secrets, taken), false);
  assert.equal(valueIn(secrets, save), false);
});

test("a reveal that answers after the modal closed is not shown", async () => {
  let answer;
  const late = new Promise((resolve) => { answer = resolve; });
  const { dialog, secrets } = await page({ "vault.reveal": () => late });
  const shown = secrets.toggle(api(), fieldNamed("value"));
  const close = attrOf(sectionMarkup(), /<section[^>]*>/u, "@workbench:vault-close.window");
  dialog.close();
  runIn(secrets, close);
  answer(fixture("vault.reveal"));
  await shown;
  assert.equal(JSON.stringify(secrets.revealed).includes(REVEALED), false);
  assert.match(shownText(secrets, api(), fieldNamed("value")), /^•+$/u);
});

test("a failed copy says so and never shows the value", async () => {
  const { secrets } = await page();
  const real = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", {
    value: { clipboard: { writeText: () => Promise.reject(new Error("denied")) } },
    configurable: true,
  });
  try {
    await secrets.copy(api(), fieldNamed("value"));
  } finally {
    if (real) Object.defineProperty(globalThis, "navigator", real);
    else delete globalThis.navigator;
  }
  assert.equal(secrets.error, "The value could not be copied.");
  assert.equal(JSON.stringify(secrets.revealed).includes(REVEALED), false);
  assert.match(shownText(secrets, api(), fieldNamed("value")), /^•+$/u);
});

test("a text field made hidden in the form sends its value", async () => {
  const { secrets, calls } = await page({ "vault.secret.save": fixture("vault.secret.save") });
  secrets.edit(api());
  secrets.form.rows.find((r) => r.name === "user").kind = "hidden";
  await secrets.save();
  const { payload } = calls.find((c) => c.verb === "vault.secret.save");
  assert.deepEqual(payload.fields[0], { name: "user", kind: "hidden", env: "API_USER", value: "ana" });
});

const eyeTag = () => buttonTag("Load value").match(/^<button[^>]*>/u)[0];
const placeholderBinding = () =>
  attrOf(formTag(/<input[^>]*:placeholder="[^"]*"[^>]*>/u), /^<input[^>]*>/u, ":placeholder");
const hiddenRow = (secrets) => secrets.form.rows.find((r) => r.name === "value");

test("a kept hidden field shows the dots and the eye, and a new hidden row shows Value and no eye", async () => {
  const { secrets } = await page();
  secrets.edit(api());
  const kept = withLocals(secrets, { row: hiddenRow(secrets) });
  assert.equal(valueIn(kept, placeholderBinding()), "••••••••");
  assert.equal(valueIn(kept, attrOf(eyeTag(), /^<button[^>]*>/u, "x-show")), true);
  secrets.newSecret();
  const added = withLocals(secrets, { row: secrets.form.rows[0] });
  assert.equal(valueIn(added, placeholderBinding()), "Value");
  assert.equal(valueIn(added, attrOf(eyeTag(), /^<button[^>]*>/u, "x-show")), false);
});

test("saving a kept hidden field left empty sends no value", async () => {
  const { secrets, calls } = await page({ "vault.secret.save": fixture("vault.secret.save") });
  secrets.edit(api());
  await secrets.save();
  const { payload } = calls.find((c) => c.verb === "vault.secret.save");
  assert.deepEqual(payload.fields[1], { name: "value", kind: "hidden" });
});

test("the eye fills the field with its value, and a save sends the edited value", async () => {
  const { secrets, calls } = await page({ "vault.secret.save": fixture("vault.secret.save") });
  secrets.edit(api());
  const row = hiddenRow(secrets);
  runIn(withLocals(secrets, { row }), attrOf(eyeTag(), /^<button[^>]*>/u, "@click"));
  await tick();
  const reveal = calls.find((c) => c.verb === "vault.reveal");
  assert.deepEqual(reveal.payload, { repo: "o/r", secret: "api", field: "value" });
  assert.equal(row.value, REVEALED);
  row.value = `${REVEALED}-edited`;
  await secrets.save();
  const { payload } = calls.find((c) => c.verb === "vault.secret.save");
  assert.deepEqual(payload.fields[1], { name: "value", kind: "hidden", value: `${REVEALED}-edited` });
});

test("cancel and close leave no revealed value in the form", async () => {
  const { dialog, secrets } = await page();
  const loaded = async () => {
    secrets.edit(api());
    await secrets.load(hiddenRow(secrets));
    assert.equal(hiddenRow(secrets).value, REVEALED);
  };
  await loaded();
  secrets.cancel();
  assert.equal(JSON.stringify(secrets.form).includes(REVEALED), false);
  await loaded();
  const close = attrOf(sectionMarkup(), /<section[^>]*>/u, "@workbench:vault-close.window");
  dialog.close();
  runIn(secrets, close);
  assert.equal(JSON.stringify(secrets.form).includes(REVEALED), false);
});
