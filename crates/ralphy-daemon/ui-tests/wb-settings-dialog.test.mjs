// Unit tests for assets/ui/wb-settings-dialog.ts, the Settings dialog's Alpine
// component. It is built with `loadComponent`, so every test here also fails
// when the component reads a shell() name it does not list in `uses`, or
// assigns a shell() field (ADR-0073 D4). The schema itself (`wb-settings.ts`)
// is tested in wb-settings.test.mjs.
// oxlint-disable-next-line eslint/max-classes-per-file -- a fake class per object the test stands in for
import { test } from "node:test";
import assert from "node:assert/strict";
import { assembledPage, loadComponent, loadShell, partMarkup, runIn as evalIn, swapFetch, valueIn, withoutComments } from "./harness.mjs";
import { WB_SETTINGS } from "../assets/ui/wb-settings.ts";

// The part that holds the dialog's markup, with the Devices section inside it.
const PART = "wb-settings-dialog.part.html";

// The element that holds the dialog's component, up to its `>`.
const wrapperTag = () => {
  const html = partMarkup(PART);
  const at = html.indexOf('x-data="wbSettingsDialog"');
  return html.slice(html.lastIndexOf("<div", at), html.indexOf(">", at) + 1);
};
const handlerOf = (event) => wrapperTag().match(new RegExp(`@${event}\\.window="([^"]*)"`, "u"))[1];

// The dialog with a daemon that records each `observe` call. `saveSetting`
// ends by announcing on the page's real `WB` bus.
async function withDialog(run) {
  const { scope: state, shell, window } = loadComponent("wbSettingsDialog");
  const calls = [];
  window.WBDaemon = {
    observe: (verb, payload) => {
      calls.push({ verb, payload });
      return Promise.resolve({ status: "ok", config: {} });
    },
  };
  // A repo must be open and read, or no project setting is written.
  shell.$store.projects.setOpen("owner/repo");
  await state.readSettings();
  calls.length = 0;
  return await run(state, calls);
}

test("turning a toggle off SETS false — it does not unset the key", async () => {
  await withDialog(async (s, calls) => {
    await s.saveSetting("claude.console_name", false);
    assert.deepEqual(calls.at(-1), {
      verb: "config.set",
      payload: { repo: "owner/repo", key: "claude.console_name", value: "false" },
    });
    // The saved value is what the checkbox re-renders off, and
    // `:checked="settings[key] === true"` needs a real boolean to read false.
    assert.equal(s.settings["claude.console_name"], false);

    await s.saveSetting("claude.console_name", true);
    assert.deepEqual(calls.at(-1), {
      verb: "config.set",
      payload: { repo: "owner/repo", key: "claude.console_name", value: "true" },
    });
    assert.equal(s.settings["claude.console_name"], true);
  });
});

// The control that gives the test above its meaning: emptying a TEXT field is
// what `config.unset` is for. Were the falsy check widened to catch `false`,
// this case would keep passing and the boolean one would silently start
// clearing keys instead of writing them.
test("an emptied value still unsets, and that is a different verb", async () => {
  await withDialog(async (s, calls) => {
    for (const empty of ["", "unset", null]) {
      await s.saveSetting("claude.plan_model", empty);
      assert.equal(calls.at(-1).verb, "config.unset", `${JSON.stringify(empty)} must unset`);
    }
  });
});

test("a client-scoped key never reaches the daemon", async () => {
  await withDialog(async (s, calls) => {
    await s.saveSetting("consoles.key_bar", "on");
    assert.equal(calls.length, 0, "a per-browser choice must not land in a repo's settings.json");
  });
});

// The notification switch asks the browser when it turns on, keeps the
// answer in this browser, and a refusal puts the field back to off.
test("the notification switch is saved in this browser, and a refusal turns it off", async (t) => {
  const saved = ["localStorage", "Notification"].map((n) => [n, Object.getOwnPropertyDescriptor(globalThis, n)]);
  t.after(() => {
    for (const [n, d] of saved) {
      if (d) Object.defineProperty(globalThis, n, d);
      else delete globalThis[n];
    }
  });
  const map = new Map();
  globalThis.localStorage = { getItem: (k) => map.get(k) ?? null, setItem: (k, v) => map.set(k, String(v)) };
  let answer = "granted";
  globalThis.Notification = {
    permission: "default",
    requestPermission: () => Promise.resolve(answer),
  };
  const flashed = [];
  const { scope: s, window } = loadComponent("wbSettingsDialog", {
    magics: { $store: { modals: { toast: (m) => flashed.push(m) }, projects: { openSlug: null } } },
  });
  const calls = [];
  window.WBDaemon = { observe: (verb) => Promise.resolve(calls.push(verb)) };
  const notify = () => JSON.parse(map.get("wb.view.v1") || "{}").notify;

  await s.saveSetting("notifications.browser", true);
  assert.equal(notify(), true);
  assert.equal(s.settings["notifications.browser"], true);
  await s.saveSetting("notifications.browser", false);
  assert.equal(notify(), false);

  answer = "denied";
  await s.saveSetting("notifications.browser", true);
  assert.equal(notify(), false, "a refusal is not kept as on");
  assert.equal(s.settings["notifications.browser"], false, "the field goes back to off");
  assert.deepEqual(flashed, ["The browser did not allow notifications."]);
  assert.deepEqual(calls, [], "a per-browser choice must not reach the daemon");
});

// The test button shows one notification whether the switch is on or off,
// and says why when the browser cannot show it.
test("the test notification is shown with the switch off, and a block says why", async (t) => {
  const saved = ["localStorage", "Notification"].map((n) => [n, Object.getOwnPropertyDescriptor(globalThis, n)]);
  t.after(() => {
    for (const [n, d] of saved) {
      if (d) Object.defineProperty(globalThis, n, d);
      else delete globalThis[n];
    }
  });
  const map = new Map();
  globalThis.localStorage = { getItem: (k) => map.get(k) ?? null, setItem: (k, v) => map.set(k, String(v)) };
  const shown = [];
  let answer = "granted";
  globalThis.Notification = class {
    static permission = "default";
    static requestPermission() {
      return Promise.resolve(answer);
    }
    constructor(title, options) {
      shown.push({ title, ...options });
    }
  };
  const { scope: s, window } = loadComponent("wbSettingsDialog", {
    magics: { $store: { modals: { toast: () => {} }, projects: { openSlug: null } } },
  });
  window.isSecureContext = true;
  assert.equal(s.notifyTestNote, "");

  await s.testNotify();
  assert.deepEqual(
    shown.map((n) => [n.title, n.tag]),
    [["Ralphy", "ralphy-test"]],
  );
  assert.match(s.notifyTestNote, /took the test notification/u);
  assert.equal(JSON.parse(map.get("wb.view.v1") || "{}").notify, undefined, "the switch is not touched");

  answer = "denied";
  await s.testNotify();
  assert.equal(shown.length, 1, "a blocked page shows none");
  assert.match(s.notifyTestNote, /blocks notifications/u);

  delete globalThis.Notification;
  window.isSecureContext = false;
  await s.testNotify();
  assert.match(s.notifyTestNote, /https:\/\/ address or from localhost/u);
});

// The console text size is the same `font` field the key bar's A−/A+ write, so
// the setting and the buttons never disagree. `wb-client-view.js` reads a BARE
// `localStorage`; a Map-backed one stands in for the browser's for this test.
test("the console text size is saved to the view store, held to the key bar's range", async () => {
  const real = globalThis.localStorage;
  const map = new Map();
  globalThis.localStorage = {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, String(v)),
  };
  try {
    const font = () => JSON.parse(map.get("wb.view.v1") || "{}").font;

    await withDialog(async (s, calls) => {
      await s.saveSetting("consoles.font_size", "12");
      assert.equal(font(), 12);
      assert.equal(s.settings["consoles.font_size"], 12);
      await s.saveSetting("consoles.font_size", "40");
      assert.equal(font(), 28, "above the range: the largest size");
      assert.equal(s.settings["consoles.font_size"], 28, "the field shows the size used");
      await s.saveSetting("consoles.font_size", "");
      assert.equal(font(), 15, "an emptied field is the default size");
      assert.equal(calls.length, 0, "a per-browser choice must not reach the daemon");
    });
  } finally {
    if (real === undefined) delete globalThis.localStorage;
    else globalThis.localStorage = real;
  }
});

// `openSettings()` merges `config.get` over the schema defaults with
// `k in this.settings` — a key the schema never seeded is dropped on the floor,
// and the control then renders its default forever while the repo says
// otherwise. Seeding is what makes the read-back work, so it is asserted for
// every key rather than for the new one.
test("the dialog names the open project, and a section's component shows only for its own section", () => {
  const { scope: s, shell } = loadComponent("wbSettingsDialog");
  assert.equal(s.projectOpen(), false);
  assert.equal(s.projectScopeLabel(), "Project · none open");
  assert.equal(s.projectSectionHint(), "Open a project to edit its settings");
  shell.$store.projects.setOpen("owner/repo");
  assert.equal(s.projectOpen(), true);
  assert.equal(s.projectSectionHint(), "");
  assert.equal(s.scopeLabel({ scope: "client" }), "This browser only");
  assert.equal(s.scopeLabel({ scope: "daemon" }), "Daemon · all projects");
  assert.match(s.scopeLabel({ scope: "project" }), /^Project · .+/u);
  s.settingsSection = "devices";
  assert.equal(s.sectionShown("devices", "devices"), false, "a closed dialog shows no section");
  s.settingsOpen = true;
  assert.equal(s.sectionShown("devices", "devices"), true);
  assert.equal(s.sectionShown("telegram", "devices"), false);
  assert.equal(s.fieldHint({ scope: "project" }, { readonly: true }), "Read-only. See the note below.");
  assert.equal(s.fieldId({ key: "claude.plan_model" }), "set-claude-plan_model");
  assert.equal(s.daemonGroupLabel(), "Daemon");
  shell.$store.connection.identityName = "anvil";
  assert.equal(s.daemonGroupLabel(), "Daemon · anvil");
});

test("every schema key is seeded, so config.get can merge over it", () => {
  const { scope: state } = loadComponent("wbSettingsDialog");
  for (const section of WB_SETTINGS) {
    for (const item of section.items) {
      assert.ok(
        item.key in state.settings,
        `${item.key} is rendered but never seeded — config.get would not reach it`,
      );
    }
  }
  assert.equal(state.settings["claude.console_name"], false, "the name is off until asked for");
  assert.equal(
    state.settings["claude.console_classic_screen"],
    false,
    "the classic view is off until asked for: Claude chooses its own view",
  );
});

test("a failed settings read says so, and a project setting is not written", async () => {
  const { scope: state, shell, window } = loadComponent("wbSettingsDialog");
  const verbs = [];
  window.WBDaemon.observe = (verb) => {
    verbs.push(verb);
    return Promise.resolve(verb === "config.get" ? { status: "error", message: "settings.json is not JSON" } : { status: "ok" });
  };
  window.WBView.read = () => ({});
  shell.$store.projects.setOpen("o/r");
  shell.$store.modals.toast = () => {};
  state.openSettings();
  for (let i = 0; i < 5; i++) await new Promise((r) => { setImmediate(r); });
  assert.equal(state.settingsError, "Could not read the settings: settings.json is not JSON.");
  await state.saveSetting("queue.label", "ready");
  assert.deepEqual(verbs, ["config.get"], "no config.set over values never read");
});

test("a settings read copies the project's values, but not the masked token, a null, or a key the panel lacks", async () => {
  const { scope: state, shell, window } = loadComponent("wbSettingsDialog");
  window.WBDaemon.observe = () => Promise.resolve({
    status: "ok",
    config: { "events.url": "https://e.example", "claude.plan_model": null, "events.token": "****", "no.such.key": 1 },
  });
  shell.$store.projects.setOpen("o/r");
  // The value of the project that was open before this one.
  state.settings["claude.plan_model"] = "sonnet";
  state.readSettings();
  for (let i = 0; i < 5; i++) await new Promise((r) => { setImmediate(r); });
  assert.equal(state.settings["events.url"], "https://e.example");
  assert.equal(state.settings["claude.plan_model"], "unset", "a null shows the default");
  assert.equal(state.settings["events.token"], "Set", "the mask is never copied");
  assert.equal("no.such.key" in state.settings, false);
  assert.equal(state.settingsError, "");
});

test("the dialog lists at most 12 shell() names, and shell() has each one", () => {
  const { data, shell } = loadComponent("wbSettingsDialog");
  assert.ok(data.uses.length <= 12, `${data.uses.length} names: ${data.uses.join(", ")}`);
  for (const name of data.uses) assert.ok(name in shell, name);
  // The dialog's members left shell(): one owner for each name.
  for (const name of Object.keys(data)) {
    if (name !== "uses") assert.ok(!(name in shell), `shell() still has ${name}`);
  }
});

// pin: the opener sends the event and the element's handler opens the dialog —
// the wiring is only in the markup, so the test runs its text.
test("the rail button asks the dialog to open with workbench:settings-open, and shows the modal stack", () => {
  const html = withoutComments(assembledPage("index.html"));
  const at = html.indexOf('title="Settings"');
  const button = html.slice(html.lastIndexOf("<button", at), at);
  const click = button.match(/@click="([^"]*)"/u)[1];
  const active = button.match(/:class="([^"]*)"/u)[1];
  assert.match(wrapperTag(), /@workbench:settings-open\.window="openSettings\(\)"/u);

  // The opener runs in shell() scope: it asks the menus to close (the account
  // menu hears it, wb-account.test.mjs) and sends the event.
  const loaded = loadShell();
  const { scope: state } = loadComponent("wbSettingsDialog", { from: loaded });
  const sent = [];
  loaded.window.dispatchEvent = (e) => sent.push(e.type);
  evalIn(loaded.state, click);
  assert.deepEqual(sent, ["workbench:menus-close", "workbench:settings-open"]);

  // The dialog's element hears it and opens.
  loaded.window.WBView.read = () => ({});
  evalIn(state, handlerOf("workbench:settings-open"));
  assert.equal(state.settingsOpen, true);

  // The button reads the modal stack, never the dialog's flag.
  const scrimEl = { querySelector: () => null };
  assert.equal(valueIn(loaded.state, active).active, false, "no modal: not active");
  loaded.state.$store.modals.modalOpened("settingsOpen", scrimEl);
  assert.equal(valueIn(loaded.state, active).active, true, "Settings on the modal stack: active");
  loaded.state.$store.modals.modalClosed("settingsOpen");
  assert.equal(valueIn(loaded.state, active).active, false);
});

test("log off closes the dialog with the workbench:log-off event", async () => {
  const sent = [];
  const loaded = loadShell({ window: { dispatchEvent: (e) => sent.push(e) } });
  const { scope: state } = loadComponent("wbSettingsDialog", { from: loaded });
  state.settingsOpen = true;
  await loaded.state.$store.connection.logOff();
  const ev = sent.find((e) => e.type === "workbench:log-off");
  assert.ok(ev, `log off sends workbench:log-off on the window; sent ${sent.map((e) => e.type)}`);

  evalIn(state, handlerOf("workbench:log-off"));
  assert.equal(state.settingsOpen, false);
});

test("the open dialog reads its settings again when the page or the project changes, and a closed one does not", () => {
  const sent = [];
  const loaded = loadShell({ window: { dispatchEvent: (e) => sent.push(e) } });
  const { scope: state } = loadComponent("wbSettingsDialog", { from: loaded });
  loaded.state.$store.tabs.tabs = loaded.state.$store.tabs.tabs.filter((t) => t.id !== "spend");
  loaded.state.$store.connection.rereadOpenPanels();
  const ev = sent.find((e) => e.type === "workbench:panels-reread");
  assert.ok(ev, `rereadOpenPanels sends workbench:panels-reread on the window; sent ${sent.map((e) => e.type)}`);

  const reads = [];
  state.readSettings = () => reads.push("settings");
  for (const event of ["workbench:panels-reread", "workbench:project-changed"]) {
    state.settingsOpen = false;
    evalIn(state, handlerOf(event));
    assert.deepEqual(reads, [], `${event}: a closed dialog reads nothing`);
    state.settingsOpen = true;
    evalIn(state, handlerOf(event));
    assert.deepEqual(reads.splice(0), ["settings"], event);
  }
});

// The Daemon section says how the secrets of this daemon are kept only when nothing protects
// them. The markup reads one member, `protectionLine`.
test("the protection line shows only when nothing protects", async (t) => {
  const { scope: state } = loadComponent("wbSettingsDialog");
  const levels = [
    ["system", ""],
    ["this-machine", ""],
    [null, ""],
    ["owner-only", "Not protected: a copy opens anywhere"],
  ];
  for (const [level, line] of levels) {
    swapFetch(t, () =>
      Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ protection_level: level }) }),
    );
    await state.readProtection();
    assert.equal(state.protectionLine, line, `level ${level}`);
  }
  swapFetch(t, () => Promise.reject(new Error("no answer")));
  await state.readProtection();
  assert.equal(state.protectionLine, "", "a daemon that does not answer: no claim");
  assert.match(partMarkup(PART), /x-show="protectionLine !== ''"[\s\S]*x-text="protectionLine"/u);
});

// The Runs panel shows `flash`, and it is behind this dialog: a refusal goes to the toast.
test("a value the daemon refuses is said in a toast, and an empty one goes back to the default", async () => {
  const { scope: state, shell, window } = loadComponent("wbSettingsDialog");
  let calls = [];
  window.WBDaemon.observe = (verb, args) => {
    calls.push([verb, args.key]);
    return Promise.resolve(verb === "config.set" ? { status: "error", message: "too small" } : { status: "ok", config: {} });
  };
  shell.$store.projects.setOpen("o/r");
  await state.readSettings();
  calls = [];
  const said = [];
  shell.$store.modals.toast = (m) => said.push(m);
  await state.saveSetting("claude.console_context_limit", "5000");
  await state.saveSetting("claude.console_context_limit", "");
  assert.deepEqual(said, ["Could not change the setting: too small."]);
  assert.deepEqual(calls.filter(([verb]) => verb !== "config.get"), [
    ["config.set", "claude.console_context_limit"],
    ["config.unset", "claude.console_context_limit"],
  ]);
});
