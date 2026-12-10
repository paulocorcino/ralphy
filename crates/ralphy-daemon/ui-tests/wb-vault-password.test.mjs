// Unit tests for assets/ui/wb-vault-password.ts: the password check the attention
// reminder opens in the vault modal, the warning of a wrong answer, and the
// password change. Node runs no Alpine over the markup, so a test reads a binding
// from the part and runs it on the component's scope, as Alpine would.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";
import { wbAttention } from "../assets/ui/wb-attention.ts";

const PART = "wb-vault-dialog.part.html";

const tick = () => new Promise((r) => { setImmediate(r); });

// The page: the vault dialog and the password section on one shell, the project
// `o/r` open, and a daemon that answers each vault verb with `replies[verb]`.
function page(replies = {}) {
  const loaded = loadShell();
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const pass = loadComponent("wbVaultPassword", { from: loaded }).scope;
  const calls = [];
  loaded.window.WBDaemon.observe = (verb, payload) => {
    calls.push({ verb, payload });
    return Promise.resolve(replies[verb] ?? { status: "error", message: "no reply" });
  };
  loaded.state.$store.projects.setOpen("o/r");
  return { loaded, dialog, pass, calls };
}

// The value of attribute `attr` on the first tag of `html` that matches `tag`.
function attrOf(html, tag, attr) {
  const found = html.match(tag);
  assert.ok(found, `no tag ${tag} in the markup`);
  const value = found[0].match(new RegExp(`\\s${attr.replaceAll(".", "\\.")}="([^"]*)"`, "u"));
  assert.ok(value, `the tag ${found[0]} has no ${attr}`);
  return value[1];
}

// The password section of the modal: its `x-show` and its inner markup.
function section() {
  const m = partMarkup(PART).match(/<section class="[^"]*\bvault-password\b[^"]*"([^>]*)>([\s\S]*?)<\/section>/u);
  assert.ok(m, `no section vault-password in ${PART}`);
  const show = m[1].match(/x-show="([^"]*)"/u);
  assert.ok(show, "the section vault-password has no x-show");
  return { show: show[1], body: m[2] };
}

const button = (cls) => attrOf(section().body, new RegExp(`<button\\b[^>]*\\b${cls}\\b[^>]*>`, "u"), ":disabled");
const clickOf = (cls) => attrOf(section().body, new RegExp(`<button\\b[^>]*\\b${cls}\\b[^>]*>`, "u"), "@click");
const shown = (pass) => Boolean(valueIn(pass, section().show));
const visible = (pass, cls) => Boolean(valueIn(pass, attrOf(section().body, new RegExp(`<[a-z]+\\b[^>]*class="(?:[^"]* )?${cls}(?: [^"]*)?"[^>]*>`, "u"), "x-show")));

// The vault of `o/r` open, the reminder item clicked, and both listeners of the
// part told, as Alpine would on the window event.
async function reminded(replies) {
  const p = page({ "vault.state": { status: "ok", state: "open", gitattributes: true, entries: [] }, ...replies });
  const sent = [];
  globalThis.window = p.loaded.window;
  p.loaded.window.dispatchEvent = (e) => sent.push(e);
  const row = { id: "vault-check:v1", kind: "vault-password-check", vendor: "", repo: "o/r", detail: "", since: "", dismissable: false };
  const data = wbAttention();
  data.act(row);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].type, "workbench:vault-check");
  const root = /<div class="vault-dialog"[^>]*>/u;
  const onCheck = attrOf(partMarkup(PART), root, "@workbench:vault-check.window");
  runIn(p.dialog, onCheck.replace("$event.detail", JSON.stringify(sent[0].detail)));
  const own = attrOf(partMarkup(PART), /<section class="[^"]*\bvault-password\b[^"]*"[^>]*>/u, "@workbench:vault-check.window");
  runIn(p.pass, own);
  await tick();
  return p;
}

test("the reminder item opens the password check", async () => {
  const { dialog, pass, calls } = await reminded({});
  assert.deepEqual(calls[0], { verb: "vault.state", payload: { repo: "o/r" } });
  assert.equal(valueIn(dialog, "vaultOpen"), true, "the modal is open");
  assert.equal(shown(pass), true, "the password section shows");
  assert.equal(visible(pass, "vault-check"), true, "the check form shows");
  assert.equal(visible(pass, "vault-wrong"), false);
  assert.equal(visible(pass, "vault-change"), false);
});

test("a wrong answer warns and offers a password change", async () => {
  const { pass, calls } = await reminded({ "vault.check": fixture("vault.check--wrong") });
  pass.password = "correct-horse-vault-wrong";
  runIn(pass, clickOf("vault-check-submit"));
  await tick();
  assert.deepEqual(calls.at(-1), { verb: "vault.check", payload: { repo: "o/r", password: "correct-horse-vault-wrong" } });
  assert.equal(pass.password, "", "the answer is not kept");
  assert.equal(visible(pass, "vault-wrong"), true, "the warning shows");
  assert.match(section().body, /vault-wrong[\s\S]*Change password/u, "the change is offered");
  assert.equal(visible(pass, "vault-check"), false);
  runIn(pass, clickOf("vault-change-offer"));
  assert.equal(visible(pass, "vault-change"), true, "the change form shows");
});

test("a right answer closes the check without a warning", async () => {
  const { pass } = await reminded({ "vault.check": fixture("vault.check") });
  pass.password = "correct-horse-vault-right";
  runIn(pass, clickOf("vault-check-submit"));
  await tick();
  assert.equal(visible(pass, "vault-wrong"), false);
  assert.equal(visible(pass, "vault-check"), false);
  assert.equal(visible(pass, "vault-right"), true);
});

test("change password needs the new password twice with 15 characters", async () => {
  const { pass, calls } = await reminded({
    "vault.check": fixture("vault.check--wrong"),
    "vault.password": fixture("vault.password"),
  });
  pass.password = "correct-horse-vault-wrong";
  runIn(pass, clickOf("vault-check-submit"));
  await tick();
  runIn(pass, clickOf("vault-change-offer"));
  const disabled = () => valueIn(pass, button("vault-change-submit"));
  const long = "correct-horse-vault-new";
  pass.next = long.slice(0, 14);
  pass.confirm = long.slice(0, 14);
  assert.equal(disabled(), true, "14 characters");
  pass.next = long;
  pass.confirm = `${long}x`;
  assert.equal(disabled(), true, "two different passwords");
  pass.confirm = long;
  assert.equal(disabled(), false, "15 characters or more, the same twice");
  runIn(pass, clickOf("vault-change-submit"));
  await tick();
  assert.deepEqual(calls.at(-1), { verb: "vault.password", payload: { repo: "o/r", password: long, confirm: long } });
  assert.equal(pass.next, "", "the new password is not kept");
  assert.equal(visible(pass, "vault-changed"), true, "the change is confirmed");
});
