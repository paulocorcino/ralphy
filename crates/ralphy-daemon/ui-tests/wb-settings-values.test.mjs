// The values the Settings dialog shows for a project: after a refusal, after a
// change of project, for a list, and for the token the page never receives.
import { test } from "node:test";
import assert from "node:assert/strict";
import { loadComponent } from "./harness.mjs";
import { WB_SETTINGS } from "../assets/ui/wb-settings.ts";

const itemOf = (key) => WB_SETTINGS.flatMap((s) => s.items).find((it) => it.key === key);
const sectionOf = (key) => WB_SETTINGS.find((s) => s.items.some((it) => it.key === key));
const settle = () => new Promise((r) => { setImmediate(r); });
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
  assert.deepEqual(said, refusedEdits().map(() => "The daemon did not answer. The change may have been saved."));
});

test("a change that was stored before the error or the lost answer shows as stored", async () => {
  const config = {};
  for (const end of [() => ({ status: "error", message: "could not write .gitignore" }), () => Promise.reject(new Error("offline"))]) {
    config["claude.console_name"] = false;
    // oxlint-disable-next-line no-await-in-loop -- one dialog at a time
    const { s } = await openDialog(config, () => {
      config["claude.console_name"] = true;
      return end();
    });
    const el = { type: "checkbox", checked: true };
    // oxlint-disable-next-line no-await-in-loop -- one dialog at a time
    await s.changeSetting(itemOf("claude.console_name"), el);
    assert.equal(el.checked, true);
    assert.equal(s.settings["claude.console_name"], true);
  }
});

test("the saves of a page go one at a time, in the order of the clicks", async () => {
  const { s, window } = await openDialog({});
  const waiting = [];
  window.WBDaemon.observe = (_verb, { key, value }) =>
    new Promise((resolve, reject) => { waiting.push({ sent: `${key}=${value}`, resolve, reject }); });
  const saves = [
    s.saveSetting("claude.console_name", true),
    s.saveSetting("base_branch", "dev"),
    s.saveSetting("claude.console_name", false),
  ];
  for (const sent of ["claude.console_name=true", "base_branch=dev", "claude.console_name=false"]) {
    // oxlint-disable-next-line no-await-in-loop -- one reply at a time is the point
    await settle();
    assert.deepEqual(waiting.map((w) => w.sent), [sent]);
    waiting.pop().resolve({ status: "ok" });
  }
  await Promise.all(saves);
  assert.equal(s.settings["claude.console_name"], false);
});

test("a number the browser cannot read is not sent, and the stored value comes back", async () => {
  const sent = [];
  const { s, said } = await openDialog({ "claude.console_context_limit": 250_000 }, (verb) => {
    sent.push(verb);
    return { status: "ok" };
  });
  const el = { type: "number", value: "", validity: { badInput: true } };
  await s.changeSetting(itemOf("claude.console_context_limit"), el);
  assert.deepEqual([sent, said, el.value], [[], ["Enter a number."], "250000"]);
  await s.changeSetting(itemOf("claude.console_context_limit"), { ...el, value: "", validity: { badInput: false } });
  assert.deepEqual(sent, ["config.unset"], "an emptied field is still the default");

  // Typed while a save of the same field runs: the value that was sent comes back.
  const busy = { type: "number", value: "300000", validity: { badInput: false } };
  const save = s.changeSetting(itemOf("claude.console_context_limit"), busy);
  Object.assign(busy, { value: "", validity: { badInput: true } });
  s.refuseUnreadable(itemOf("claude.console_context_limit"), busy);
  assert.equal(busy.value, "300000");
  await save;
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

// This covers the values the bindings are given. That Alpine then leaves the text alone is
// checked in a browser: tests/browser/settings/wb_settings_edits.py.
test("the bindings give a control its own edit back until that edit is saved", async () => {
  const it = itemOf("base_branch");
  const el = { type: "text", value: "first" };
  const { s } = await openDialog({ base_branch: "old" }, () => {
    el.value = "second";
    return { status: "ok" };
  });
  assert.equal(s.fieldValue(it, el), "old", "no edit: the stored value");
  const save = s.changeSetting(it, el);
  assert.equal(s.fieldValue(it, el), "first");
  await save;
  assert.deepEqual([el.value, s.settings.base_branch, s.fieldValue(it, el)], ["second", "first", "second"]);
  await s.changeSetting(it, el);
  s.settings.base_branch = "from the terminal";
  assert.equal(s.fieldValue(it, el), "from the terminal", "the edit was saved: the stored value again");

  const box = { type: "checkbox", checked: true };
  const list = { type: "select-one", value: "opus" };
  const option = (value) => ({ value, closest: () => list });
  const saves = [
    s.changeSetting(itemOf("claude.console_name"), box),
    s.changeSetting(itemOf("claude.plan_model"), list),
  ];
  assert.equal(s.fieldOn(itemOf("claude.console_name"), box), true);
  const chosen = ["opus", "unset"].map((v) => s.fieldChoice(itemOf("claude.plan_model"), option(v)));
  assert.deepEqual(chosen, [true, false]);
  await Promise.all(saves);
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
  await settle();
  const sentTo = (verb, repo) => waiting.find((w) => w.verb === verb && w.repo === repo);
  const [save, oldRead, read] = [sentTo("config.set", "o/a"), sentTo("config.get", "o/a"), sentTo("config.get", "o/b")];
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
  await open(null);
  assert.equal(s.settingsError, "", "no project: no error of the one that was closed");
  await open("o/c");
  window.WBDaemon.observe = () => Promise.resolve(ok({}));
  await s.readSettings();
  assert.equal(s.settingsError, "", "a good read ends the error");

  window.WBDaemon.observe = () => Promise.resolve(ok({ "events.url": "https://of-c.example" }));
  await s.readSettings();
  window.WBDaemon.observe = () => Promise.resolve({ status: "error", message: "not JSON" });
  await s.readSettings();
  assert.equal(s.fieldDisabled(sectionOf("base_branch"), itemOf("base_branch")), true, "a failed read: no edit");
  await open(null);
  assert.deepEqual([s.settings["events.url"], s.settingsError], ["", ""], "a closed project leaves nothing");
});

test("a read that started before a save does not bring the old value back", async () => {
  const { s, window } = await openDialog({ base_branch: "old" });
  const reads = [];
  window.WBDaemon.observe = (verb) =>
    verb === "config.get" ? new Promise((r) => { reads.push(r); }) : Promise.resolve({ status: "ok" });
  const reread = s.readSettings();
  await s.saveSetting("base_branch", "new");
  reads[0](ok({ base_branch: "old" }));
  await settle();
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

test("a list of names shows one on each line, and a name with a comma is not sent", async () => {
  const sent = [];
  const { s, said } = await openDialog({ "worktree.copy": [".env", "a,b"] }, (verb, payload) => {
    sent.push([verb, payload.value]);
    return { status: "ok" };
  });
  assert.equal(s.settings["worktree.copy"], ".env\na,b");
  const el = { type: "textarea", value: ".env\na,b\nc" };
  await s.changeSetting(itemOf("worktree.copy"), el);
  assert.deepEqual([sent, el.value], [[], ".env\na,b"]);
  assert.deepEqual(said, ["Put one name on each line. For a name with a comma, edit .ralphy/settings.json."]);
  await s.changeSetting(itemOf("worktree.copy"), { type: "textarea", value: " \n" });
  assert.equal(sent[0][0], "config.unset", "no name removes the setting");
});
