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

/** The summary of the vaults of a served peer: a failure first, then a wait, then a send. */
function servedText(vaults: readonly PeerVaultRow[]) {
  const failed = vaults.find((v) => v.state === "failed");
  if (failed !== undefined) return `Failed: ${failed.error ?? "a vault was not sent"}`;
  if (vaults.some((v) => v.state === "pending")) return "Pending";
  const newest = newestSend(vaults);
  return newest === null ? "No vault sent yet" : `Sent at ${timeText(newest)}`;
}

/** What the row of a peer says. */
export function peerText(cloud: PeerCloud) {
  switch (cloud.state) {
    case "served":
      return servedText(cloud.vaults);
    case "own-connection":
      return "Uses its own Google Drive";
    case "sent-by":
      return `Sent by ${cloud.main}`;
    case "no-answer":
      return "Did not answer";
    case "update":
      return "Update this peer to send its vaults";
    default: {
      const unknown: never = cloud;
      return unknown;
    }
  }
}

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
