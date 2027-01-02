/* The rows of the Containers tab that can be ticked, and what the ticked ones have in common
   (ADR-0105 D16). Pure: no Alpine and no page. */
import type { Operation } from "./wb-containers-actions.ts";
import { sizeText } from "./wb-containers-facts.ts";
import { engineKey, RUNS } from "./wb-containers-hosts.ts";
import type { TickKind } from "./wb-containers-hosts.ts";
import type { Section } from "./wb-containers-objects-view.ts";
import type { RemovalTarget } from "./wb-containers-removal-view.ts";
import type { EngineView, HostView } from "./wb-containers-view.ts";

/** The most rows that can be ticked, which is the most that a daemon removes at one time. */
export const MOST_TICKS = 100;
export const FULL = `${MOST_TICKS} is the most at one time.`;

/** A row that can be ticked, with what its removal needs. */
export type Tickable = {
  key: string;
  kind: TickKind;
  daemon: string | null;
  engine: string;
  /** The ID of a container or of a network, or the name of a volume. */
  id: string;
  name: string;
  /** The host and the engine. */
  place: string;
  /** Whether its group is open. */
  isOpen: boolean;
  offers: Operation[];
  /** The measured size of a volume. */
  size: number | null;
  /** Why its engine removes nothing now, or "". */
  refusal: string;
};

const OLD = "Update Ralphy on the computer of these containers to remove them.";

const refusalOf = (removes: boolean, removing: boolean) => {
  if (!removes) return OLD;
  return removing ? RUNS : "";
};

type Page<At extends unknown[]> = {
  isOpen: (key: string) => boolean;
  placeOf: (...at: At) => string;
};

/** The containers that show, in the order of the list. */
export function containerTicks(
  hosts: HostView[],
  { isOpen, placeOf }: Page<[HostView, EngineView]>,
): Tickable[] {
  return hosts.flatMap((host) =>
    host.engines.flatMap((one) => {
      const engine = one.id;
      if (engine === null) return [];
      const at = {
        kind: "containers" as const,
        daemon: host.key === "local" ? null : host.key,
        engine,
        place: placeOf(host, one),
        size: null,
        refusal: refusalOf(one.removes, one.removing),
      };
      return one.groups.flatMap((group) =>
        group.rows
          .filter((row) => row.tick !== "")
          .map((row) => ({
            ...at,
            key: row.tick,
            id: row.key,
            name: row.name,
            isOpen: isOpen(one.key) && isOpen(group.key),
            offers: row.offers,
          })),
      );
    }),
  );
}

/** The unused volumes or networks that show, in the order of the list. */
export function objectTicks(sections: Section[], { isOpen, placeOf }: Page<[Section]>): Tickable[] {
  return sections.flatMap((section) => {
    const { daemon, engine, removing } = section;
    if (engine === null) return [];
    const at = { daemon, engine, place: placeOf(section), refusal: refusalOf(true, removing) };
    return section.groups.flatMap((group) =>
      group.rows.flatMap(({ kind, tick, id, name, size }) =>
        tick === "" || kind === "images"
          ? []
          : [{ ...at, kind, key: tick, id, name, isOpen: isOpen(group.key), offers: [], size }],
      ),
    );
  });
}

/** The keys from `from` to `to` in the order of the list. A folded group is left out. */
export function between(shown: Tickable[], from: string, to: string): string[] {
  const at = (key: string) => shown.findIndex((one) => one.key === key);
  const [first, last] = [at(from), at(to)].toSorted((a, b) => a - b);
  if (first === undefined || last === undefined || first < 0) return [to];
  const range = shown.slice(first, last + 1).filter((one) => one.isOpen);
  return range.map(({ key }) => key);
}

/** "2 selected · 1.1 GB". The size only when each volume has one. */
export function countText(ticked: Tickable[]): string {
  const sizes = ticked.flatMap(({ size }) => (size === null ? [] : [size]));
  const most = ticked.length === MOST_TICKS ? ", the most at one time" : "";
  const total = sizes.reduce((sum, size) => sum + size, 0);
  const size = sizes.length > 0 && sizes.length === ticked.length ? ` · ${sizeText(total)}` : "";
  return `${ticked.length} selected${most}${size}`;
}

/** Why the ticked rows cannot be removed together, or "". */
export function refusalIn(ticked: Tickable[]): string {
  const engines = new Set(ticked.map((one) => engineKey(one)));
  if (engines.size > 1) return "Select rows of one engine to remove them.";
  return ticked.find(({ refusal }) => refusal !== "")?.refusal ?? "";
}

const ONE: Record<TickKind, string> = {
  containers: "",
  volumes: "volume ",
  networks: "network ",
};

/** The removal of the ticked rows, which are of one engine. */
export function removalOfTicks(ticked: Tickable[]): RemovalTarget | null {
  const [first] = ticked;
  if (first === undefined || refusalIn(ticked) !== "") return null;
  const { kind, daemon, engine, place } = first;
  const isOne = ticked.length === 1;
  const sizes = ticked.flatMap(({ id, size }): [string, number][] =>
    size === null ? [] : [[id, size]],
  );
  return {
    kind: isOne && kind === "containers" ? "container" : kind,
    daemon,
    engine,
    id: ticked.map(({ id }) => id).join(","),
    name: isOne ? `${ONE[kind]}${first.name}` : `${ticked.length} ${kind}`,
    place,
    ...(kind === "volumes" ? { sizes: Object.fromEntries(sizes) } : {}),
  };
}
