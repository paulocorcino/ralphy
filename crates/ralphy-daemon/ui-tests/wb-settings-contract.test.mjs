// The contract of the Settings page with the CLI: the default each project
// field shows, each value its control sends, and that a value the CLI gives
// back shows as itself. The CLI's half, `config/contract_tests.rs`, gives the
// same fixture to the real `config set`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { loadComponent } from "./harness.mjs";
import { WB_SETTINGS } from "../assets/ui/wb-settings.ts";

const CONTRACT = JSON.parse(readFileSync(new URL("fixtures/settings/contract.json", import.meta.url), "utf8"));

// A text field takes any text: one real value of each.
const TEXT = {
  "queue.assignee": "@me",
  base_branch: "origin/develop",
  "events.url": "https://sink.example/hook",
  "opencode.model": "kimi-for-coding/k2p7",
};

const control = (it, value) =>
  it.type === "toggle" ? { type: "checkbox", checked: value } : { type: it.type, value: String(value) };

// What the operator can put in the control of `it`, as the dialog draws it.
function entries(s, it) {
  if (it.type === "toggle") return [true, false];
  if (it.type === "number") return [it.min, it.max].filter((n) => n !== undefined);
  if (it.type === "text") return [TEXT[it.key]];
  return s.fieldChoices(it).map((c) => c.value);
}

// The value a list or a field shows for `stored`, a value of `config get --json`.
async function shownFor(s, config, it, stored) {
  config[it.key] = stored;
  await s.readSettings();
  if (it.type !== "select") return s.settings[it.key];
  const shown = s.fieldChoices(it).filter((c) => c.value === s.settings[it.key]);
  assert.equal(shown.length, 1, `${it.key}: ${stored} is one choice of the list`);
  return shown[0].label;
}

// `config get --json` gives a toggle as a boolean and a number as a number.
function asStored(it, sent) {
  if (it.type === "toggle") return sent === "true";
  return it.type === "number" ? Number(sent) : sent;
}

// The dialog of an open project, with the reply of `config.get` and the writes it sent.
async function openDialog() {
  const { scope: s, shell, window } = loadComponent("wbSettingsDialog");
  const config = {};
  const sent = [];
  window.WBDaemon.observe = (verb, payload) => {
    if (verb === "config.get") return Promise.resolve({ status: "ok", config });
    sent.push([verb, payload.value]);
    return Promise.resolve({ status: "ok" });
  };
  shell.$store.projects.setOpen("owner/repo");
  await s.readSettings();
  return { s, config, sent };
}

// Every value the control of `it` sends, after each was checked to show as itself.
async function sentBy({ s, config, sent }, it) {
  if (it.readonly === true) return [];
  sent.length = 0;
  for (const value of entries(s, it)) {
    // oxlint-disable-next-line no-await-in-loop -- one control at a time, as an operator does
    await s.changeSetting(it, control(it, value));
  }
  if (it.type === "select") assert.equal(sent[0][0], "config.unset", `${it.key}: the first choice removes the key`);
  const sends = sent.filter(([verb]) => verb === "config.set").map(([, value]) => value);
  for (const value of sends) {
    const stored = asStored(it, value);
    // oxlint-disable-next-line no-await-in-loop -- each read replaces the values of the one before
    assert.equal(await shownFor(s, config, it, stored), stored, `${it.key}: ${value} shows as itself`);
  }
  return sends;
}

test("the contract fixture is what the page shows and sends, and the page shows what comes back", async () => {
  const dialog = await openDialog();
  const page = {};
  const sections = WB_SETTINGS.filter((sec) => dialog.s.savedScope(sec) === "project");
  for (const it of sections.flatMap((sec) => sec.items)) {
    // oxlint-disable-next-line no-await-in-loop -- one dialog, one item at a time
    page[it.key] = { default: it.default === "" ? null : it.default, sends: await sentBy(dialog, it) };
  }
  assert.deepEqual(page, CONTRACT);
});

// A save goes to the open project or to this browser: nothing saves a key of the daemon.
test("a section saved in the daemon has a body of its own and no items", () => {
  const { scope: s } = loadComponent("wbSettingsDialog");
  const sections = WB_SETTINGS.filter((sec) => s.savedScope(sec) === "daemon");
  assert.ok(sections.length > 0);
  assert.deepEqual(sections.flatMap((sec) => sec.items.map((it) => it.key)), []);
});
