/* ---------------------------------------------------------------------------
   The cloud row of the vault modal: whether the cloud copy of the vault of
   this checkout is sent, and the Send now button. The daemon sends the state
   in the `cloud` object of `vault.state`; the row shows only when the daemon
   has a storage provider. `main.ts` registers the component.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { isRecord } from "./wb-vault-view.ts";

/** Where the cloud copy of a vault is. */
export type CloudState = "none" | "sent" | "pending" | "failed";

/** One head of a cloud copy in conflict: a version another machine sent. */
export type CloudVersion = {
  version: string;
  host: string;
  /** RFC 3339. */
  created: string;
};

/** The `cloud` object of a `vault.state` or `vault.cloud.send` reply. */
export type VaultCloud = {
  available: boolean;
  state: CloudState;
  /** RFC 3339, or null. */
  sentAt: string | null;
  error: string | null;
  /** RFC 3339: the first change that waits for a send, or null. */
  pendingSince: string | null;
  /** This checkout is left out of sending. */
  excluded: boolean;
  /** The heads of a conflict; empty when there is none. */
  conflict: CloudVersion[];
};

export const NO_CLOUD: VaultCloud = {
  available: false,
  state: "none",
  sentAt: null,
  error: null,
  pendingSince: null,
  excluded: false,
  conflict: [],
};

const STATES: readonly CloudState[] = ["none", "sent", "pending", "failed"];

const textOrNull = (value: unknown) => (typeof value === "string" ? value : null);

function versionOf(raw: unknown): CloudVersion | null {
  if (!isRecord(raw)) return null;
  const { version, host, created } = raw;
  if (typeof version !== "string") return null;
  return {
    version,
    host: typeof host === "string" ? host : "",
    created: typeof created === "string" ? created : "",
  };
}

const versionsOf = (raw: unknown): CloudVersion[] =>
  Array.isArray(raw) ? raw.flatMap((v) => versionOf(v) ?? []) : [];

/** The cloud state a reply holds; null for a reply with none. */
export function cloudOfReply(reply: DaemonReply): VaultCloud | null {
  const raw = "cloud" in reply ? reply.cloud : undefined;
  if (!isRecord(raw)) return null;
  const state = STATES.find((s) => s === raw["state"]) ?? "none";
  return {
    available: raw["available"] === true,
    state,
    sentAt: textOrNull(raw["sent_at"]),
    error: textOrNull(raw["error"]),
    pendingSince: textOrNull(raw["pending_since"]),
    excluded: raw["excluded"] === true,
    conflict: versionsOf(raw["conflict"]),
  };
}

const plural = (n: number, unit: string) => `${n} ${unit}${n === 1 ? "" : "s"} ago`;

/** Since when a change waits, from `since` (RFC 3339); "" when it is not a time. */
export function pendingText(since: string | null) {
  const at = since === null ? Number.NaN : Date.parse(since);
  return Number.isNaN(at) ? "" : `Pending since ${new Date(at).toLocaleString()}`;
}

/** When `since` (RFC 3339) was sent, at `now` (ms), in words; "" when it is not a time. */
export function sentText(since: string | null, now: number) {
  const at = since === null ? Number.NaN : Date.parse(since);
  if (Number.isNaN(at)) return "";
  const minutes = Math.floor(Math.max(0, now - at) / 60000);
  if (minutes < 1) return "Sent a moment ago";
  if (minutes < 60) return `Sent ${plural(minutes, "minute")}`;
  const hours = Math.floor(minutes / 60);
  return `Sent ${hours < 24 ? plural(hours, "hour") : plural(Math.floor(hours / 24), "day")}`;
}

export function wbVaultCloud() {
  return component([], {
    sending: false,

    // Only a vault that exists can be sent, and only when a provider is set.
    shown() {
      const vault = this.$store.vault;
      const exists = vault.state !== "none" && vault.state !== "unknown";
      return exists && vault.cloud.available;
    },

    text() {
      const { state, sentAt, error, excluded, pendingSince } = this.$store.vault.cloud;
      if (excluded) return "This vault is not sent.";
      if (this.sending) return "Sending…";
      if (state === "failed") return `Failed: ${error ?? "The vault was not sent."}`;
      const pending = pendingText(pendingSince);
      if (pending !== "") return pending;
      if (state === "sent") return sentText(sentAt, Date.now()) || "Sent";
      if (state === "pending") return "Waiting to be sent.";
      return "The vault is not sent yet.";
    },

    blocked() {
      return this.sending || this.$store.vault.busy;
    },

    isExcluded() {
      return this.$store.vault.cloud.excluded;
    },

    toggleExcluded() {
      return this.$store.vault.requestReply("vault.cloud.exclude", {
        excluded: !this.isExcluded(),
      });
    },

    conflicted() {
      return this.$store.vault.cloud.conflict.length > 1;
    },

    versions() {
      return this.$store.vault.cloud.conflict;
    },

    versionText(item: CloudVersion) {
      const at = Date.parse(item.created);
      const when = Number.isNaN(at) ? "" : ` on ${new Date(at).toLocaleString()}`;
      return `${item.host || "Another computer"}${when}`;
    },

    async keep(item: CloudVersion) {
      const go = await this.$store.modals.askConfirm({
        title: "Keep this version",
        message:
          `Keep the version of ${this.versionText(item)}? ` +
          "The other version is deleted from the cloud space.",
        confirmLabel: "Keep this version",
        danger: true,
      });
      if (!go) return;
      await this.$store.vault.requestReply("vault.cloud.pick", { version: item.version });
    },

    async send() {
      this.sending = true;
      try {
        await this.$store.vault.requestReply("vault.cloud.send");
      } finally {
        this.sending = false;
      }
    },
  });
}
