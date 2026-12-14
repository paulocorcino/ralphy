/* ---------------------------------------------------------------------------
   Settings → Cloud storage: connect this daemon, or a peer, to Google Drive
   with the device flow (ADR-0103). The daemon owns the token: the page sees
   only the connection (`/api/cloud-storage`), never a credential.

   While a code waits, the section reads `GET /api/cloud-storage` every 5 s,
   so it shows the account once the operator entered the code on the Google
   page. `main.ts` registers the component as `wbCloudStorage` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { sendWindow } from "./wb-events.ts";
import { wbQr } from "./wb-qr.ts";

/** One connection (`api_cloud_storage::ConnectionReply`). */
export type CloudConnection =
  | { state: "disconnected" }
  | { state: "waiting"; user_code: string; verify_url: string; expires_at: string }
  | { state: "code-expired" }
  | { state: "connected"; account: string };

/** A peer of the joined reply; `connection` is null when it did not answer. */
export type CloudPeer = { daemon_id: string; name: string; connection: CloudConnection | null };

/** The reply of `GET /api/cloud-storage` (`api_cloud_storage::FleetReply`). */
export type CloudStorageReply = {
  local: { provider: string | null; connection: CloudConnection; vault_space: boolean };
  peers: CloudPeer[];
};

/** How often the section reads the state while a code waits. */
export const POLL_MS = 5000;

/** What a connection means for the operator, in one sentence. */
export function stateText(connection: CloudConnection | null) {
  if (connection === null) return "This daemon did not answer.";
  switch (connection.state) {
    case "disconnected":
      return "Not connected.";
    case "waiting":
      return "Enter the code on the Google page. This page shows the account when you are done.";
    case "code-expired":
      return "The code expired before it was entered.";
    case "connected":
      return `Connected as ${connection.account}.`;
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

const waiting = (c: CloudConnection | null | undefined) => c?.state === "waiting";
const startable = (c: CloudConnection | null | undefined) =>
  c?.state === "disconnected" || c?.state === "code-expired";
const codeOf = (c: CloudConnection | null | undefined) =>
  c?.state === "waiting" ? c.user_code : "";
const qrOf = (c: CloudConnection | null | undefined) =>
  c?.state === "waiting" ? wbQr(c.verify_url) : "";

type ChangeRoute = "POST /api/cloud-storage/connect" | "POST /api/cloud-storage/disconnect";

/** Copies the code, then opens the Google page in a new tab. Both start in
 * the click, so the browser lets the tab open. */
function copyAndOpenOf(c: CloudConnection | null | undefined) {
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
      return this.isExpired() ? "Get a new code" : "Connect";
    },
    spaceShown() {
      return this.isConnected();
    },
    vaultSpace() {
      return this.reply?.local.vault_space === true;
    },
    spaceNote() {
      return (
        "Sends the encrypted vault file and the folder name to Google Drive, " +
        "after each change to a vault."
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
    stateLine() {
      return this.loaded ? stateText(this.local()) : "";
    },
    peers() {
      return this.reply?.peers ?? [];
    },
    peerLine(peer: CloudPeer) {
      return stateText(peer.connection);
    },
    peerCanConnect(peer: CloudPeer) {
      return !this.noProvider() && startable(peer.connection);
    },
    peerWaiting(peer: CloudPeer) {
      return waiting(peer.connection);
    },
    peerCode(peer: CloudPeer) {
      return codeOf(peer.connection);
    },
    peerQr(peer: CloudPeer) {
      return qrOf(peer.connection);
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
    // One read 5 s from now while this daemon or a peer waits for a code.
    schedule() {
      clearTimeout(timer);
      const someWait = waiting(this.local()) || this.peers().some((p) => waiting(p.connection));
      if (someWait) timer = setTimeout(() => void this.load(), POLL_MS);
    },
    connect() {
      return this.change("POST /api/cloud-storage/connect");
    },
    connectPeer(peer: CloudPeer) {
      return this.change("POST /api/cloud-storage/connect", peer.daemon_id);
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
    async copyAndOpenPeer(peer: CloudPeer) {
      this.note = (await copyAndOpenOf(peer.connection)) ? "The code is copied." : "";
    },
    // One change at a time; its reply replaces the connection it names.
    async change(route: ChangeRoute, daemonId?: string) {
      this.busy = true;
      this.note = "";
      try {
        const res = await apiFetch(route, {
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(daemonId === undefined ? {} : { daemon_id: daemonId }),
        });
        if (!res.ok) {
          this.note = refusalText(res.status);
          return;
        }
        this.place(await res.json(), daemonId);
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
    place(connection: CloudConnection, daemonId: string | undefined) {
      const reply = this.reply;
      if (reply === null) return;
      if (daemonId === undefined) {
        reply.local.connection = connection;
        return;
      }
      const peer = reply.peers.find((p) => p.daemon_id === daemonId);
      if (peer) peer.connection = connection;
    },
  });
}
