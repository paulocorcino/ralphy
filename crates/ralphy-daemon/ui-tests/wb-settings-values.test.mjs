// The values the Settings dialog shows for a project: after a refusal, after a
// change of project, for a list, and for the token the page never receives.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent } from "./harness.mjs";
import { WB_SETTINGS } from "../assets/ui/wb-settings.ts";

const itemOf = (key) => WB_SETTINGS.flatMap((s) => s.items).find((it) => it.key === key);
const sectionOf = (key) => WB_SETTINGS.find((s) => s.items.some((it) => it.key === key));
const ok = (config) => ({ status: "ok", config });

// The dialog of `slug` with the daemon's `config.get` value. `answer` gives the
// reply to a write.
async function openDialog(config, answer = () => ({ status: "ok" })) {
  const { scope: s, shell, window } = loadComponent("wbSettingsDialog");
  const said = [];
  shell.$store.modals.toast = (m) => said.push(m);
  shell.$store.projects.setOpen("o/a");
  window.WBDaemon.observe = (verb, payload) =>
    Promise.resolve().then(() => (verb === "config.get" ? ok(config) : answer(verb, payload)));
  await s.readSettings();
  return { s, shell, window, said };
}

// Three edits as the browser leaves the control, each with the value stored before it.
const refusedEdits = () => [
  ["claude.plan_model", { type: "select-one", value: "sonnet" }, "claude-opus-5-6"],
  ["claude.console_name", { type: "checkbox", checked: false }, true],
  ["claude.console_context_limit", { type: "number", value: "5" }, "250000"],
];

test("a refusal and no answer both put the stored value back in the control, and say why", async () => {
  let answer = { status: "error", message: "a run holds the lock" };
  const { s, said } = await openDialog(
    { "claude.plan_model": "claude-opus-5-6", "claude.console_name": true, "claude.console_context_limit": 250_000 },
    () => answer,
  );
  const refused = async () => {
    for (const [key, el, stored] of refusedEdits()) {
      // oxlint-disable-next-line no-await-in-loop -- one edit at a time, as an operator does
      await s.changeSetting(itemOf(key), el);
      assert.equal(el.type === "checkbox" ? el.checked : el.value, stored, key);
      assert.equal(String(s.settings[key]), String(stored), key);
    }
  };
  await refused();
  assert.deepEqual(new Set(said), new Set(["Could not change the setting: a run holds the lock."]));
  said.length = 0;
  answer = Promise.reject(new Error("offline"));
  await refused();
  assert.deepEqual(said, refusedEdits().map(() => "Could not change the setting: the daemon did not answer."));
});

test("an emptied field shows its default again", async () => {
  const { s } = await openDialog({ base_branch: "develop", "claude.max_minutes_per_issue": 30 });
  for (const [key, shown] of [["base_branch", "origin/main"], ["claude.max_minutes_per_issue", "0"]]) {
    const el = { type: "text", value: "" };
    // oxlint-disable-next-line no-await-in-loop -- one edit at a time, as an operator does
    await s.changeSetting(itemOf(key), el);
    assert.equal(el.value, shown, key);
  }
});

test("an edit made while the save runs stays in the control", async () => {
  const el = { type: "text", value: "first" };
  const { s } = await openDialog({}, () => {
    el.value = "second";
    return { status: "ok" };
  });
  await s.changeSetting(itemOf("base_branch"), el);
  assert.equal(el.value, "second");
});

test("a project never shows the values, the error or the late reply of another one", async () => {
  const { s, shell, window } = await openDialog({ "claude.plan_model": "sonnet" });
  const waiting = [];
  window.WBDaemon.observe = (verb, { repo }) =>
    new Promise((resolve) => { waiting.push({ verb, repo, resolve }); });
  const open = (slug) => {
    shell.$store.projects.setOpen(slug);
    return s.readSettings();
  };

  const saveA = s.saveSetting("base_branch", "of-a");
  const readA = open("o/a");
  const readB = open("o/b");
  assert.equal(s.settings["claude.plan_model"], "unset", "the value of the other project is gone at once");
  assert.equal(s.fieldDisabled(sectionOf("base_branch"), itemOf("base_branch")), true, "not read yet: no edit");
  const [save, oldRead, read] = waiting;
  read.resolve(ok({ "claude.plan_model": "opus" }));
  await readB;
  oldRead.resolve(ok({ "claude.plan_model": "of-a" }));
  save.resolve({ status: "ok" });
  await Promise.all([readA, saveA]);
  assert.equal(s.settings["claude.plan_model"], "opus");
  assert.equal(s.settings.base_branch, "origin/main");
  assert.equal(s.fieldDisabled(sectionOf("base_branch"), itemOf("base_branch")), false);

  window.WBDaemon.observe = () => Promise.resolve({ status: "error", message: "not JSON" });
  await open("o/c");
  assert.equal(s.settings["claude.plan_model"], "unset", "a failed read shows no value of the last project");
  assert.notEqual(s.settingsError, "");
  window.WBDaemon.observe = () => Promise.resolve(ok({}));
  await s.readSettings();
  assert.equal(s.settingsError, "", "a good read ends the error");
});

test("a read that started before a save does not bring the old value back", async () => {
  const { s, window } = await openDialog({ base_branch: "old" });
  const reads = [];
  window.WBDaemon.observe = (verb) =>
    verb === "config.get" ? new Promise((r) => { reads.push(r); }) : Promise.resolve({ status: "ok" });
  const reread = s.readSettings();
  await s.saveSetting("base_branch", "new");
  reads[0](ok({ base_branch: "old" }));
  await new Promise((r) => { setImmediate(r); });
  assert.equal(s.settings.base_branch, "new");
  assert.equal(reads.length, 2, "it reads again");
  reads[1](ok({ base_branch: "new" }));
  await reread;
  assert.equal(s.settings.base_branch, "new");
});

test("a list starts with its default and shows a stored value it does not know", async () => {
  const { s } = await openDialog({ "claude.plan_model": "claude-opus-5-6" });
  const labels = (key) => s.fieldChoices(itemOf(key)).map((c) => c.label);
  assert.deepEqual(labels("claude.plan_model"), ["Default (opus)", "opus", "sonnet", "claude-opus-5-6"]);
  assert.deepEqual(labels("claude.plan_effort"), ["Default (not set)", "low", "medium", "high", "xhigh", "max"]);
  assert.deepEqual(labels("consoles.key_bar"), ["Default (not set)", "on", "off"]);
});

test("the subagent switch needs a model, and one that is on can still go off", async () => {
  const key = "claude.console_subagent_model_force";
  const off = async (config) => (await openDialog(config)).s.fieldDisabled(sectionOf(key), itemOf(key));
  assert.equal(await off({}), true);
  assert.equal(await off({ "claude.console_subagent_model": "haiku" }), false);
  assert.equal(await off({ [key]: true }), false);
});

test("the events section belongs to the open project, and takes no edit without one", async () => {
  const { s, shell, said } = await openDialog({ "events.url": "https://a.example", "events.token": "*****6789" });
  const events = sectionOf("events.url");
  assert.equal(s.settings["events.token"], "Set");
  assert.equal(s.fieldDisabled(events, itemOf("events.url")), false);
  assert.match(s.scopeLabel(events), /^Project · /u);

  shell.$store.projects.setOpen(null);
  await s.readSettings();
  assert.equal(s.settings["events.url"], "");
  assert.equal(s.settings["events.token"], "", "no project: no claim");
  assert.equal(s.fieldDisabled(events, itemOf("events.url")), true);
  assert.equal(s.fieldHint(events, itemOf("events.url")), "Open a project to edit its settings");
  await s.saveSetting("events.url", "https://lost.example");
  assert.deepEqual(said, ["Could not change the setting: no project is open."]);

  const noToken = await openDialog({ "events.token": null });
  assert.equal(noToken.s.settings["events.token"], "Not set");
  const closed = await openDialog({ "events.token": "(the secrets are closed)" });
  assert.equal(closed.s.settings["events.token"], "Could not be read");
});
