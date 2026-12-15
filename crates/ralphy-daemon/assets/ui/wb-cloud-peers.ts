/* ---------------------------------------------------------------------------
   The Peers part of Settings → Cloud storage (ADR-0103 amendment 2026-12-14):
   this daemon sends the vaults of a peer that has no Google Drive of its own.
   Each row says what the peer's own vault list says; the switch of a peer is
   written on that peer, where it is the consent of its operator.
   `wb-cloud-storage.ts` holds the reply and calls these.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import { timeText } from "./wb-cloud-restore.ts";

/** One vault of a served peer (`peer_rows::RowVault`). */
export type PeerVaultRow = {
  folder: string;
  state: "none" | "sent" | "pending" | "failed";
  /** RFC 3339, or null. */
  sent_at: string | null;
  error: string | null;
};

/** What this daemon knows of the cloud copies of a peer (`peer_rows::PeerCloud`). */
export type PeerCloud =
  | { state: "served"; vault_space: boolean; vaults: PeerVaultRow[] }
  | { state: "own-connection" }
  | { state: "sent-by"; main: string }
  | { state: "no-answer" }
  | { state: "update" };

/** A peer of `GET /api/cloud-storage` (`peer_rows::PeerReply`). */
export type CloudPeer = { daemon_id: string; name: string; cloud: PeerCloud };

/** The newest send of `vaults`, RFC 3339; null when none was sent. */
function newestSend(vaults: readonly PeerVaultRow[]) {
  let newest: string | null = null;
  for (const v of vaults) {
    if (v.sent_at !== null && (newest === null || Date.parse(v.sent_at) > Date.parse(newest))) {
      newest = v.sent_at;
    }
  }
  return newest;
}

const failedVault = (vaults: readonly PeerVaultRow[]) => vaults.find((v) => v.state === "failed");

/** The summary of the vaults of a served peer: a failure first, then a wait, then a send. */
function servedText(vaults: readonly PeerVaultRow[], on: boolean) {
  const failed = failedVault(vaults);
  if (failed !== undefined) {
    return `Could not send the vault of “${failed.folder}”: ${failed.error ?? "no reason given"}.`;
  }
  if (!on) return "Turn on the switch to send the vaults of this peer.";
  if (vaults.some((v) => v.state === "pending")) return "A change waits to be sent.";
  const newest = newestSend(vaults);
  return newest === null
    ? "No cloud copy sent yet."
    : `Last cloud copy sent at ${timeText(newest)}.`;
}

/** What the row of a peer says, in one or two short sentences. */
export function peerText(cloud: PeerCloud) {
  switch (cloud.state) {
    case "served":
      return servedText(cloud.vaults, cloud.vault_space);
    case "own-connection":
      return "This peer sends its vaults with its own Google Drive.";
    case "sent-by":
      return `${cloud.main} sends the vaults of this peer.`;
    case "no-answer":
      return "This peer did not answer. Its state shows here when it answers.";
    case "update":
      return "Update Ralphy on this peer. Then it can send its vaults through this daemon.";
    default: {
      const unknown: never = cloud;
      return unknown;
    }
  }
}

/** A state badge: its text and its classes (`docs/design-system/chip-badge.md`). */
export type Badge = { text: string; cls: string };

/** The badge of a peer row; null when the switch alone shows the state. */
export function peerBadge(cloud: PeerCloud): Badge | null {
  switch (cloud.state) {
    case "served":
      return failedVault(cloud.vaults) === undefined
        ? null
        : { text: "Not sent", cls: "badge tone-danger" };
    case "own-connection":
      return { text: "Own Google Drive", cls: "badge tone-live" };
    case "sent-by":
      return { text: "Sent by another daemon", cls: "badge" };
    case "no-answer":
      return { text: "No answer", cls: "badge" };
    case "update":
      return { text: "Update needed", cls: "badge tone-warn" };
    default: {
      const unknown: never = cloud;
      return unknown;
    }
  }
}

/** A failed send shows its line as an error line. */
export const peerFailed = (cloud: PeerCloud) =>
  cloud.state === "served" && failedVault(cloud.vaults) !== undefined;

/** Only a peer this daemon may send for has a switch. */
export const hasSwitch = (peer: CloudPeer) => peer.cloud.state === "served";

export const switchOn = (peer: CloudPeer) =>
  peer.cloud.state === "served" && peer.cloud.vault_space;

/** The text of a refused switch, by its status. */
function refusalText(status: number) {
  if (status === 404) return "This daemon no longer knows that peer.";
  if (status === 502) return "The peer did not answer. Try again.";
  return `The peer answered ${status}.`;
}

/** Turns the vault space of `peer` on or off, on the peer; "" when done, else why not. */
export async function setPeerSpace(peer: CloudPeer, vaults: boolean) {
  try {
    const res = await apiFetch("POST /api/cloud-storage/space", {
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ vaults, daemon_id: peer.daemon_id }),
    });
    if (!res.ok) return refusalText(res.status);
    const reply = await res.json();
    if (peer.cloud.state === "served") peer.cloud.vault_space = reply.vault_space;
    return "";
  } catch {
    return "The daemon did not answer.";
  }
}
