/* ---------------------------------------------------------------------------
   A merge conflict of the vault file, in the vault modal (ADR-0092 D16): the
   operator picks one whole side, and the items only the other side holds stay
   available to copy into the vault until the operator discards that side.

   The replies of `vault.sides` and `vault.other` are narrowed where they
   enter the page. The component keeps only what it shows; the daemon holds
   the sides.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { WBFail } from "./wb-fail.ts";
import { formatSize } from "./wb-properties-format.ts";
import { isRecord } from "./wb-vault-view.ts";

/** A side of the conflict: `ours` is this checkout's, `theirs` the merged in. */
export type VaultSide = {
  side: "ours" | "theirs";
  opens: boolean;
  entries: number;
  secrets: number;
};

/** An item only the other side holds. */
export type OtherItem =
  | { kind: "entry"; path: string; size: number }
  | { kind: "secret"; name: string };

/** The side not picked, kept so its items can be copied. */
export type OtherSide = { opens: boolean; items: OtherItem[] };

const count = (raw: unknown) => (Array.isArray(raw) ? raw.length : 0);

function sideOf(raw: unknown): VaultSide | null {
  if (!isRecord(raw)) return null;
  const { side, opens } = raw;
  if ((side !== "ours" && side !== "theirs") || typeof opens !== "boolean") return null;
  return { side, opens, entries: count(raw["entries"]), secrets: count(raw["secrets"]) };
}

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

const SIDE_LABEL = { ours: "Ours", theirs: "Theirs" } as const;

export function wbVaultConflict() {
  return component([], {
    sides: [] as VaultSide[],
    other: null as OtherSide | null,
    // The side the operator picked in this modal; "" before.
    picked: "",
    error: "",

    // Reads the conflict and the other side when the modal opens.
    async check() {
      const store = this.$store.vault;
      if (!store.pointAtOpenCheckout()) return;
      this.picked = "";
      this.error = "";
      const reply = await store.call("vault.sides");
      this.sides = this.failed(reply) || reply === null ? [] : sidesOfReply(reply);
      await this.loadOther();
    },
    // Whether `reply` is a failure; then `error` says why.
    failed(reply: DaemonReply | null) {
      if (reply !== null && !WBFail.isError(reply)) return false;
      this.error = WBFail.cause(reply, "The daemon did not answer.");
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
      return this.unmerged() || this.hasPicked() || this.hasOther() || this.errorShown();
    },
    errorShown() {
      return this.error !== "" && this.error !== this.$store.vault.error;
    },
    unmerged() {
      return this.sides.length > 0 && this.picked === "";
    },
    hasPicked() {
      return this.picked !== "";
    },
    sideLabel(side: VaultSide) {
      return SIDE_LABEL[side.side];
    },
    sideText(side: VaultSide) {
      const secrets = `${side.secrets} ${side.secrets === 1 ? "secret" : "secrets"}`;
      const files = `${side.entries} ${side.entries === 1 ? "file" : "files"}`;
      const opens = side.opens ? "" : " It opens only with its own password.";
      return `${files} and ${secrets}.${opens}`;
    },
    pickBlocked() {
      return this.$store.vault.busy || this.other !== null;
    },
    pickedText() {
      return (
        `You picked ${this.picked}. ` +
        "Mark the vault file as resolved with git when you are done."
      );
    },

    async pick(side: VaultSide) {
      const label = SIDE_LABEL[side.side].toLowerCase();
      const go = await this.$store.modals.askConfirm({
        title: "Pick a side",
        message:
          `Use the ${label} side of the vault? The vault file of this checkout is replaced ` +
          "by it. The other side is kept, so you can copy its items.",
        confirmLabel: "Use this side",
        danger: true,
      });
      if (!go) return;
      const reply = await this.$store.vault.call("vault.pick", { side: side.side });
      if (this.failed(reply)) return;
      this.picked = side.side;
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
