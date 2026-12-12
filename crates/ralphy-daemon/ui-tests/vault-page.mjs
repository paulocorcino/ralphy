// The page the vault view, restore and conflict tests share: the modal over a
// vault that is open, an editor engine that records what it was asked to
// build, and a daemon that answers each verb with a reply the daemon's own
// tests wrote to ui-tests/fixtures.
import assert from "node:assert/strict";
import { fixture, loadComponent, loadShell, partMarkup } from "./harness.mjs";
import { WBMonaco } from "../assets/ui/wb-monaco.ts";

export const PART = "wb-vault-dialog.part.html";
export const REAL_MONACO = { ...WBMonaco };

export const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => { setImmediate(r); });
};

// A Monaco that records the editors and models it builds.
function fakeMonaco() {
  const built = { editors: [], diffs: [], models: [] };
  const monaco = {
    Uri: { file: (path) => ({ path }) },
    editor: {
      createModel(value, _language, uri) {
        const model = { value, uri, disposed: false, dispose() { model.disposed = true; } };
        built.models.push(model);
        return model;
      },
      create(_container, options) {
        built.editors.push(options);
        return { getModel: () => options.model, dispose() {} };
      },
      createDiffEditor(_container, options) {
        let models = null;
        built.diffs.push({ options, models: () => models });
        return { setModel: (m) => { models = m; }, getModel: () => models, dispose() {} };
      },
    },
  };
  return { monaco, built };
}

// One modal over a vault that is open and keeps one entry. A reply in
// `replies` is a reply, or a function of the payload.
export async function opened(replies = {}) {
  const loaded = loadShell();
  const { monaco, built } = fakeMonaco();
  loaded.window.monaco = monaco;
  // The real editor builders over the fake engine: another file of the one
  // run may have left its own stubs on the module.
  Object.assign(WBMonaco, REAL_MONACO, { ready: () => Promise.resolve(monaco) });
  const vault = (name, extra) => loadComponent(name, { from: loaded, ...extra }).scope;
  const refs = { $refs: { vaultPane: {} } };
  const parts = {
    dialog: vault("wbVaultDialog"),
    entries: vault("wbVaultEntries"),
    view: vault("wbVaultView", { magics: refs }),
    restore: vault("wbVaultRestore"),
    conflict: vault("wbVaultConflict"),
  };
  const all = { "vault.state": fixture("vault.state"), "vault.list": fixture("vault.list"), ...replies };
  const calls = [];
  loaded.window.WBDaemon.observe = (verb, payload) => {
    calls.push({ verb, payload });
    const reply = all[verb] ?? { status: "error", message: "no reply" };
    return Promise.resolve(typeof reply === "function" ? reply(payload) : reply);
  };
  globalThis.WBDaemon = loaded.window.WBDaemon;
  loaded.state.$store.projects.setOpen("o/r");
  const asked = { confirms: [], prompts: [] };
  const { modals } = loaded.state.$store;
  // The answers to the next confirmations, in order; yes when none is left.
  const answers = { confirms: [], prompt: "config/app.env.restored" };
  modals.askConfirm = (options) => {
    asked.confirms.push(options);
    return Promise.resolve(answers.confirms.shift() ?? true);
  };
  modals.askPrompt = (options) => {
    asked.prompts.push(options);
    return Promise.resolve(answers.prompt);
  };
  parts.dialog.openVault();
  await settle();
  return { ...parts, calls, built, asked, answers, store: loaded.state.$store.vault };
}

// The entry of the list, shown the way the View button shows it.
export async function viewed(replies = {}) {
  const page = await opened(replies);
  page.entries.view(page.store.list[0]);
  await settle();
  await page.view.show(page.store.viewed);
  return page;
}

// The `attr` binding of the button of the part whose text is `label`.
export function bindingOf(label, attr) {
  const markup = partMarkup(PART);
  const button =
    markup.match(new RegExp(`<button\\b([^>]*title="${label}"[^>]*)>`, "u")) ??
    markup.match(new RegExp(`<button\\b([^>]*)>${label}</button>`, "u"));
  assert.ok(button, `no button ${label} in ${PART}`);
  const binding = button[1].match(new RegExp(`${attr}="([^"]*)"`, "u"));
  assert.ok(binding, `the button ${label} has no ${attr}`);
  return binding[1];
}

export const sentTo = (calls, verb) => calls.filter((c) => c.verb === verb).map((c) => c.payload);

