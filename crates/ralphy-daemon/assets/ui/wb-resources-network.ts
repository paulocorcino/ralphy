// The network interfaces of the Performance sub-tab: which rows the list shows,
// and the facts of the selected one (ADR-0107 D14). Pure functions of a frame.
import type { DetailInterface } from "./wb-machine-wire.d.ts";
import { count, plain } from "./wb-number.ts";

/** One line of the fact list under the numbers. */
export type Fact = { label: string; value: string };

const addressed = (i: DetailInterface) =>
  i.facts != null && i.facts.ipv4.length + i.facts.ipv6.length > 0;

/**
 * The interfaces with an address, which are those in use; `chosen` always stays.
 * All of them when none has one, or when the daemon sends no facts.
 */
export function inUse(all: DetailInterface[], chosen: string): DetailInterface[] {
  if (!all.some((i) => addressed(i))) return all;
  return all.filter((i) => addressed(i) || i.name === chosen);
}

/** The text of the button that shows the interfaces left out, or "" with none. */
export function moreText(hidden: number): string {
  if (hidden === 0) return "";
  return `+${hidden} ${hidden === 1 ? "interface" : "interfaces"} with no address`;
}

/** The first address of an interface, "Not connected", or "" when not known. */
export function addressText(i: DetailInterface): string {
  if (i.facts == null) return "";
  if (!i.facts.connected) return "Not connected";
  return i.facts.ipv4[0]?.address ?? i.facts.ipv6[0] ?? "No address";
}

// 585000000 as "585 Mb/s", 2500000000 as "2.5 Gb/s"; a link speed counts in thousands.
function speedText(bits: number): string {
  const mega = bits / 1_000_000;
  return mega < 1000 ? `${count(mega)} Mb/s` : `${plain(Math.round(mega / 100) / 10)} Gb/s`;
}

/** The facts of an interface that are known, in the order a person looks for them. */
export function interfaceFacts(i: DetailInterface): Fact[] {
  const facts = i.facts;
  if (facts == null) return [];
  const many = facts.ipv4.length > 1;
  const rows: [string, string | null][] = [
    ["Status", facts.connected ? null : "Not connected"],
    ...facts.ipv4.flatMap((ip, n): [string, string][] => [
      [many ? `IPv4 address ${n + 1}` : "IPv4 address", ip.address],
      [many ? `Subnet mask ${n + 1}` : "Subnet mask", `${ip.mask} (/${ip.prefix})`],
    ]),
    ["Gateway", facts.gateway],
    ["IPv6 address", facts.ipv6.join(", ")],
    ["MAC address", facts.mac],
    ["Link speed", facts.bits_per_second === null ? null : speedText(facts.bits_per_second)],
  ];
  return rows.flatMap(([label, value]) =>
    value === null || value === "" ? [] : [{ label, value }],
  );
}
