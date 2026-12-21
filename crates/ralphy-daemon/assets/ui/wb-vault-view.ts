/* ---------------------------------------------------------------------------
   The view of one vault entry in the vault modal: the text of a version in a
   read-only editor, two versions side by side, and for a binary entry its
   size, hash and dates with a download (ADR-0092 D10).

   The store `vault` keeps the entry that is shown (`viewed`); this module
   narrows the reply of `vault.read` where it enters the page and holds the
   editor. The editor is a module variable, not component data: Alpine would
   wrap it in a proxy.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { devError } from "./wb-log.ts";
import { WBMonaco } from "./wb-monaco.ts";
import type { MonacoDiffEditor, MonacoEditor } from "./wb-monaco.ts";
import type { VaultStore } from "./wb-vault-store.ts";
import { formatBytes } from "./wb-properties-format.ts";
import { longDateTime } from "./wb-time.ts";

/** One saved version of an entry. */
export type VaultVersion = { hash: string; time: string; size: number };

/** An entry at one version: `content` is the text, or base64 for a binary. */
export type VaultRead = {
  path: string;
  kind: "text" | "binary";
  hash: string;
  time: string;
  size: number;
  versions: VaultVersion[];
  content: string;
};

export const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null;

function versionOf(raw: unknown): VaultVersion | null {
  if (!isRecord(raw)) return null;
  const { hash, time, size } = raw;
  const ok = typeof hash === "string" && typeof time === "string" && typeof size === "number";
  return ok ? { hash, time, size } : null;
}

function identityOf(fields: Record<string, unknown>) {
  const { path, hash, time, size } = fields;
  const ok = typeof path === "string" && typeof hash === "string" && typeof time === "string";
  return ok && typeof size === "number" ? { path, hash, time, size } : null;
}

/** The entry a `vault.read` reply holds; null for any other reply. */
export function readOfReply(reply: DaemonReply): VaultRead | null {
  const fields: Record<string, unknown> = isRecord(reply) ? reply : {};
  const { kind, versions } = fields;
  const content = kind === "text" ? fields["text"] : fields["base64"];
  const identity = identityOf(fields);
  if ((kind !== "text" && kind !== "binary") || identity === null) return null;
  if (typeof content !== "string" || !Array.isArray(versions)) return null;
  return {
    ...identity,
    kind,
    content,
    versions: versions.flatMap((raw: unknown) => versionOf(raw) ?? []),
  };
}

type Pane = { dispose(): void };

// The editor on screen, and the count that tells a mount it was replaced.
let pane: Pane | null = null;
let mounts = 0;
let uid = 0;

function textPane(editor: MonacoEditor): Pane {
  return {
    dispose() {
      const model = editor.getModel();
      editor.dispose();
      model?.dispose();
    },
  };
}

function diffPane(editor: MonacoDiffEditor): Pane {
  return {
    dispose() {
      const models = editor.getModel();
      editor.dispose();
      models?.original.dispose();
      models?.modified.dispose();
    },
  };
}

function disposePane() {
  const old = pane;
  pane = null;
  old?.dispose();
}

const when = (time: string) => longDateTime(time);

export function wbVaultView() {
  return component([], {
    // The hashes picked to compare, at most two.
    picked: [] as string[],
    comparing: false,
    note: "",

    shown() {
      return this.$store.vault.viewed !== null;
    },
    isText() {
      return this.$store.vault.viewed?.kind === "text";
    },
    isBinary() {
      return this.$store.vault.viewed?.kind === "binary";
    },
    title() {
      return this.$store.vault.viewed?.path ?? "";
    },
    factsLine() {
      const read = this.$store.vault.viewed;
      return read === null ? "" : `Version of ${when(read.time)}`;
    },
    sizeText() {
      const read = this.$store.vault.viewed;
      return read === null ? "" : `Size: ${formatBytes(read.size)}`;
    },
    hashText() {
      return `Hash: ${this.$store.vault.viewed?.hash ?? ""}`;
    },
    timeText() {
      const read = this.$store.vault.viewed;
      return read === null ? "" : `Saved: ${when(read.time)}`;
    },
    versions() {
      return this.$store.vault.viewed?.versions ?? [];
    },
    versionText(version: VaultVersion) {
      return `${when(version.time)} · ${formatBytes(version.size)}`;
    },
    isShownVersion(version: VaultVersion) {
      return this.$store.vault.viewed?.hash === version.hash;
    },
    versionClass(version: VaultVersion) {
      return this.isShownVersion(version) ? "shown" : "";
    },
    // A text version other than the one shown compares with it.
    canCompareWith(version: VaultVersion) {
      return this.isText() && !this.isShownVersion(version);
    },
    canCompare() {
      return this.isText() && this.picked.length === 2 && !this.comparing;
    },

    // Called by the markup's effect: runs again when the shown entry changes.
    sync() {
      void this.show(this.$store.vault.viewed);
    },
    show(read: VaultRead | null) {
      this.picked = [];
      this.comparing = false;
      this.note = "";
      const host = this.$refs["vaultPane"];
      if (read === null || read.kind !== "text" || host === undefined) {
        mounts += 1;
        disposePane();
        return Promise.resolve();
      }
      const { path } = read;
      const project = this.$store.vault.repo;
      return this.mount(() =>
        textPane(
          WBMonaco.create(host, {
            value: read.content,
            path,
            uid: ++uid,
            project,
            narrow: false,
            readOnly: true,
          }),
        ),
      );
    },
    // Replaces the editor with `build()`, once the editor engine is ready.
    async mount(build: () => Pane) {
      mounts += 1;
      const mine = mounts;
      disposePane();
      try {
        await WBMonaco.ready();
        if (mine === mounts) pane = build();
      } catch (err) {
        devError("[ADE] vault view failed to mount", err);
        this.note = "Could not open the viewer.";
      }
    },

    open(version: VaultVersion) {
      const read = this.$store.vault.viewed;
      if (read !== null) void this.$store.vault.view(read.path, version.hash);
    },
    // The version shown and `version`, side by side.
    compareWith(version: VaultVersion) {
      const shown = this.$store.vault.viewed?.hash;
      if (shown === undefined) return Promise.resolve();
      this.picked = [shown, version.hash];
      this.comparing = false;
      return this.compare();
    },

    // The text of the picked versions, oldest first, side by side.
    async compare() {
      const store = this.$store.vault;
      const read = store.viewed;
      const host = this.$refs["vaultPane"];
      if (read === null || host === undefined || !this.canCompare()) return;
      const chosen = read.versions.filter((v) => this.picked.includes(v.hash));
      const [original, modified] = await Promise.all(
        chosen.map((v) => textOf(store, read.path, v.hash)),
      );
      if (typeof original !== "string" || typeof modified !== "string") {
        this.note = "Could not read both versions.";
        return;
      }
      const spec = { original, modified, path: read.path, uid: ++uid, project: store.repo };
      this.comparing = true;
      await this.mount(() => diffPane(WBMonaco.createDiff(host, { ...spec, narrow: false })));
    },
    closeCompare() {
      return this.show(this.$store.vault.viewed);
    },

    download() {
      const read = this.$store.vault.viewed;
      if (read === null || read.kind !== "binary") return;
      const bytes = Uint8Array.from(atob(read.content), (c) => c.codePointAt(0) ?? 0);
      const url = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
      const link = Object.assign(document.createElement("a"), {
        href: url,
        download: read.path.split("/").pop() ?? "entry",
      });
      link.click();
      setTimeout(() => {
        URL.revokeObjectURL(url);
      }, 1000);
    },
    close() {
      this.$store.vault.closeView();
    },
  });
}

// The text of one version, or null when the daemon refuses or it is binary.
async function textOf(store: VaultStore, path: string, hash: string): Promise<string | null> {
  const reply = await store.call("vault.read", { path, hash });
  const read = reply === null ? null : readOfReply(reply);
  return read?.kind === "text" ? read.content : null;
}
