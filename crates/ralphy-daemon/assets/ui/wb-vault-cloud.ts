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

/** The `cloud` object of a `vault.state` or `vault.cloud.send` reply. */
export type VaultCloud = {
  available: boolean;
  state: CloudState;
  /** RFC 3339, or null. */
  sentAt: string | null;
  error: string | null;
  /** This checkout is left out of sending. */
  excluded: boolean;
};

export const NO_CLOUD: VaultCloud = {
  available: false,
  state: "none",
  sentAt: null,
  error: null,
  excluded: false,
};

const STATES: readonly CloudState[] = ["none", "sent", "pending", "failed"];

const textOrNull = (value: unknown) => (typeof value === "string" ? value : null);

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
    excluded: raw["excluded"] === true,
  };
}

const plural = (n: number, unit: string) => `${n} ${unit}${n === 1 ? "" : "s"} ago`;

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
      const { state, sentAt, error, excluded } = this.$store.vault.cloud;
      if (excluded) return "This vault is not sent.";
      if (this.sending) return "Sending…";
      if (state === "sent") return sentText(sentAt, Date.now()) || "Sent";
      if (state === "pending") return "Waiting to be sent.";
      if (state === "failed") return `Failed: ${error ?? "The vault was not sent."}`;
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
