/* ---------------------------------------------------------------------------
   The Ports sub-tab of the Resources tab: the TCP ports that listen on a
   machine, each with what it belongs to and one action (ADR-0107 D5, D15;
   ADR-0073 D2).

   An Alpine component on the `.resources-ports` element, inside the tab of
   `wb-resources.ts`: the tab holds the `detail` channel and keeps the last
   `ports` frame of each machine; this component reads it through the scope of
   the tab (`PortsHost`) and shows it. A process name is written with
   `x-text`: it is text, never markup.

   `main.ts` and `detached-resources-main.ts` register it.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { DASH } from "./wb-machine-reason.ts";
import type { PortRow, PortsFrame } from "./wb-machine-wire.d.ts";
import { belongsCell, showMachineConsole, tableNote } from "./wb-resources-top.ts";
import type { BelongsCell, TopCell } from "./wb-resources-top.ts";

/** What the tab gives this component, through the scope it nests in. */
type PortsHost = {
  /** The last `ports` frame of each machine, by daemon key. */
  ports: Record<string, PortsFrame>;
  machineKey(): string | null;
  /** Whether the Ports sub-tab is the one on screen. */
  portsOn(): boolean;
  /** Whether the tab is on the desk: the window of one machine has no consoles. */
  onDesk(): boolean;
};

/** The one action of a row: a link to open, or the address to copy. */
export type PortAction = { kind: "open"; href: string } | { kind: "copy" };

/** One listening socket, as its row shows it. */
export type PortRowView = {
  key: string;
  port: string;
  /** `this machine` or `whole network`, and the class of its tag. */
  reach: string;
  reachCls: string;
  /** The title of the tag: the address the socket listens on. */
  address: string;
  belongs: BelongsCell;
  process: TopCell;
  pid: TopCell;
  /** The link of "Open", or "" when the row offers "Copy address". */
  href: string;
  open: boolean;
  copy: boolean;
  /** What the address button says. */
  copyLabel: string;
  /** What "Copy address" puts on the clipboard. */
  copyText: string;
};

const NOTE = "Listening ports, every 10 s.";
const LOOPBACK = new Set(["localhost", "127.0.0.1", "[::1]", "::1"]);
const ANY_ADDRESS = new Set(["0.0.0.0", "::"]);

/** Whether `http://localhost` reaches the socket: it listens on loopback or on any address. */
function localhostReaches(row: PortRow): boolean {
  return row.reach === "this_machine" || ANY_ADDRESS.has(row.address);
}

/** Whether `localhost` in the browser names the machine of the daemon shown. */
function localhostIsTheMachine(pageHost: string, isPageDaemon: boolean): boolean {
  return isPageDaemon && LOOPBACK.has(pageHost.toLowerCase());
}

/**
 * "Open" when the page is at a loopback address, shows its own daemon, and
 * localhost reaches the socket; else "Copy address".
 */
export function portAction(pageHost: string, isPageDaemon: boolean, row: PortRow): PortAction {
  return localhostIsTheMachine(pageHost, isPageDaemon) && localhostReaches(row)
    ? { kind: "open", href: `http://localhost:${row.port}` }
    : { kind: "copy" };
}

/**
 * The address and port of a socket as typed. A socket for any address is
 * `localhost` only when localhost is the machine shown; else it is sent as it
 * is, because the page knows no host name of a peer or of a remote page's host.
 */
function listenAddress(address: string, port: number, localhostNamesIt: boolean): string {
  if (localhostNamesIt && ANY_ADDRESS.has(address)) return `localhost:${port}`;
  return address.includes(":") ? `[${address}]:${port}` : `${address}:${port}`;
}

// The daemon sends the reason of a missing value as readable text.
function valueCell(value: string | number | null, why: string | undefined): TopCell {
  return value === null
    ? { text: DASH, why: why ?? "Not known" }
    : { text: String(value), why: "" };
}

/** The row of a socket, as the table shows it. */
export function rowView(
  row: PortRow,
  page: { host: string; isPageDaemon: boolean; onDesk: boolean; copied: string },
): PortRowView {
  const key = `${row.address}:${row.port}`;
  const action = portAction(page.host, page.isPageDaemon, row);
  const network = row.reach === "network";
  return {
    key,
    port: String(row.port),
    reach: network ? "whole network" : "this machine",
    reachCls: network ? "ports-reach ports-reach-network" : "ports-reach",
    address: row.address,
    belongs: belongsCell(row.belongs_to, page.onDesk),
    process: valueCell(row.process, row.unknown.process),
    pid: valueCell(row.pid, row.unknown.pid),
    href: action.kind === "open" ? action.href : "",
    open: action.kind === "open",
    copy: action.kind === "copy",
    copyLabel: page.copied === key ? "Copied" : "Copy address",
    copyText: listenAddress(
      row.address,
      row.port,
      localhostIsTheMachine(page.host, page.isPageDaemon),
    ),
  };
}

/** The rows whose port number holds `query`, spaces around it left out. */
export function matching<T extends { port: string }>(rows: T[], query: string): T[] {
  const wanted = query.trim();
  return wanted === "" ? rows : rows.filter((row) => row.port.includes(wanted));
}

/** The line above the table: what it is, or why it has no rows. */
export function noteOf(frame: PortsFrame | undefined): string {
  if (frame === undefined) return "";
  const note = tableNote(frame, "This daemon does not send its ports.", NOTE);
  const cut = frame.cut ?? "";
  return note === NOTE && cut !== "" ? `${note} ${cut}` : note;
}

export function wbResourcesPorts() {
  return component([], {
    /** What is typed in the search field. */
    query: "",
    /** The key of the row whose address was copied last. */
    copied: "",
    shown(this: PortsHost) {
      return this.portsOn();
    },
    rows(this: PortsHost & { query: string; copied: string }): PortRowView[] {
      const key = this.machineKey();
      const frame = key === null ? undefined : this.ports[key];
      const page = {
        host: window.location.hostname,
        isPageDaemon: key === "local",
        onDesk: this.onDesk(),
        copied: this.copied,
      };
      return matching(
        (frame?.rows ?? []).map((row) => rowView(row, page)),
        this.query,
      );
    },
    note(this: PortsHost) {
      const key = this.machineKey();
      return noteOf(key === null ? undefined : this.ports[key]);
    },
    openConsole(this: PortsHost & AlpineMagics, id: number | null) {
      showMachineConsole(this, id);
    },
    // Copy the address of a row; a page that has no clipboard (plain http) copies nothing.
    async copyAddress(this: { copied: string }, row: PortRowView) {
      // oxlint-disable-next-line typescript/no-unnecessary-condition -- absent when insecure
      if (navigator.clipboard === undefined) return;
      try {
        await navigator.clipboard.writeText(row.copyText);
        this.copied = row.key;
      } catch {
        this.copied = "";
      }
    },
  });
}
