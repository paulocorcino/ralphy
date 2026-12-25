/* ---------------------------------------------------------------------------
   The Ports sub-tab of the Resources tab: the open ports of a machine, each
   with what it belongs to, what its process uses and one action (ADR-0107 D5,
   D16; ADR-0073 D2).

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
import { RESOURCES_TAB } from "./wb-machine-store.ts";
import type { PortRow, PortsFrame } from "./wb-machine-wire.d.ts";
import { belongsCell, showMachineConsole, tableNote, usageCells } from "./wb-resources-top.ts";
import type { BelongsCell, TopCell } from "./wb-resources-top.ts";
import { runningTime } from "./wb-time.ts";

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

/** One open port, as its row shows it. */
export type PortRowView = {
  key: string;
  port: string;
  type: string;
  system: boolean;
  /** `Local` or `Network`, and the class of its tag. */
  access: string;
  accessCls: string;
  /** The title of the tag: who can connect, and the addresses. */
  accessTitle: string;
  belongs: BelongsCell;
  process: TopCell;
  /** The title of the process: its file, its user and how long it runs. */
  about: string;
  pid: TopCell;
  connections: TopCell;
  cpu: TopCell;
  memory: TopCell;
  io: TopCell;
  /** The link of "Open", or "" when the row offers "Copy address". */
  href: string;
  open: boolean;
  copy: boolean;
  /** What the address button says. */
  copyLabel: string;
  /** What "Copy address" puts on the clipboard. */
  copyText: string;
};

/** What the page knows beside the row. */
type Page = {
  host: string;
  isPageDaemon: boolean;
  onDesk: boolean;
  copied: string;
  /** When the frame was read, in ms, or null. */
  at: number | null;
};

const NOTE = "Open ports, every 10 s.";
const NOT_SENT = "This daemon does not send it";
/** Known ports a browser cannot open: SSH, SQL Server, MySQL, PostgreSQL and Redis. */
const NOT_HTTP = new Set([22, 1433, 3306, 5432, 6379]);
const LOOPBACK = new Set(["localhost", "127.0.0.1", "[::1]", "::1"]);
const ANY_ADDRESS = new Set(["0.0.0.0", "::"]);

/** Every address of a port; an older peer sends one. */
function addressesOf(row: PortRow): string[] {
  return row.addresses ?? [row.address];
}

/** Whether `http://localhost` reaches the port: it listens on loopback or on any address. */
function localhostReaches(row: PortRow): boolean {
  if (row.reach === "this_machine") return true;
  return addressesOf(row).some((address) => ANY_ADDRESS.has(address) || LOOPBACK.has(address));
}

/** Whether the port can be a page: TCP, no part of the system, no known other service. */
function mayBePage(row: PortRow): boolean {
  return row.protocol !== "udp" && row.system !== true && !NOT_HTTP.has(row.port);
}

/** Whether `localhost` in the browser names the machine of the daemon shown. */
function localhostIsTheMachine(pageHost: string, isPageDaemon: boolean): boolean {
  return isPageDaemon && LOOPBACK.has(pageHost.toLowerCase());
}

/**
 * "Open" when the page is at a loopback address, shows its own daemon, the port
 * can be a page, and localhost reaches it; else "Copy address".
 */
export function portAction(pageHost: string, isPageDaemon: boolean, row: PortRow): PortAction {
  const here = localhostIsTheMachine(pageHost, isPageDaemon) && localhostReaches(row);
  return here && mayBePage(row)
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

const notSent = (): TopCell => ({ text: DASH, why: NOT_SENT });

/** The CPU, memory and I/O cells; a dash in each when an older peer sent the row. */
function usageOf({ cpu, memory, io, unknown }: PortRow) {
  if (cpu === undefined || memory === undefined || io === undefined) {
    return { cpu: notSent(), memory: notSent(), io: notSent() };
  }
  return usageCells({ cpu, memory, io, unknown });
}

/** The file, the user and the running time of a process, a line each; what is not known is out. */
function aboutText({ path, owner, started }: PortRow, at: number | null): string {
  const runs = started == null || at === null ? null : runningTime((at - started) / 1000);
  const lines = [
    path ?? "",
    owner == null ? "" : `User: ${owner}`,
    runs === null ? "" : `Running for ${runs}`,
  ];
  return lines.filter((line) => line !== "").join("\n");
}

/** The tag that says who can connect. */
function accessTag(row: PortRow) {
  const network = row.reach === "network";
  const who = network
    ? "Other computers can connect, if the firewall allows it."
    : "Only this computer can connect.";
  return {
    access: network ? "Network" : "Local",
    accessCls: network ? "ports-access ports-access-network" : "ports-access",
    accessTitle: `${who}\n${addressesOf(row).join(", ")}`,
  };
}

/** The row of a port, as the table shows it. */
export function rowView(row: PortRow, page: Page): PortRowView {
  const type = (row.protocol ?? "tcp").toUpperCase();
  const key = `${type} ${row.address}:${row.port} ${row.pid}`;
  const action = portAction(page.host, page.isPageDaemon, row);
  const process = valueCell(row.process, row.unknown.process);
  return {
    key,
    port: String(row.port),
    type,
    system: row.system === true,
    ...accessTag(row),
    belongs: belongsCell(row.belongs_to, page.onDesk),
    process,
    about: process.why || aboutText(row, page.at),
    pid: valueCell(row.pid, row.unknown.pid),
    connections:
      row.connections === undefined
        ? notSent()
        : valueCell(row.connections, row.unknown.connections),
    ...usageOf(row),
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

/**
 * The rows whose port number holds `query`, spaces around it left out. A search
 * looks in every port; with none, the ports of the system show only on request.
 */
export function matching<T extends { port: string; system: boolean }>(
  rows: T[],
  query: string,
  showSystem: boolean,
): T[] {
  const wanted = query.trim();
  if (wanted !== "") return rows.filter((row) => row.port.includes(wanted));
  return showSystem ? rows : rows.filter((row) => !row.system);
}

/** The line above the table: what it is, or why it has no rows. */
export function noteOf(frame: PortsFrame | undefined): string {
  if (frame === undefined) return "";
  const note = tableNote(frame, "This daemon does not send its ports.", NOTE);
  const cut = frame.cut ?? "";
  return note === NOTE && cut !== "" ? `${note} ${cut}` : note;
}

/** The rows with a key of their own: two ports of hidden processes can look the same. */
function uniqueKeys(rows: PortRowView[]): PortRowView[] {
  const seen = new Map<string, number>();
  return rows.map((row) => {
    const times = (seen.get(row.key) ?? 0) + 1;
    seen.set(row.key, times);
    return times === 1 ? row : { ...row, key: `${row.key} ${times}` };
  });
}

// The last `ports` frame of the machine on screen.
function frameOf(host: PortsHost): PortsFrame | undefined {
  const key = host.machineKey();
  return key === null ? undefined : host.ports[key];
}

/** How many ports of the frame are part of the system. */
function systemCount(host: PortsHost): number {
  return (frameOf(host)?.rows ?? []).filter((row) => row.system === true).length;
}

const emptyKey = (): string | null => null;

export function wbResourcesPorts() {
  return component([], {
    /** What is typed in the search field. */
    query: "",
    /** The machine whose system ports show, or null: off for each tab that opens. */
    systemOf: emptyKey(),
    /** The key of the row whose address was copied last. */
    copied: "",
    shown(this: PortsHost) {
      return this.portsOn();
    },
    showsSystem(this: PortsHost & { systemOf: string | null }) {
      return this.systemOf !== null && this.systemOf === this.machineKey();
    },
    toggleSystem(this: PortsHost & { systemOf: string | null }) {
      const key = this.machineKey();
      this.systemOf = this.systemOf === key ? null : key;
    },
    // A tab that closed forgets the choice; the window of one machine has no tabs.
    forgetClosed(this: PortsHost & AlpineMagics & { systemOf: string | null }) {
      if (this.systemOf === null || !this.onDesk()) return;
      const id = RESOURCES_TAB + this.systemOf;
      if (!this.$store.tabs.tabs.some((tab) => tab.id === id)) this.systemOf = null;
    },
    hasSystem(this: PortsHost) {
      return systemCount(this) > 0;
    },
    systemLabel(this: PortsHost) {
      return `Show system ports (${systemCount(this)})`;
    },
    rows(
      this: PortsHost & { query: string; copied: string; showsSystem: () => boolean },
    ): PortRowView[] {
      const frame = frameOf(this);
      const page = {
        host: window.location.hostname,
        isPageDaemon: this.machineKey() === "local",
        onDesk: this.onDesk(),
        copied: this.copied,
        at: frame?.at ?? null,
      };
      return matching(
        uniqueKeys((frame?.rows ?? []).map((row) => rowView(row, page))),
        this.query,
        this.showsSystem(),
      );
    },
    note(this: PortsHost) {
      return noteOf(frameOf(this));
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
