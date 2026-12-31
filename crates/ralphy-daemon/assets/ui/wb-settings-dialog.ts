/* ---------------------------------------------------------------------------
   The Settings dialog: the data-driven knobs (schema in wb-settings.ts), the
   daemon's `config.get`/`config.set`/`config.unset`, and the desk history.

   `settingsDialog` is the Alpine component `wbSettingsDialog`. It reaches
   `shell()` only through the names in `uses` (ADR-0073 D4). It opens on the
   `workbench:settings-open` event; log off closes it with `workbench:log-off`,
   and a tab that becomes visible or a login makes it read its settings again,
   when it is open, with `workbench:panels-reread` (ADR-0073 D5). The Devices
   section inside it is its own component (`wbDevices`), nested one level
   deeper.

   `main.ts` registers it as `wbSettingsDialog` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { WBDeskHistory } from "./wb-desk-history.ts";
import { WBFail } from "./wb-fail.ts";
import { WBNotify, notifyTestText } from "./wb-notify.ts";
import { WB_SETTINGS } from "./wb-settings.ts";
import type { Item, Section } from "./wb-settings.ts";
import {
  controlValue,
  copyProjectConfig,
  emptyValues,
  keysSavedIn,
  listChoices,
  removesKey,
  savedScope,
  showInControl,
} from "./wb-settings-fields.ts";
import type { Choice, Control } from "./wb-settings-fields.ts";
import { fullTime } from "./wb-time.ts";

const OWNER_ONLY_WORDS = "Not protected: a copy opens anywhere";

// The browser notification switch: turning it on asks the browser, and a
// refusal puts the field back to off and says so.
async function saveNotifySetting(
  dialog: { settings: Record<string, unknown>; $store: AlpineMagics["$store"] },
  value: unknown,
) {
  const on = await WBNotify.turn(value === true);
  dialog.settings["notifications.browser"] = on;
  if (value === true && !on) dialog.$store.modals.toast("The browser did not allow notifications.");
}

/** One row of the Desk history section (`WBDeskHistory.rows`). */
type DeskRow = ReturnType<typeof WBDeskHistory.rows>[number];

// The client-scoped keys that hold more than a flag: the key bar's mode and
// the console text size. `settings` is the dialog's own, so the field shows
// what was used.
function saveClientSetting(settings: Record<string, unknown>, key: string, value: unknown) {
  // "unset" is the ABSENCE of a preference: written as null.
  if (key === "consoles.key_bar") {
    window.WBView.patch({ keys: value === "on" || value === "off" ? value : null });
  }
  // Held to the range the key bar steps through; an emptied field is
  // the default size. `setFont` writes the store and refits every console.
  if (key === "consoles.font_size") {
    const px = window.WBConsole.stepFont(value === "" ? NaN : Number(value), 0);
    settings[key] = window.WBConsole.setFont(px);
  }
}

// The run-lock-aware config Mutates; an empty/"unset" value clears the
// key. `observe` (not `spawn`) so a run-lock refusal surfaces (#207).
// Returns what to tell the operator, "" when the daemon saved it.
async function writeProjectSetting(slug: string, key: string, value: unknown): Promise<string> {
  try {
    const reply = await window.WBDaemon.observe(removesKey(value) ? "config.unset" : "config.set", {
      repo: slug,
      key,
      value: String(value),
    });
    if (!WBFail.isError(reply)) return "";
    return WBFail.failed(reply, "Could not change the setting: the daemon gave no reason.");
  } catch {
    return "Could not change the setting: the daemon did not answer.";
  }
}

// The resolved values of a project, or `null` and why they could not be read (ADR-0070 D3).
async function readProjectConfig(slug: string) {
  try {
    const reply = await window.WBDaemon.observe("config.get", { repo: slug });
    const config = reply.status === "ok" ? reply.config : null;
    if (config && typeof config === "object") return { config, error: "" };
    const fallback = "Could not read the settings: the daemon gave no reason.";
    return { config: null, error: WBFail.failed(reply, fallback) };
  } catch {
    return { config: null, error: "Could not read the settings: the daemon did not answer" };
  }
}

export function settingsDialog() {
  // Every `shell()` member this component's code or markup reads or calls.
  // `loadComponent` in ui-tests/harness.mjs fails on any other name, and the
  // type check fails on a name the code reads.
  return component([], {
    // Data-driven (schema in wb-settings.ts); the daemon persists via
    // `config.set`/`config.unset`.
    SETTINGS: WB_SETTINGS,
    // A password field exists only while this is true: in a closed modal the browser's password
    // manager still pairs it with the next text field.
    settingsOpen: false,
    // The daemon (machine-wide) group first; per-project sections follow.
    settingsSection: "daemon",
    settings: emptyValues(),

    // Keys held in this browser profile's view store (`scope: "client"`).
    CLIENT_KEYS: keysSavedIn("client"),

    // A project is open when the store names one; an empty slug names none.
    projectOpen() {
      return (this.$store.projects.openSlug ?? "") !== "";
    },
    projectIcon() {
      return this.projectOpen() ? "bi-folder2-open" : "bi-folder2";
    },
    projectScopeLabel() {
      const slug = this.$store.projects.openSlug ?? "";
      if (slug === "") return "Project · none open";
      return "Project · " + this.$store.projects.projectLabel(slug);
    },
    projectSectionHint() {
      return this.projectOpen() ? "" : "Open a project to edit its settings";
    },
    scopeLabel(sec: Section) {
      const scope = savedScope(sec);
      if (scope === "client") return "This browser only";
      if (scope === "daemon") return "Daemon · all projects";
      return this.projectScopeLabel();
    },
    daemonGroupLabel() {
      const name = this.$store.connection.identityName;
      return name === "" ? "Daemon" : `Daemon · ${name}`;
    },
    savedScope,
    needsProject(sec: Section) {
      return savedScope(sec) === "project" && !this.projectOpen();
    },
    fieldId(it: Item) {
      return `set-${it.key.replaceAll(".", "-")}`;
    },
    fieldChoices(it: Item): Choice[] {
      return listChoices(it, this.settings[it.key]);
    },
    // A project's field takes no edit until the project's own values are on the screen.
    fieldDisabled(sec: Section, it: Item) {
      if (it.readonly === true) return true;
      if (savedScope(sec) === "project" && !this.projectRead()) return true;
      // One that is on already can still be turned off.
      if (it.needs === undefined || this.settings[it.key] === true) return false;
      return removesKey(this.settings[it.needs]);
    },
    fieldHint(sec: Section, it: Item) {
      if (it.readonly === true) return "Read-only. See the note below.";
      return this.needsProject(sec) ? this.projectSectionHint() : "";
    },
    // The line of the Daemon section about the secrets of this daemon: only when nothing protects
    // them, in the words of the protection level (ADR-0109 D7).
    protectionLine: "",
    async readProtection() {
      try {
        const r = await apiFetch("GET /api/security/state");
        const state = r.ok ? await r.json() : null;
        this.protectionLine = state?.protection_level === "owner-only" ? OWNER_ONLY_WORDS : "";
      } catch {
        // A daemon that does not answer: the line makes no claim.
        this.protectionLine = "";
      }
    },
    // A section's own component exists only while the dialog shows that section.
    sectionShown(id: string, name: string) {
      return id === name && this.settingsOpen && this.settingsSection === name;
    },
    openSettings() {
      this.settingsOpen = true;
      // Client-scoped keys come from the view store; `config.get` has none.
      const view = window.WBView.read();
      this.settings["consoles.key_bar"] = view?.keys ?? "unset";
      this.settings["notifications.browser"] = WBNotify.isOn();
      // The size the consoles show now: the key bar's A−/A+ write the same field.
      this.settings["consoles.font_size"] = window.WBConsole.fontSize();
      void this.readSettings();
      void this.readProtection();
    },
    // The project whose values the page shows, "" while none was read: a field shows
    // only its default then, and a project setting is not written.
    settingsOf: "",
    projectRead() {
      return this.projectOpen() && this.settingsOf === this.$store.projects.openSlug;
    },
    // Why the open project's settings could not be read, or "".
    settingsError: "",
    // How many project settings this page saved: a read that started before the last one is old.
    settingSaves: 0,
    // The open repo's resolved config (`config.get`) over the defaults. A value of
    // the project that was open before never stays, and a late reply is dropped.
    async readSettings(): Promise<void> {
      const slug = this.$store.projects.openSlug ?? "";
      if (this.settingsOf !== slug) this.clearProjectValues();
      if (slug === "") return;
      const saves = this.settingSaves;
      const { config, error } = await readProjectConfig(slug);
      if (this.$store.projects.openSlug !== slug) return;
      if (this.settingSaves !== saves) return this.readSettings();
      this.settingsError = error;
      this.settingsOf = config === null ? "" : slug;
      if (config !== null) copyProjectConfig(this.settings, config);
    },
    clearProjectValues() {
      this.settingsOf = "";
      this.settingsError = "";
      const empty = emptyValues();
      for (const key of keysSavedIn("project")) this.settings[key] = empty[key];
    },
    closeSettings() {
      this.settingsOpen = false;
    },
    // What the last test notification ended in ("" before one).
    notifyTestNote: "",
    async testNotify() {
      this.notifyTestNote = notifyTestText(await WBNotify.test(), window.isSecureContext);
    },
    // The "Desk history" section (ADR-0050 amendment 2026-10-04): read each
    // time it opens. `loaded` is set only by a list the daemon served, so a
    // failed read never shows as an empty history (ADR-0070 D3).
    deskHistory: { loaded: false, rows: [] as DeskRow[], error: "" },
    showSettingsSection(id: string) {
      this.settingsSection = id;
      if (id === "desk-history") void this.loadDeskHistory();
    },
    async loadDeskHistory() {
      this.deskHistory.error = "";
      try {
        const r = await apiFetch("GET /api/desk/history");
        const reply = r.ok ? await r.json().catch(() => null) : null;
        if (!Array.isArray(reply)) {
          const refusal = r.ok ? null : await r.json().catch(() => null);
          this.deskHistory.loaded = false;
          this.deskHistory.rows = [];
          this.deskHistory.error =
            "Could not read the desk history: " +
            `${(refusal?.error ?? "") || "the daemon gave no reason"}.`;
          return;
        }
        this.deskHistory.rows = WBDeskHistory.rows(reply, fullTime);
        this.deskHistory.loaded = true;
      } catch {
        this.deskHistory.loaded = false;
        this.deskHistory.rows = [];
        this.deskHistory.error = "Could not read the desk history: the daemon did not answer.";
      }
    },
    // A restore reloads every open page, this one too: a page never moves a
    // live window from the desk, so a reload is how the restored layout shows.
    async postDeskRestore(body: object, failLine: string) {
      try {
        const r = await apiFetch("POST /api/desk/history", {
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body),
        });
        if (r.ok) {
          window.WBConsole.reloadForRestoredDesk();
          return;
        }
        const reply = await r.json().catch(() => null);
        const why = (reply?.error ?? "") || "the daemon gave no reason";
        this.deskHistory.error = `${failLine}: ${why}.`;
      } catch {
        this.deskHistory.error = `${failLine}: the daemon did not answer.`;
      }
    },
    askDeskRestore(title: string) {
      return this.$store.modals.askConfirm({
        title,
        message: "Consoles that run now stay open. Every open page reloads.",
        confirmLabel: "Restore",
      });
    },
    async restoreDeskVersion(row: DeskRow) {
      if (!(await this.askDeskRestore("Restore this desk layout?"))) return;
      await this.postDeskRestore({ id: row.id }, "Could not restore the desk layout");
    },
    async downloadDeskVersion(row: DeskRow) {
      try {
        const r = await apiFetch("GET /api/desk/history?id", { query: { id: row.id } });
        const version = r.ok ? await r.json().catch(() => null) : null;
        if (!version) {
          const refusal = r.ok ? null : await r.json().catch(() => null);
          this.deskHistory.error =
            "Could not download the desk layout: " +
            `${(refusal?.error ?? "") || "the daemon gave no reason"}.`;
          return;
        }
        const blob = new Blob([JSON.stringify(version, null, 2)], { type: "application/json" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = WBDeskHistory.fileName(version);
        document.body.append(a);
        a.click();
        a.remove();
        setTimeout(() => {
          URL.revokeObjectURL(url);
        }, 1000);
      } catch {
        this.deskHistory.error = "Could not download the desk layout: the daemon did not answer.";
      }
    },
    pickDeskUpload() {
      document.querySelector<HTMLElement>("#desk-upload-input")?.click();
    },
    async uploadDeskVersion(event: Event & { target: HTMLInputElement }) {
      const file = event.target.files?.[0];
      event.target.value = "";
      if (!file) return;
      this.deskHistory.error = "";
      const parsed = WBDeskHistory.parseUpload(await file.text());
      if (parsed.cause !== undefined) {
        this.deskHistory.error = `Could not upload the desk layout: ${parsed.cause}.`;
        return;
      }
      if (!(await this.askDeskRestore("Restore the desk layout from this file?"))) return;
      await this.postDeskRestore({ version: parsed.version }, "Could not upload the desk layout");
    },

    // A control the operator changed. It ends with the value that is stored: the new
    // one, or the old one after a refusal. An edit made in the meantime stays.
    async changeSetting(it: Item, el: Control) {
      const sent = controlValue(el);
      await this.saveSetting(it.key, sent);
      if (controlValue(el) === sent) showInControl(el, this.settings[it.key]);
    },
    async saveSetting(key: string, value: unknown) {
      // A client-scoped key is this browser's preference: view store, never
      // `config.set`.
      if (this.CLIENT_KEYS.has(key)) {
        this.settings[key] = value;
        saveClientSetting(this.settings, key, value);
        if (key === "notifications.browser") await saveNotifySetting(this, value);
        window.WB.emit("setting-change", { project: null, key, value });
        return;
      }
      const slug = this.$store.projects.openSlug ?? "";
      if (!this.projectRead()) {
        const unread = "the settings were not read. Open the settings again.";
        const why = slug === "" ? "no project is open." : unread;
        this.$store.modals.toast(`Could not change the setting: ${why}`);
        return;
      }
      const error = await writeProjectSetting(slug, key, value);
      if (error !== "") {
        this.$store.modals.toast(error);
        return;
      }
      this.settingSaves += 1;
      if (this.$store.projects.openSlug === slug) {
        this.settings[key] = removesKey(value) ? emptyValues()[key] : value;
      }
      window.WB.emit("setting-change", { project: slug, key, value });
    },
  });
}

// `openFlag` is the path of the open flag that the dialog gives to `scrim()`.
// Code outside the component asks the modal stack with it (`modalOpen`), and
// never reads the flag (ADR-0073 D5).
export const WBSettingsDialog = { openFlag: "settingsOpen" };
