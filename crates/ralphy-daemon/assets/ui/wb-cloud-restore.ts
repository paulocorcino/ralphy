/* ---------------------------------------------------------------------------
   The Restore list of Settings → Cloud storage (ADR-0103 D12): the cloud
   copies of the account, one version of a copy, the checkout it goes into,
   and Install after a confirmation. The targets are the projects of this
   daemon; the one whose vault has the copy's vault id comes first. The empty
   vault modal opens the list with its own project fixed as the target.
   `main.ts` registers the component as `wbCloudRestore` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import type { Project } from "./wb-project.ts";
import { openAddProject } from "./wb-setup-project.ts";
import { JSON_HEADERS, entryMeta, openRefusal, sendEntry } from "./wb-cloud-opened.ts";
import type { VaultEntry } from "./wb-vault-entries.ts";
import { isRecord } from "./wb-vault-view.ts";

/** One version of a cloud copy (`vault::cloud::copies`). */
export type CloudVersion = {
  version: string;
  host: string;
  created: string;
  size: number;
  head: boolean;
};

/** One cloud copy: every version of one vault id. */
export type CloudCopy = {
  copy: string;
  label: { folder: string; remote: string | null };
  origin_host: string;
  created: string;
  /** Newest first. */
  versions: CloudVersion[];
};

/** The reply of `GET /api/cloud-storage/copies`. */
export type CloudCopiesReply = { copies: CloudCopy[] };

/** The reply of `POST /api/cloud-storage/install`: the paths written. */
export type InstallReply = { installed: string; backup: string | null };

/** `2026-12-13T10:00:00Z` as `2026-12-13 10:00 UTC`. */
export function timeText(rfc3339: string) {
  return `${rfc3339.slice(0, 10)} ${rfc3339.slice(11, 16)} UTC`;
}

/** The text of a refused install, by its status. */
function refusalText(status: number) {
  switch (status) {
    case 404:
      return "That project or version is gone. Read the list again.";
    case 409:
      return "This build of Ralphy cannot read Google Drive.";
    case 422:
      return "That version is not a vault file. Nothing was written.";
    case 502:
      return "Google Drive did not answer. Try again.";
    default:
      return `The daemon answered ${status}. Nothing was installed.`;
  }
}

/** The vault id of a `vault.state` reply; null when the checkout has no vault. */
function vaultIdOf(reply: DaemonReply | null) {
  const cloud = reply !== null && "cloud" in reply ? reply.cloud : undefined;
  const id = isRecord(cloud) ? cloud["vault_id"] : undefined;
  return typeof id === "string" ? id : null;
}

const isLocal = (p: Project) => (p.daemon ?? "") === "";
const folderOf = (p: Project) => p.root ?? p.path;

export function cloudRestore() {
  return component([], {
    open: false,
    busy: false,
    error: "",
    note: "",
    copies: [] as CloudCopy[],
    // The copy id and the version name chosen; "" for none.
    chosen: "",
    version: "",
    // The opened copy: its password while it is typed, and the entries of `openedKey`.
    password: "",
    opened: [] as VaultEntry[],
    openedKey: "",
    // The slug of the target project, and the one the empty vault modal fixed.
    target: "",
    fixed: null as string | null,
    // The vault id of each project of this daemon, by slug.
    ids: emptyRecord<string | null>(),

    async openList(detail: { repo: string | null }) {
      this.fixed = detail.repo;
      this.chosen = "";
      this.version = "";
      this.target = "";
      this.note = "";
      this.open = true;
      await Promise.all([this.load(), this.readIds()]);
    },
    close() {
      this.open = false;
    },
    async load() {
      this.error = "";
      try {
        const res = await apiFetch("GET /api/cloud-storage/copies");
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        this.copies = (await res.json()).copies;
      } catch (e) {
        this.copies = [];
        const why = e instanceof Error ? e.message : String(e);
        this.error = `Could not read the cloud copies: ${why}.`;
      }
    },
    // Each project's vault id, from its `vault.state`; a project that does not answer has none.
    async readIds() {
      const ids = emptyRecord<string | null>();
      await Promise.all(
        this.$store.projects.projects.filter(isLocal).map(async (p) => {
          const reply = await window.WBDaemon.observe("vault.state", { repo: p.slug }).catch(
            () => null,
          );
          ids[p.slug] = vaultIdOf(reply);
        }),
      );
      this.ids = ids;
    },
    copyName(c: CloudCopy) {
      return c.label.folder;
    },
    copyFrom(c: CloudCopy) {
      return `From ${c.origin_host}, newest ${timeText(c.versions[0]?.created ?? c.created)}`;
    },
    isChosen(c: CloudCopy) {
      return this.chosen === c.copy;
    },
    chosenCopy() {
      return this.copies.find((c) => c.copy === this.chosen) ?? null;
    },
    choose(c: CloudCopy) {
      this.chosen = c.copy;
      this.password = "";
      this.version = c.versions[0]?.version ?? "";
      this.target = this.targets()[0]?.slug ?? "";
    },
    versions() {
      return this.chosenCopy()?.versions ?? [];
    },
    versionText(v: CloudVersion) {
      const text = `${timeText(v.created)} · ${v.host}`;
      return v === this.versions()[0] ? `${text} · newest` : text;
    },
    isVersion(v: CloudVersion) {
      return this.version === v.version;
    },
    pickVersion(name: string) {
      this.version = name;
    },
    // The projects of this daemon, those whose vault is the chosen copy first.
    targets() {
      const local = this.$store.projects.projects.filter(isLocal);
      if (this.fixed !== null) return local.filter((p) => p.slug === this.fixed);
      const same = local.filter((p) => this.ids[p.slug] === this.chosen);
      return [...same, ...local.filter((p) => !same.includes(p))];
    },
    targetText(p: Project) {
      return this.ids[p.slug] === this.chosen ? `${folderOf(p)} · this vault` : folderOf(p);
    },
    isTarget(p: Project) {
      return this.target === p.slug;
    },
    pickTarget(slug: string) {
      this.target = slug;
    },
    canPickTarget() {
      return this.fixed === null;
    },
    addProject() {
      this.open = false;
      openAddProject();
    },
    installBlocked() {
      return this.busy || this.version === "" || this.target === "";
    },
    targetFolder() {
      const p = this.$store.projects.projects.find((x) => isLocal(x) && x.slug === this.target);
      return p === undefined ? this.target : folderOf(p);
    },
    async deleteCopy() {
      const c = this.chosenCopy();
      if (c === null || this.busy) return;
      const n = c.versions.length;
      const ok = await this.$store.modals.askConfirm({
        title: "Delete this cloud copy?",
        message:
          `Ralphy deletes ${this.copyName(c)} from Google Drive, with its ` +
          `${n} ${n === 1 ? "version" : "versions"}. This cannot be undone.`,
        confirmLabel: "Delete",
        danger: true,
      });
      if (ok) await this.removeCopy(c);
    },
    async removeCopy(c: CloudCopy) {
      this.busy = true;
      this.note = "";
      try {
        const res = await apiFetch("POST /api/cloud-storage/delete", {
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ copy: c.copy }),
        });
        if (res.ok) {
          this.copies = this.copies.filter((x) => x.copy !== c.copy);
          this.chosen = "";
          this.opened = [];
        }
        this.note = res.ok
          ? `Deleted ${this.copyName(c)}.`
          : `The daemon answered ${res.status}. Nothing was deleted.`;
      } catch {
        this.note = "The daemon did not answer.";
      } finally {
        this.busy = false;
      }
    },
    openKey() {
      return `${this.chosen}/${this.version}`;
    },
    openBlocked() {
      return this.busy || this.password === "" || this.version === "";
    },
    isOpened() {
      return this.openedKey === this.openKey() && this.opened.length > 0;
    },
    entryMeta(entry: VaultEntry) {
      return entryMeta(entry);
    },
    restoreBlocked() {
      return this.busy || this.target === "";
    },
    async openCopy() {
      if (this.openBlocked()) return;
      this.busy = true;
      this.note = "";
      const key = this.openKey();
      try {
        const res = await apiFetch("POST /api/cloud-storage/open", {
          headers: JSON_HEADERS,
          body: JSON.stringify({
            copy: this.chosen,
            version: this.version,
            password: this.password,
          }),
        });
        this.opened = res.ok ? (await res.json()).entries : [];
        this.openedKey = res.ok ? key : "";
        if (!res.ok) this.note = openRefusal(res.status);
        else if (this.opened.length === 0) this.note = "This copy holds no files.";
      } catch {
        this.note = "The daemon did not answer.";
      } finally {
        this.password = "";
        this.busy = false;
      }
    },
    async restoreEntry(entry: VaultEntry) {
      if (this.restoreBlocked()) return;
      this.busy = true;
      this.note = "";
      try {
        const folder = this.targetFolder();
        let reply = await sendEntry(this, entry.path, false);
        if (reply?.ask === "overwrite") {
          const replace = await this.$store.modals.askConfirm({
            title: "Replace the file",
            message: `${entry.path} exists in ${folder}. Restoring replaces it.`,
            confirmLabel: "Replace",
            danger: true,
          });
          reply = replace ? await sendEntry(this, entry.path, true) : null;
        }
        if (reply?.restored === true) this.note = `Restored ${entry.path} into ${folder}.`;
      } finally {
        this.busy = false;
      }
    },
    async install() {
      if (this.installBlocked()) return;
      const folder = this.targetFolder();
      const ok = await this.$store.modals.askConfirm({
        title: "Install this cloud copy?",
        message:
          `Ralphy writes this version as the vault of ${folder}. ` +
          "The current vault there is kept as a backup file beside it.",
        confirmLabel: "Install",
      });
      if (ok) await this.post(folder);
    },
    async post(folder: string) {
      this.busy = true;
      this.note = "";
      try {
        const res = await apiFetch("POST /api/cloud-storage/install", {
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ copy: this.chosen, version: this.version, repo: this.target }),
        });
        this.note = res.ok
          ? `Installed in ${folder}. Open the vault with the password of the copy.`
          : refusalText(res.status);
      } catch {
        this.note = "The daemon did not answer.";
      } finally {
        this.busy = false;
      }
    },
  });
}
