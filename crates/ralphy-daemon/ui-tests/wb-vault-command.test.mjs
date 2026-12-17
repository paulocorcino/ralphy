// Unit tests for the Command panel of the vault modal (assets/ui/wb-vault-command.ts). Node
// runs no Alpine over the markup, so a test reads a binding from the part and runs it on the
// scope of the component, with the loop variable of its `x-for`.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";

const PART = "wb-vault-dialog.part.html";

after(() => {
  delete globalThis.WBDaemon;
  delete globalThis.WBConsole;
  delete globalThis.WBViewer;
  delete globalThis.window;
  delete globalThis.document;
  delete globalThis.navigator;
});

const tick = () => new Promise((r) => { setImmediate(r); });

const withLocals = (scope, locals) =>
  new Proxy(scope, {
    has: (target, key) => key in locals || Reflect.has(target, key),
    get: (target, key) => (key in locals ? locals[key] : Reflect.get(target, key)),
    // Alpine's merged scope writes a name to the loop scope when the loop has it.
    set: (target, key, value) =>
      key in locals ? Reflect.set(locals, key, value) : Reflect.set(target, key, value),
  });

const field = (name, env, variable, set = true) => ({
  name,
  kind: "hidden",
  env,
  variable,
  set,
  time: null,
  value: null,
});

// A dev secret, a prod secret with a field of no own variable and one with no value, and a
// secret in no profile.
const LIST = [
  { name: "Database", profiles: ["dev"], fields: [field("url", "DATABASE_URL", "DATABASE_URL")] },
  { name: "api", profiles: ["prod"], fields: [field("user", null, "API_USER"), field("unset", "UNSET", "UNSET", false)] },
  { name: "Sentry", profiles: ["prod"], fields: [field("dsn", "SENTRY_DSN", "SENTRY_DSN")] },
  { name: "loose", profiles: [], fields: [field("value", "LOOSE", "LOOSE")] },
];

function attrOf(pattern, attr) {
  const tag = partMarkup(PART).match(pattern);
  assert.ok(tag, `no tag ${pattern} in ${PART}`);
  const value = tag[0].match(new RegExp(`\\s${attr.replaceAll(".", "\\.")}="([^"]*)"`, "u"));
  assert.ok(value, `the tag ${tag[0]} has no ${attr}`);
  return value[1];
}

const BUTTON = /<button class="btn vault-command-btn"[^>]*>/u;
const PICK_LOOP = /vault-command-panel[\s\S]*?<template x-for="[^"]*"/u;
const PICK = /vault-command-panel[\s\S]*?<button class="seg-btn"[^>]*>/u;
const COMMAND = /vault-command-line[\s\S]*?<code[^>]*>/u;
const COPY = /vault-command-line[\s\S]*?<button class="modal-x"[^>]*>/u;
const VARIABLES = /vault-command-help[\s\S]*?<span[^>]*>/u;
const CONSOLE_ROW = /<button class="menu-item vault-command-console"[^>]*>/u;

// One page with the vault of `o/r` open and the panel opened by its button.
async function page() {
  const loaded = loadShell();
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const command = loadComponent("wbVaultCommand", { from: loaded }).scope;
  const replies = {
    "vault.state": fixture("vault.state"),
    "vault.list": fixture("vault.list"),
    "vault.secrets": { status: "ok", secrets: LIST, uses: [] },
  };
  loaded.window.WBDaemon.observe = (verb) =>
    Promise.resolve(replies[verb] ?? { status: "error", message: "no reply" });
  globalThis.WBDaemon = loaded.window.WBDaemon;
  loaded.state.$store.projects.setOpen("o/r");
  dialog.openVault();
  await tick();
  await tick();
  const anchor = { getBoundingClientRect: () => ({ left: 10, bottom: 20 }) };
  runIn(withLocals(command, { $el: anchor }), attrOf(BUTTON, "@click.stop"));
  await tick();
  return { command, dialog, loaded };
}

// Picks `profile` with its button of the segmented control.
function pick(command, profile) {
  const loop = attrOf(PICK_LOOP, "x-for").match(/^\s*(\w+) in (.+)$/u);
  assert.ok(valueIn(command, loop[2]).includes(profile), `no button for ${profile}`);
  runIn(withLocals(command, { [loop[1]]: profile }), attrOf(PICK, "@click"));
}

const SLOT = /<div class="vault-command"[^>]*>/u;

const shown = (command, pattern) => valueIn(command, attrOf(pattern, "x-text"));

test("the command panel follows the selected profile and copy writes the command", async () => {
  const { command } = await page();
  assert.equal(shown(command, COMMAND), "ralphy vault run -- ");
  pick(command, "prod");
  assert.equal(shown(command, COMMAND), "ralphy vault run --profile prod -- ");
  const written = [];
  Object.defineProperty(globalThis, "navigator", {
    value: { clipboard: { writeText: (text) => Promise.resolve(written.push(text)) } },
    configurable: true,
  });
  runIn(command, attrOf(COPY, "@click"));
  await tick();
  assert.deepEqual(written, ["ralphy vault run --profile prod -- "]);
});

test("the command panel lists the variables of the selected profile", async () => {
  const { command } = await page();
  assert.equal(shown(command, VARIABLES), "It gets DATABASE_URL.");
  pick(command, "prod");
  assert.equal(shown(command, VARIABLES), "It gets API_USER, SENTRY_DSN.");
});

const twin = (name) => ({ name, profiles: ["dev"], fields: [field("t", "API_TOKEN", "API_TOKEN")] });

test("the command panel names a variable once when two secrets give it", async () => {
  const { command } = await page();
  command.secrets = [twin("one"), twin("two")];
  assert.equal(shown(command, VARIABLES), "It gets API_TOKEN.");
});

// A console module that opens each console as `desk-<n>` and lists the ones it opened.
const consoles = () => {
  const opened = [];
  globalThis.WBViewer = { setActive() {}, width: () => 1280, close() {} };
  globalThis.WBConsole = {
    placeTabs() {},
    open: (o) => `desk-${opened.push(o)}`,
    list: () => opened.map((o, i) => ({
      id: `desk-${i + 1}`, kind: "console", agent: o.command, repo: o.repo, name: "",
    })),
  };
  return opened;
};

test("the console row opens a console in vault shell with the profile, in its own tab", async () => {
  const { command } = await page();
  const opened = consoles();
  pick(command, "prod");
  runIn(command, attrOf(CONSOLE_ROW, "@click"));
  assert.deepEqual(opened, [{ repo: "o/r", plain: true, command: "ralphy vault shell --profile prod" }]);
  assert.equal(command.$store.tabs.active, "console:desk-1");
});

test("the console row shows the console it opened before for the same profile", async () => {
  const { command } = await page();
  const opened = consoles();
  runIn(command, attrOf(CONSOLE_ROW, "@click"));
  runIn(command, attrOf(CONSOLE_ROW, "@click"));
  assert.equal(opened.length, 1, "the second click opens no new console");
  pick(command, "prod");
  runIn(command, attrOf(CONSOLE_ROW, "@click"));
  assert.deepEqual(opened.map((o) => o.command), ["ralphy vault shell", "ralphy vault shell --profile prod"]);
  assert.equal(command.$store.tabs.active, "console:desk-2");
});

test("the run button shows on the Secrets tab only, and says what it does", async () => {
  const { dialog } = await page();
  const visible = attrOf(SLOT, "x-show");
  dialog.showTab("files");
  assert.equal(valueIn(dialog, visible), false, "on Files");
  dialog.showTab("uses");
  assert.equal(valueIn(dialog, visible), false, "on History");
  dialog.showTab("secrets");
  assert.equal(valueIn(dialog, visible), true, "on Secrets");
  assert.match(partMarkup(PART), /vault-command-btn[^>]*>[^<]*<svg x-icon="'terminal'"><\/svg> Run with secrets</u);
});
