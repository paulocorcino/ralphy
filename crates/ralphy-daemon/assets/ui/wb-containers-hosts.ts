/* The hosts of the Containers tab: the rows of the daemons in the order of the
   Projects sidebar, the last list of each, and an engine that two hosts reach
   (ADR-0105 D9). Pure: no Alpine and no page. */
import { ageText } from "./wb-attention.ts";
import type { ReportedItem } from "./wb-containers-removal-wire.d.ts";
import type { DaemonContainers, EngineAnswer } from "./wb-containers-wire.d.ts";
import type { Group } from "./wb-fleet.ts";

export const hostKey = ({ daemon }: DaemonContainers) => daemon ?? "local";

export type Placed = { row: DaemonContainers; group: Group | null };

/** Each row with its sidebar group, in the order of the sidebar. The first row of a reply is
 * that of the daemon of the page, which is the local group. */
export function placed(rows: DaemonContainers[], groups: Group[]): Placed[] {
  const all = rows.map((row, at) => {
    const group = groups.find((g) => (at === 0 ? g.local : g.daemon === row.daemon));
    return { row, group: group ?? null };
  });
  const order = ({ group }: Placed) => (group === null ? groups.length : groups.indexOf(group));
  return all.toSorted((a, b) => order(a) - order(b));
}

/** The time (ms) of the last list of each host, by key. */
export type Heard = Record<string, number>;

/** The times after the list `rows` of `at`: a host that gave no list keeps its time. */
export function heardAt(before: Heard, rows: DaemonContainers[], at: number): Heard {
  const next = { ...before };
  for (const row of rows) {
    if (row.state === "on" || row.state === "off") next[hostKey(row)] = at;
  }
  return next;
}

/** How old the list of a host that gives no answer is, or "" when the page never had one. */
export function lastListText(row: DaemonContainers, heard: Heard, now: number): string {
  const at = heard[hostKey(row)];
  if (row.state !== "no-answer" || at === undefined) return "";
  const age = ageText(new Date(at).toISOString(), now);
  return age === "Now" ? "Last list less than 1m ago" : `Last list ${age} ago`;
}

/** An engine of another host that `row` reaches too. */
export type Elsewhere = { engine: EngineAnswer; group: Group | null };

export function elsewhere({ row }: Placed, all: Placed[]): Elsewhere[] {
  return (row.also_here ?? []).flatMap((id) =>
    all.flatMap(({ row: owner, group }) => {
      const engine = owner.engines.find((one) => one.id === id);
      return engine ? [{ engine, group }] : [];
    }),
  );
}

/** Whether `row` is a host with no engine of its own while another host has one. */
export function hasNoEngine(row: DaemonContainers, rows: DaemonContainers[]): boolean {
  const own = row.engines.length + (row.also_here ?? []).length;
  const none = row.state === "on" && own === 0;
  return none && rows.some((one) => one.engines.length > 0);
}

/** Whether no host has an engine, and every host said so. */
export function noEngineAnywhere(rows: DaemonContainers[]): boolean {
  return rows.every(
    ({ state, engines }) => (state === "on" || state === "off") && engines.length === 0,
  );
}

export const RUNS = "A removal is running on this engine.";

type At = { daemon: string | null; engine: string };
/** An engine that has an ID, of a host that answered. */
export type Here = At & { row: EngineAnswer; group: Group | null };

export const engineKey = ({ daemon, engine }: At) => `${daemon ?? ""} ${engine}`;

/** The engines that a removal can be on. */
export function enginesOf(daemons: DaemonContainers[], groups: Group[]): Here[] {
  return placed(daemons, groups).flatMap(({ row: { daemon, engines }, group }) =>
    engines.flatMap((row) => (row.id === null ? [] : [{ daemon, engine: row.id, row, group }])),
  );
}

/** The engine that `at` names, in the last list. */
export const engineIn = (daemons: DaemonContainers[], at: At | null) =>
  enginesOf(daemons, []).find((one) => at !== null && engineKey(one) === engineKey(at))?.row;

/** The IDs of the objects of one kind that wait for their end in a removal of `engine`. */
export const goingIn = (engine: EngineAnswer | undefined, kind: ReportedItem["kind"]) =>
  new Set((engine?.removing?.left ?? []).filter((i) => i.kind === kind).map((i) => i.id));

/** What a row of the lists that can be ticked is. */
export type TickKind = "containers" | "volumes" | "networks";

/** `host` is the key of a host: "local" for a daemon with no identity. */
export const tickKey = (kind: TickKind, host: string, engine: string, id: string) =>
  `${kind} ${host} ${engine} ${id}`;
