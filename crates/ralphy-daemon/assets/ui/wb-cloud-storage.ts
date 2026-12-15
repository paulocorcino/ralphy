/* ---------------------------------------------------------------------------
   Settings → Cloud storage: connect this daemon to Google Drive with the
   device flow (ADR-0103). The daemon owns the token: the page sees only the
   connection (`/api/cloud-storage`), never a credential. The Peers part
   (`wb-cloud-peers.ts`) shows the peers this daemon sends vaults for.

   While a code waits, the section reads `GET /api/cloud-storage` every 5 s,
   so it shows the account once the operator entered the code on the Google
   page. `main.ts` registers the component as `wbCloudStorage` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import {
  hasSwitch,
  peerBadge,
  peerFailed,
  peerText,
  setPeerSpace,
  switchOn,
} from "./wb-cloud-peers.ts";
import type { Badge, CloudPeer } from "./wb-cloud-peers.ts";
import { sendWindow } from "./wb-events.ts";
import { wbQr } from "./wb-qr.ts";

/** One connection (`api_cloud_storage::ConnectionReply`). */
export type CloudConnection =
  | { state: "disconnected" }
  | { state: "waiting"; user_code: string; verify_url: string; expires_at: string }
  | { state: "code-expired" }
  | { state: "connected"; account: string };

/** The reply of `GET /api/cloud-storage` (`api_cloud_storage::FleetReply`). */
export type CloudStorageReply = {
  local: { provider: string | null; connection: CloudConnection; vault_space: boolean };
  peers: CloudPeer[];
};

/** How often the section reads the state while a code waits. */
export const POLL_MS = 5000;

/** The local time of day of an RFC 3339 instant, as the clock of this device shows it. */
const clockText = (rfc3339: string) =>
  new Date(rfc3339).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

/** What a connection means for the operator, in one or two short sentences. */
export function stateText(connection: CloudConnection) {
  switch (connection.state) {
    case "disconnected":
      return "Your vaults are only on this machine.";
    case "waiting":
      return `The code expires at ${clockText(connection.expires_at)}.`;
    case "code-expired":
      return "The code expired before you entered it. Get a new code to try again.";
    case "connected":
      return `Account: ${connection.account}`;
    default: {
      const unknown: never = connection;
      return unknown;
    }
  }
}

/** The state badge of a connection. */
export function connectionBadge(connection: CloudConnection): Badge {
  switch (connection.state) {
    case "disconnected":
      return { text: "Not connected", cls: "badge" };
    case "waiting":
      return { text: "Waiting for the code", cls: "badge tone-info" };
    case "code-expired":
      return { text: "Code expired", cls: "badge tone-warn" };
    case "connected":
      return { text: "Connected", cls: "badge tone-live" };
    default: {
      const unknown: never = connection;
      return unknown;
    }
  }
}

/** The text of a refused change, by its status. */
function refusalText(status: number) {
  if (status === 409) return "This build of Ralphy cannot connect to Google Drive.";
  if (status === 502) return "Google Drive did not answer. Try again.";
  return `The daemon answered ${status}.`;
}

const waiting = (c: CloudConnection | null) => c?.state === "waiting";
const startable = (c: CloudConnection | null) =>
  c?.state === "disconnected" || c?.state === "code-expired";
const codeOf = (c: CloudConnection | null) => (c?.state === "waiting" ? c.user_code : "");
const qrOf = (c: CloudConnection | null) => (c?.state === "waiting" ? wbQr(c.verify_url) : "");

type ChangeRoute = "POST /api/cloud-storage/connect" | "POST /api/cloud-storage/disconnect";

/** Copies the code, then opens the Google page in a new tab. Both start in
 * the click, so the browser lets the tab open. */
function copyAndOpenOf(c: CloudConnection | null) {
  if (c?.state !== "waiting") return Promise.resolve(false);
  const clipboard = navigator.clipboard;
  // oxlint-disable-next-line typescript/no-unnecessary-condition -- absent when insecure
  const copy = clipboard === undefined ? null : clipboard.writeText(c.user_code);
  window.open(c.verify_url, "_blank", "noopener");
  return copy === null
    ? Promise.resolve(false)
    : copy.then(
        () => true,
        () => false,
      );
}

// `loaded` is set only by a reply the daemon served, so a failed read never
// shows as "not connected" (ADR-0070 D3).
export function cloudStorage() {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return component([], {
    loaded: false,
    busy: false,
    error: "",
    note: "",
    reply: null as CloudStorageReply | null,
    init() {
      void this.load();
    },
    destroy() {
      clearTimeout(timer);
    },
    local() {
      return this.reply?.local.connection ?? null;
    },
    noProvider() {
      return this.loaded && this.reply?.local.provider === null;
    },
    cardShown() {
      return this.loaded && !this.noProvider();
    },
    canConnect() {
      return !this.noProvider() && startable(this.local());
    },
    isWaiting() {
      return waiting(this.local());
    },
    isExpired() {
      return this.local()?.state === "code-expired";
    },
    connectLabel() {
      return this.isExpired() ? "Get a new code" : "Connect Google Drive";
    },
    spaceShown() {
      return this.isConnected();
    },
    vaultSpace() {
      return this.reply?.local.vault_space === true;
    },
    spaceNote() {
      return (
        "Ralphy sends the encrypted vault file and the folder name. " +
        "It sends a vault one minute after it changes."
      );
    },
    isConnected() {
      return this.local()?.state === "connected";
    },
    code() {
      return codeOf(this.local());
    },
    qrHtml() {
      return qrOf(this.local());
    },
    badge() {
      const local = this.local();
      return this.loaded && local !== null ? connectionBadge(local) : null;
    },
    badgeText() {
      return this.badge()?.text ?? "";
    },
    badgeClass() {
      return this.badge()?.cls ?? "";
    },
    stateLine() {
      const local = this.local();
      return this.loaded && local !== null ? stateText(local) : "";
    },
    peers() {
      return this.reply?.peers ?? [];
    },
    hasPeers() {
      return this.peers().length > 0;
    },
    peersNote() {
      return this.isConnected()
        ? "A peer without its own Google Drive can send its vaults through this daemon. " +
            "Each peer keeps its own switch."
        : "Connect Google Drive first. Then your peers can send their vaults through this daemon.";
    },
    peerBadgeText(peer: CloudPeer) {
      return peerBadge(peer.cloud)?.text ?? "";
    },
    peerBadgeClass(peer: CloudPeer) {
      return peerBadge(peer.cloud)?.cls ?? "";
    },
    peerLineClass(peer: CloudPeer) {
      return peerFailed(peer.cloud) ? "error-line" : "help-text";
    },
    peerLine(peer: CloudPeer) {
      return peerText(peer.cloud);
    },
    peerSwitchShown(peer: CloudPeer) {
      return hasSwitch(peer);
    },
    peerSwitchOn(peer: CloudPeer) {
      return switchOn(peer);
    },
    async load() {
      this.error = "";
      try {
        const res = await apiFetch("GET /api/cloud-storage");
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        this.reply = await res.json();
        this.loaded = true;
      } catch (e) {
        this.loaded = false;
        this.reply = null;
        const why = e instanceof Error ? e.message : String(e);
        this.error = `Could not read the cloud storage state: ${why}.`;
      }
      this.schedule();
    },
    // One read 5 s from now while this daemon waits for a code.
    schedule() {
      clearTimeout(timer);
      if (waiting(this.local())) timer = setTimeout(() => void this.load(), POLL_MS);
    },
    connect() {
      return this.change("POST /api/cloud-storage/connect");
    },
    async disconnect() {
      const ok = await this.$store.modals.askConfirm({
        title: "Disconnect Google Drive?",
        message:
          "This daemon stops sending cloud copies. The copies already sent stay in Google Drive.",
        confirmLabel: "Disconnect",
      });
      if (ok) await this.change("POST /api/cloud-storage/disconnect");
    },
    openRestore() {
      sendWindow(window, "workbench:cloud-restore-open", { repo: null });
    },
    async copyAndOpen() {
      this.note = (await copyAndOpenOf(this.local())) ? "The code is copied." : "";
    },
    // One change at a time; its reply replaces the connection of this daemon.
    async change(route: ChangeRoute) {
      this.busy = true;
      this.note = "";
      try {
        const res = await apiFetch(route, {
          headers: { "Content-Type": "application/json" },
          body: "{}",
        });
        if (!res.ok) {
          this.note = refusalText(res.status);
          return;
        }
        const connection = await res.json();
        if (this.reply !== null) this.reply.local.connection = connection;
        this.schedule();
      } catch {
        this.note = "The daemon did not answer.";
      } finally {
        this.busy = false;
      }
    },
    // Turns the vault space on or off for this daemon; the reply gives the state.
    async toggleSpace() {
      this.busy = true;
      this.note = "";
      try {
        const res = await apiFetch("POST /api/cloud-storage/space", {
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ vaults: !this.vaultSpace() }),
        });
        if (!res.ok) {
          this.note = refusalText(res.status);
          return;
        }
        const reply = await res.json();
        if (this.reply !== null) this.reply.local.vault_space = reply.vault_space;
      } catch {
        this.note = "The daemon did not answer.";
      } finally {
        this.busy = false;
      }
    },
    // Turns the vault space of `peer` on or off; the switch is written on the peer.
    async togglePeer(peer: CloudPeer) {
      this.busy = true;
      this.note = await setPeerSpace(peer, !switchOn(peer));
      this.busy = false;
    },
  });
}
