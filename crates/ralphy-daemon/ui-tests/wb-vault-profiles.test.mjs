// Unit tests for the vault profiles of the secrets section (assets/ui/wb-vault-profiles.ts):
// the chips, the menu and the collision line. Node runs no Alpine over the markup, so a test
// reads a binding from the part and runs it on the scope of its component, with the loop
// variables of its `x-for`, and hands each `workbench:*` event to the listener the markup gives.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup, runIn, valueIn } from "./harness.mjs";

const PART = "wb-vault-dialog.part.html";

after(() => {
  delete globalThis.WBDaemon;
  delete globalThis.window;
  delete globalThis.document;
});

const tick = () => new Promise((r) => { setImmediate(r); });

const withLocals = (scope, locals) =>
  new Proxy(scope, {
    has: (target, key) => key in locals || Reflect.has(target, key),
    get: (target, key) => (key in locals ? locals[key] : Reflect.get(target, key)),
  });

const field = (name, env, variable = env ?? name.toUpperCase()) => ({
  name,
  kind: "hidden",
  env,
  variable,
  set: true,
  time: null,
  value: null,
});
const secret = (name, profiles, fields = [field("value", null)]) => ({ name, fields, profiles });
const url = () => [field("url", "DATABASE_URL")];

// The first tag of the part that `pattern` matches, and the value of its attribute `attr`.
function attrOf(pattern, attr) {
  const tag = partMarkup(PART).match(pattern);
  assert.ok(tag, `no tag ${pattern} in ${PART}`);
  const value = tag[0].match(new RegExp(`\\s${attr.replaceAll(".", "\\.")}="([^"]*)"`, "u"));
  assert.ok(value, `the tag ${tag[0]} has no ${attr}`);
  return value[1];
}

const CHIPS = /<button class="vault-profile-chips"[^>]*>/u;
const CHIP = /<span class="vault-profile-chip"[^>]*>/u;
const CHIP_LOOP = /<button class="vault-profile-chips"[\s\S]*?<template x-for="[^"]*"/u;
const MENU = /<div class="dropdown vault-profile-menu"[^>]*>/u;
const MENU_LOOP = /vault-profile-menu[\s\S]*?<template x-for="[^"]*"/u;
const CHECKBOX = /vault-profile-row[\s\S]*?<input type="checkbox"[^>]*>/u;
const NEW_ROW = /<button class="menu-item vault-profile-new"[^>]*>/u;
const NEW_NAME = /vault-profile-add[\s\S]*?<input[^>]*>/u;
const CLASH = /<p class="vault-profile-clash"[^>]*>/u;
const SECTION = /<section class="vault-secrets"[^>]*>/u;

// The loop of `x-for="name in list"` at `pattern`: the variable and the list expression.
function loopOf(pattern) {
  const loop = attrOf(pattern, "x-for").match(/^\s*(\w+) in (.+)$/u);
  assert.ok(loop, "the x-for is not `name in list`");
  return { name: loop[1], list: loop[2] };
}

// One page with the vault open, the secrets section read, and the profile menu. The daemon
// answers `vault.secrets` with `list`, and `vault.secret.save` with the list it changes.
async function page(list) {
  const loaded = loadShell();
  const dialog = loadComponent("wbVaultDialog", { from: loaded }).scope;
  const secrets = loadComponent("wbVaultSecrets", { from: loaded }).scope;
  const menu = loadComponent("wbVaultProfiles", { from: loaded }).scope;
  const calls = [];
  let current = list;
  const replies = {
    "vault.state": () => fixture("vault.state"),
    "vault.list": () => fixture("vault.list"),
    "vault.secrets": () => ({ status: "ok", secrets: current, uses: [] }),
    "vault.secret.save": (p) => {
      current = current.map((s) => (s.name === p.secret ? { ...s, profiles: p.profiles } : s));
      return { status: "ok", secrets: current };
    },
  };
  loaded.window.WBDaemon.observe = (verb, payload) => {
    calls.push({ verb, payload });
    const reply = replies[verb]?.(payload) ?? { status: "error", message: "no reply" };
    return Promise.resolve(reply);
  };
  globalThis.WBDaemon = loaded.window.WBDaemon;
  // Each event goes to the component whose markup listens for it on the window.
  const listeners = [
    [MENU, menu],
    [SECTION, secrets],
  ];
  loaded.window.dispatchEvent = (event) => {
    for (const [tag, scope] of listeners) {
      const expr = partMarkup(PART).match(tag)[0].match(new RegExp(`@${event.type}\\.window="([^"]*)"`, "u"));
      if (expr) runIn(withLocals(scope, { $event: event }), expr[1]);
    }
    return true;
  };
  loaded.state.$store.projects.setOpen("o/r");
  dialog.openVault();
  await tick();
  await tick();
  secrets.sync();
  await tick();
  return { secrets, menu, calls };
}

const anchor = { getBoundingClientRect: () => ({ left: 10, bottom: 20 }) };

// The chips of `item` as the markup shows them: their text and their class.
function chipsShown(secrets, item) {
  const loop = loopOf(CHIP_LOOP);
  const chips = valueIn(withLocals(secrets, { secret: item }), loop.list);
  return chips.map((chip) => {
    const scope = withLocals(secrets, { secret: item, [loop.name]: chip });
    return { text: valueIn(scope, attrOf(CHIP, "x-text")), cls: valueIn(scope, attrOf(CHIP, ":class")) };
  });
}

async function openMenu(secrets, item) {
  runIn(withLocals(secrets, { secret: item, $el: anchor }), attrOf(CHIPS, "@click.stop"));
  await tick();
}

const menuNames = (menu) => valueIn(menu, loopOf(MENU_LOOP).list);

const shownSecret = (secrets, name) => secrets.secrets.find((s) => s.name === name);

test("each secret shows its profiles as chips, or a dashed No profile chip", async () => {
  const { secrets } = await page([secret("api", ["dev", "prod"]), secret("loose", [])]);
  const both = chipsShown(secrets, shownSecret(secrets, "api"));
  assert.deepEqual(both.map((c) => c.text), ["dev", "prod"]);
  assert.ok(both.every((c) => !c.cls.none), "a profile chip is not the dashed one");
  const none = chipsShown(secrets, shownSecret(secrets, "loose"));
  assert.deepEqual(none, [{ text: "No profile", cls: { none: true } }]);
});

test("the profile menu saves a profile, and New profile adds one", async () => {
  const { secrets, menu, calls } = await page([secret("api", ["dev"]), secret("db", ["prod"])]);
  await openMenu(secrets, shownSecret(secrets, "api"));
  assert.ok(valueIn(menu, attrOf(MENU, "x-show")), "the menu is open");
  assert.deepEqual(menuNames(menu), ["dev", "prod"]);
  runIn(withLocals(menu, { name: "prod" }), attrOf(CHECKBOX, "@change"));
  await tick();
  const saves = () => calls.filter((c) => c.verb === "vault.secret.save").map((c) => c.payload);
  assert.deepEqual(saves(), [{ repo: "o/r", secret: "api", profiles: ["dev", "prod"] }]);
  assert.deepEqual(shownSecret(secrets, "api").profiles, ["dev", "prod"]);

  runIn(menu, attrOf(NEW_ROW, "@click"));
  runIn(menu, `${attrOf(NEW_NAME, "x-model")} = "qa"`);
  runIn(menu, attrOf(NEW_NAME, "@keydown.enter"));
  await tick();
  assert.deepEqual(saves().at(-1), { repo: "o/r", secret: "api", profiles: ["dev", "prod", "qa"] });
  assert.ok(menuNames(menu).includes("qa"), "the new profile is listed");
});

test("dev is always in the profile menu", async () => {
  const { secrets, menu } = await page([secret("api", []), secret("db", [])]);
  await openMenu(secrets, shownSecret(secrets, "db"));
  assert.deepEqual(menuNames(menu), ["dev"]);
  assert.equal(valueIn(withLocals(menu, { name: "dev" }), attrOf(CHECKBOX, ":checked")), false);
});

test("the collision line shows on the second secret only", async () => {
  const { secrets } = await page([secret("Database", ["dev"], url()), secret("Copy", ["dev"], url())]);
  const line = (name) => {
    const scope = withLocals(secrets, { secret: shownSecret(secrets, name) });
    return { shown: valueIn(scope, attrOf(CLASH, "x-show")), text: valueIn(scope, attrOf(CLASH, "x-text")) };
  };
  assert.equal(line("Database").shown, false);
  assert.deepEqual(line("Copy"), { shown: true, text: '⚠ DATABASE_URL is also in "Database" for dev.' });
});

test("a variable in two different profiles gives no collision line", async () => {
  const { secrets } = await page([
    secret("Database", ["dev"], url()),
    secret("Copy", ["dev"], url()),
    secret("Prod", ["prod"], url()),
  ]);
  const scope = withLocals(secrets, { secret: shownSecret(secrets, "Prod") });
  assert.equal(valueIn(scope, attrOf(CLASH, "x-show")), false);
  assert.equal(valueIn(scope, attrOf(CLASH, "x-text")), "");
});
