/* ---------------------------------------------------------------------------
   Two vault files to keep one of, in the vault modal: the two branches of a
   merge (ADR-0092 D16), or the file on disk and the copy Ralphy saved last
   when the file changed outside Ralphy (D2c). One card shows both. After a
   merge the items only the other side holds stay available to copy into the
   vault until the operator discards that side. A deleted vault file has one
   button, Restore, which keeps the saved copy.

   The replies of `vault.sides` and `vault.other` are narrowed where they
   enter the page. The component keeps only what it shows; the daemon holds
   the sides.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { WBFail } from "./wb-fail.ts";
import { formatSize } from "./wb-number.ts";
import { needsPassword } from "./wb-vault-store.ts";
import { isRecord } from "./wb-vault-view.ts";
import { momentTime } from "./wb-time.ts";

/** The sides of a merge: `ours` is this checkout's, `theirs` the merged in. */
type MergeSide = "ours" | "theirs";
/** The sides of a vault changed outside Ralphy: the file on disk, the saved copy. */
type KeptSide = "disk" | "saved";

/** A side to keep, with its time (RFC 3339) when the daemon tells it. */
export type VaultSide = {
  side: MergeSide | KeptSide;
  opens: boolean;
  entries: number;
  secrets: number;
  modified: string | null;
};

/** An item only the other side holds. */
export type OtherItem =
  | { kind: "entry"; path: string; size: number }
  | { kind: "secret"; name: string };

/** The side not picked, kept so its items can be copied. */
export type OtherSide = { opens: boolean; items: OtherItem[] };

// A merge side lists its items; a kept side counts them.
function count(raw: unknown) {
  if (Array.isArray(raw)) return raw.length;
  return typeof raw === "number" ? raw : 0;
}

const SIDE_LABEL = {
  ours: "This branch",
  theirs: "Merged branch",
  disk: "File on disk",
  saved: "Last saved by Ralphy",
} as const;

const isSide = (side: unknown): side is VaultSide["side"] =>
  typeof side === "string" && side in SIDE_LABEL;

const isMerge = (side: VaultSide["side"]): side is MergeSide =>
  side === "ours" || side === "theirs";

function sideOf(raw: unknown): VaultSide | null {
  if (!isRecord(raw)) return null;
  const { side, opens, modified } = raw;
  if (!isSide(side) || typeof opens !== "boolean") return null;
  return {
    side,
    opens,
    entries: count(raw["entries"]),
    secrets: count(raw["secrets"]),
    modified: typeof modified === "string" ? modified : null,
  };
}

// When a side was changed; "" for none.
function clockText(modified: string | null) {
  return modified === null ? "" : momentTime(modified);
}

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** The sides of a `vault.sides` reply; none when git reports no conflict. */
export function sidesOfReply(reply: DaemonReply): VaultSide[] {
  const fields: Record<string, unknown> = isRecord(reply) ? reply : {};
  const { conflict, sides } = fields;
  if (conflict !== true || !Array.isArray(sides)) return [];
  return sides.flatMap((raw: unknown) => sideOf(raw) ?? []);
}

function itemsOf(fields: Record<string, unknown>): OtherItem[] {
  const entries = Array.isArray(fields["entries"]) ? fields["entries"] : [];
  const secrets = Array.isArray(fields["secrets"]) ? fields["secrets"] : [];
  const kept: OtherItem[] = [];
  for (const raw of entries) {
    if (isRecord(raw) && typeof raw["path"] === "string" && typeof raw["size"] === "number") {
      kept.push({ kind: "entry", path: raw["path"], size: raw["size"] });
    }
  }
  for (const raw of secrets) {
    if (isRecord(raw) && typeof raw["name"] === "string") {
      kept.push({ kind: "secret", name: raw["name"] });
    }
  }
  return kept;
}

/** The other side of a `vault.other` or `vault.copy` reply; null for no reply. */
export function otherOfReply(reply: DaemonReply | null): OtherSide | null {
  const fields: Record<string, unknown> = isRecord(reply) ? reply : {};
  if (fields["other"] !== true) return null;
  return { opens: fields["opens"] === true, items: itemsOf(fields) };
}

const NOT_PICKED: MergeSide | "" = "";

export function wbVaultConflict() {
  return component([], {
    sides: [] as VaultSide[],
    other: null as OtherSide | null,
    // The merge side the operator picked in this modal; "" before.
    picked: NOT_PICKED,
    error: "",

    // Reads the conflict and the other side when the modal opens.
    async check() {
      const store = this.$store.vault;
      if (!store.pointAtOpenCheckout()) return;
      this.picked = "";
      await this.read();
    },
    // Reads both again once the vault opens: before its password, a vault on
    // another computer does not tell them.
    async read() {
      const store = this.$store.vault;
      this.error = "";
      const reply = await store.call("vault.sides");
      this.sides = this.failed(reply) || reply === null ? [] : sidesOfReply(reply);
      await this.loadOther();
    },
    // Whether `reply` is a failure; then `error` says why, unless the password
    // form of the modal already asks for the password.
    failed(reply: DaemonReply | null) {
      if (reply !== null && !WBFail.isError(reply)) return false;
      const asked = needsPassword(reply) && this.$store.vault.state !== "open";
      this.error = asked ? "" : WBFail.cause(reply, "The daemon did not answer.");
      return true;
    },
    // A failure keeps the side known before, so a kept side still blocks a pick.
    async loadOther() {
      const reply = await this.$store.vault.call("vault.other");
      if (!this.failed(reply)) this.other = otherOfReply(reply);
    },

    // Whether the card has a thing to show. An error the store shows too is
    // the cause the whole modal failed for: the top of the modal shows it.
    shown() {
      const asks = this.choosing() || this.restoreShown();
      return asks || this.hasPicked() || this.hasOther() || this.errorShown();
    },
    errorShown() {
      return this.error !== "" && this.error !== this.$store.vault.error;
    },
    // The two boxes; a deleted vault file shows Restore instead.
    choosing() {
      return this.sides.length > 0 && this.picked === "" && !this.restoreShown();
    },
    restoreShown() {
      return this.$store.vault.state === "gone";
    },
    hasPicked() {
      return this.picked !== "";
    },
    sideLabel(side: VaultSide) {
      return SIDE_LABEL[side.side];
    },
    timeText(side: VaultSide) {
      return clockText(side.modified);
    },
    hasTime(side: VaultSide) {
      return this.timeText(side) !== "";
    },
    countText(side: VaultSide) {
      if (!side.opens) return "Opens only with its own password";
      return `${plural(side.entries, "file")} · ${plural(side.secrets, "secret")}`;
    },
    pickBlocked() {
      return this.$store.vault.busy || this.other !== null;
    },
    pickedText() {
      const label = this.picked === "" ? "" : SIDE_LABEL[this.picked];
      return `You kept ${label}. Mark the vault file as resolved with git when you are done.`;
    },

    async pick(side: VaultSide) {
      const label = SIDE_LABEL[side.side];
      const other = isMerge(side.side)
        ? "The other side is kept, so you can copy its items."
        : "The other one is lost.";
      const go = await this.$store.modals.askConfirm({
        title: "Keep this",
        message: `Keep "${label}"? The vault file of this checkout is replaced by it. ${other}`,
        confirmLabel: "Keep this",
        danger: true,
      });
      if (go) await this.keep(side.side);
    },
    // A deleted vault file comes back from the copy Ralphy saved last.
    restore() {
      return this.keep("saved");
    },
    async keep(side: VaultSide["side"]) {
      const reply = await this.$store.vault.call("vault.pick", { side });
      if (this.failed(reply)) return;
      if (isMerge(side)) this.picked = side;
      else this.sides = [];
      await this.$store.vault.load();
      await this.loadOther();
    },

    hasOther() {
      return this.other !== null;
    },
    otherOpens() {
      return this.other?.opens === true;
    },
    otherClosed() {
      return this.other !== null && !this.other.opens;
    },
    otherItems() {
      return this.other?.items ?? [];
    },
    itemKey(item: OtherItem) {
      return item.kind === "entry" ? `entry ${item.path}` : `secret ${item.name}`;
    },
    itemText(item: OtherItem) {
      return item.kind === "entry"
        ? `${item.path} · ${formatSize(item.size)}`
        : `${item.name} · secret`;
    },
    canCopy() {
      return this.otherOpens() && this.$store.vault.state === "open";
    },
    copyBlocked() {
      return !this.canCopy();
    },
    async copy(item: OtherItem) {
      const what = item.kind === "entry" ? { path: item.path } : { secret: item.name };
      const reply = await this.$store.vault.call("vault.copy", what);
      if (this.failed(reply)) return;
      this.other = otherOfReply(reply);
      await this.$store.vault.load();
    },
    async discard() {
      const go = await this.$store.modals.askConfirm({
        title: "Discard the other side",
        message: "Discard the other side? Its items that you did not copy are lost.",
        confirmLabel: "Discard",
        danger: true,
      });
      if (!go) return;
      const reply = await this.$store.vault.call("vault.discard");
      if (this.failed(reply)) return;
      this.other = null;
    },
  });
}
