/* What the Network tab of the detail pane shows: the published ports of a container, its
   networks and the containers it reaches on each (ADR-0105 D17, D19). The header of the pane
   takes its "Open" button from the same ports. Pure: no Alpine and no page.

   The component of the Origin tab (`wb-containers-origin.ts`) shows it: the networks come
   with its read. */
import type { ContainerDetail, ContainerNetwork, ContainerPort } from "./wb-containers-wire.d.ts";
import { DASH } from "./wb-machine-reason.ts";
import { listenAddress, localhostIsTheMachine, portAction } from "./wb-port-action.ts";

const SHORT_ID = 12;

/** One published port, as its row shows it. */
export type PublishedPort = {
  key: string;
  port: number;
  /** The address and port as the engine published them. */
  host: string;
  inside: number;
  protocol: string;
  href: string;
  open: boolean;
  copy: boolean;
  /** What "Copy address" puts on the clipboard. */
  copyText: string;
};

type Published = ContainerPort & { public: number };

// Docker names one port once for IPv4 and once for IPv6: it is one row, the IPv4 address first.
function grouped(ports: ContainerPort[]) {
  const rows = new Map<string, { port: Published; addresses: string[] }>();
  // Port 0 is one that the engine has not chosen yet.
  const published = ports.filter((port): port is Published => (port.public ?? 0) !== 0);
  for (const port of published) {
    const key = `${port.public} ${port.private} ${port.protocol ?? "tcp"}`;
    const row = rows.get(key) ?? { port, addresses: [] };
    row.addresses.push(port.ip ?? "0.0.0.0");
    rows.set(key, row);
  }
  return [...rows].map(([key, { port, addresses }]) => ({
    key,
    port,
    addresses: addresses.toSorted((a, b) => Number(a.includes(":")) - Number(b.includes(":"))),
  }));
}

/** The published ports by their port of the host, each with its one action (ADR-0105 D19).
 * `isPageDaemon`: the container is on the daemon of the page. */
export function publishedPorts(
  { ports, state }: Pick<ContainerDetail, "ports" | "state">,
  pageHost: string,
  isPageDaemon: boolean,
): PublishedPort[] {
  const rows = grouped(ports).map(({ key, port, addresses }) => {
    const inside = port.private;
    const protocol = port.protocol ?? "tcp";
    const socket = { port: port.public, inside, protocol, addresses };
    const action = portAction(pageHost, isPageDaemon, socket);
    const [address = "0.0.0.0"] = addresses;
    // A container that does not run answers on no port.
    const href = action.kind === "open" && state === "running" ? action.href : "";
    const here = localhostIsTheMachine(pageHost, isPageDaemon);
    return {
      key,
      port: port.public,
      host: listenAddress(address, port.public, false),
      inside,
      protocol,
      href,
      open: href !== "",
      copy: href === "",
      copyText: listenAddress(address, port.public, here),
    };
  });
  return rows.toSorted((a, b) => a.port - b.port);
}

/** The rows of the networks table; a fact that the engine did not say is a dash. */
export const networkRows = (networks: ContainerNetwork[]) =>
  networks.map((network) => ({
    name: network.name,
    driver: network.driver ?? DASH,
    address: network.address ?? DASH,
    gateway: network.gateway ?? DASH,
    aliases: network.aliases.join(", ") || DASH,
  }));

/** The other containers of each network that has some. */
export const reachesOf = (networks: ContainerNetwork[]) =>
  networks.filter((network) => network.neighbors.length > 0).map((network) => neighborsOf(network));

const neighborsOf = ({ name, neighbors }: ContainerNetwork) => ({
  name,
  title: `Reaches on ${name}`,
  neighbors: neighbors.map((one) => ({
    key: one.id,
    text: `${one.name ?? one.id.slice(0, SHORT_ID)} · ${one.address}`,
  })),
});
