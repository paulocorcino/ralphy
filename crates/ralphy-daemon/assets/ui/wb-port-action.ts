/* ---------------------------------------------------------------------------
   What the page offers for a port: a link to open, or the address to copy
   (ADR-0105 D19, ADR-0107 D16). The Ports sub-tab of Resources and the Network
   tab of a container use it. Pure but for the clipboard.
   --------------------------------------------------------------------------- */

/** What the rule says of a port. The Network tab has "Copy address" beside "Open" too. */
export type PortAction = { kind: "open"; href: string } | { kind: "copy" };

/** What the rule reads of one port. */
export type PortSocket = {
  port: number;
  protocol?: string | undefined;
  /** Every address the port listens on. */
  addresses: string[];
  /** The daemon said that only its own machine can connect. */
  thisMachine?: boolean;
  system?: boolean | undefined;
  /** The port inside a container that `port` leads to. */
  inside?: number;
};

/** Known ports a browser cannot open: SSH, SQL Server, MySQL, PostgreSQL and Redis. */
const NOT_HTTP = new Set([22, 1433, 3306, 5432, 6379]);
const LOOPBACK = new Set(["localhost", "127.0.0.1", "[::1]", "::1"]);
const ANY_ADDRESS = new Set(["0.0.0.0", "::"]);

/** Whether `http://localhost` reaches the port: it listens on loopback or on any address. */
function localhostReaches({ thisMachine, addresses }: PortSocket): boolean {
  if (thisMachine === true) return true;
  return addresses.some((address) => ANY_ADDRESS.has(address) || LOOPBACK.has(address));
}

/** Whether the port can be a page: TCP, no part of the system, no known other service. */
function mayBePage({ protocol, system, port, inside }: PortSocket): boolean {
  if (protocol === "udp" || protocol === "sctp" || system === true) return false;
  return !NOT_HTTP.has(port) && !(inside !== undefined && NOT_HTTP.has(inside));
}

/** Whether `localhost` in the browser names the machine of the daemon shown. */
export function localhostIsTheMachine(pageHost: string, isPageDaemon: boolean): boolean {
  return isPageDaemon && LOOPBACK.has(pageHost.toLowerCase());
}

/**
 * "Open" when the page is at a loopback address, shows its own daemon, the port
 * can be a page, and localhost reaches it; else "Copy address".
 */
export function portAction(
  pageHost: string,
  isPageDaemon: boolean,
  socket: PortSocket,
): PortAction {
  const here = localhostIsTheMachine(pageHost, isPageDaemon) && localhostReaches(socket);
  return here && mayBePage(socket)
    ? { kind: "open", href: `http://localhost:${socket.port}` }
    : { kind: "copy" };
}

/**
 * The address and port of a socket as typed. A socket for any address is
 * `localhost` only when localhost is the machine shown; else it is sent as it
 * is, because the page knows no host name of a peer or of a remote page's host.
 */
export function listenAddress(address: string, port: number, localhostNamesIt: boolean): string {
  if (localhostNamesIt && ANY_ADDRESS.has(address)) return `localhost:${port}`;
  return address.includes(":") ? `[${address}]:${port}` : `${address}:${port}`;
}

/** Put `text` on the clipboard; `false` when the page has none (plain http) or refuses. */
export async function copyText(text: string): Promise<boolean> {
  // oxlint-disable-next-line typescript/no-unnecessary-condition -- absent when insecure
  if (navigator.clipboard === undefined) return false;
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
