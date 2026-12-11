/* ---------------------------------------------------------------------------
   The entry list of the vault modal: the files of the checkout the vault
   keeps, each with its state, the time of its last version and what the
   operator can do with it (ADR-0092).

   The pure functions narrow the reply of `vault.list` and its siblings, where
   it enters the page: the shared reply types do not list the vault verbs,
   which no peer answers. `wbVaultEntries` is the Alpine component of the
   section; the store `vault` (wb-vault-store.ts) keeps the fields it reads.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { formatModified, formatSize } from "./wb-properties-format.ts";

/** What the vault says of one file it keeps. */
export type VaultEntryState = "current" | "over-limit" | "missing";

/** One entry of `vault.list`: no content, only facts. */
export type VaultEntry = {
  path: string;
  state: VaultEntryState;
  /** The time of the last version, RFC 3339. */
  last: string;
  size: number;
};

/** A warning the daemon adds to a reply. */
export type VaultWarning =
  | { kind: "tracked"; path: string }
  | { kind: "vault-ignored" }
  | { kind: "other" };

/** The text of each state. */
const STATE_TEXT: Record<VaultEntryState, string> = {
  // A kept file needs no word: its row shows only its date and size.
  current: "",
  "over-limit":
    "Not saved: the file is too large or the vault is full. The last good version is kept.",
  missing: "Not on disk: its versions are kept",
};

const isState = (value: unknown): value is VaultEntryState =>
  value === "current" || value === "over-limit" || value === "missing";

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null;

function entryOf(raw: unknown): VaultEntry | null {
  if (!isRecord(raw)) return null;
  const { path, state, last, size } = raw;
  if (typeof path !== "string" || typeof last !== "string" || typeof size !== "number") return null;
  return isState(state) ? { path, state, last, size } : null;
}

function warningOf(raw: unknown): VaultWarning {
  if (!isRecord(raw)) return { kind: "other" };
  const { kind, path } = raw;
  if (kind === "tracked" && typeof path === "string") return { kind, path };
  return kind === "vault-ignored" ? { kind } : { kind: "other" };
}

/** The entries of a reply that lists them with their facts; null for a reply
 * that lists only paths (`vault.state`, `vault.open`) or none. */
export function entriesOfList(reply: DaemonReply): VaultEntry[] | null {
  const value = "entries" in reply ? reply.entries : undefined;
  if (!Array.isArray(value) || value.some((e) => typeof e === "string")) return null;
  return value.flatMap((raw: unknown) => entryOf(raw) ?? []);
}

export function warningsOfReply(reply: DaemonReply): VaultWarning[] | null {
  const value = "warnings" in reply ? reply.warnings : undefined;
  return Array.isArray(value) ? value.map((raw: unknown) => warningOf(raw)) : null;
}

export function droppedOfReply(reply: DaemonReply): number | null {
  const value = "dropped" in reply ? reply.dropped : undefined;
  return typeof value === "number" ? value : null;
}

/** The sentence for the earlier versions the vault let go to make room. */
export function droppedText(dropped: number): string {
  const what = dropped === 1 ? "earlier version was" : "earlier versions were";
  return `${dropped} ${what} dropped to make room in the vault.`;
}

/** The sentence of a warning. */
export function warningText(warning: VaultWarning): string {
  switch (warning.kind) {
    case "tracked":
      return `${warning.path} is tracked by git. Anyone who can read the repository can read it.`;
    case "vault-ignored":
      return "The vault file is ignored by git, so a clone of the repository does not get it.";
    case "other":
      return "The daemon sent a warning this page does not know.";
    default:
      return warning satisfies never;
  }
}

/** The question before git stops tracking the file at `path`. */
export function untrackConfirm(path: string) {
  return {
    title: "Stop tracking",
    message:
      `${path} is in .gitignore now, but git still tracks it, so .gitignore does ` +
      "not keep it out of a commit. Stop tracking it? The file stays on disk. The " +
      "next commit removes it from the repository. The old commits still hold it.",
    confirmLabel: "Stop tracking",
    danger: true,
  };
}

export function wbVaultEntries() {
  return component([], {
    // The view of a file takes the place of the list until it closes.
    shown() {
      return this.$store.vault.state === "open" && this.$store.vault.viewed === null;
    },
    hasEntries() {
      return this.$store.vault.list.length > 0;
    },
    hasDropped() {
      return this.$store.vault.dropped > 0;
    },
    droppedLine() {
      return droppedText(this.$store.vault.dropped);
    },
    stateText(entry: VaultEntry) {
      return STATE_TEXT[entry.state];
    },
    hasState(entry: VaultEntry) {
      return entry.state !== "current";
    },
    stateClass(entry: VaultEntry) {
      return entry.state === "current" ? "" : "vault-care";
    },
    warningKey(warning: VaultWarning) {
      return warning.kind === "tracked" ? `tracked ${warning.path}` : warning.kind;
    },
    lastText(entry: VaultEntry) {
      return formatModified(Date.parse(entry.last));
    },
    sizeText(entry: VaultEntry) {
      return formatSize(entry.size);
    },
    isTracked(warning: VaultWarning) {
      return warning.kind === "tracked";
    },
    warningLine(warning: VaultWarning) {
      return warningText(warning);
    },
    view(entry: VaultEntry) {
      void this.$store.vault.view(entry.path);
    },
    // `.gitignore` does not keep out a file git tracks, so the modal offers to
    // stop tracking it.
    async ignore(warning: VaultWarning) {
      if (warning.kind !== "tracked") return;
      const tracked = await this.$store.vault.ignore(warning.path);
      if (tracked !== true) return;
      const ok = await this.$store.modals.askConfirm(untrackConfirm(warning.path));
      if (ok) await this.$store.vault.untrack(warning.path);
    },
    // The file stays on disk: only the vault's copy and versions go.
    async remove(entry: VaultEntry) {
      const ok = await this.$store.modals.askConfirm({
        title: "Remove from vault",
        message:
          `Remove “${entry.path}” from the vault? Its saved versions are deleted. ` +
          "The file stays on disk.",
        confirmLabel: "Remove",
        danger: true,
      });
      if (ok) await this.$store.vault.remove(entry.path);
    },
  });
}
