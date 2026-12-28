/* The Images, Volumes and Networks lists, built from the replies of the daemon: the
   numbers of the header, the rows of each engine, and what Unused and the filter keep
   (ADR-0105 D9, D21). Pure: no Alpine and no page. */
import { ageText } from "./wb-attention.ts";
import { numberKey } from "./wb-containers-counts.ts";
import type { Numbers } from "./wb-containers-counts.ts";
import { sizeText } from "./wb-containers-facts.ts";
import { hasNoEngine, hostKey, placed } from "./wb-containers-hosts.ts";
import type { Placed } from "./wb-containers-hosts.ts";
import { daemonNameOf, engineKeys, KINDS, noteOf, stateText } from "./wb-containers-view.ts";
import type {
  DaemonContainers,
  EngineAnswer,
  EngineReason,
  EngineImage,
  EngineNetwork,
  EngineVolume,
  ObjectKind,
  UsingContainer,
} from "./wb-containers-wire.d.ts";
import type { Group } from "./wb-fleet.ts";
import { DASH } from "./wb-machine-reason.ts";
import { fullTime } from "./wb-time.ts";

export type ListName = "containers" | ObjectKind;

/** A segment of the header. */
export type Segment = { list: ListName; label: string };

/** The numbers of the list that shows. A long list is cut, and only the objects that are in
 * the reply can be `unused`. */
export type Tally = { list: ObjectKind; all: number; shown: number; unused: number };

const LISTS: Record<ListName, string> = {
  containers: "Containers",
  images: "Images",
  volumes: "Volumes",
  networks: "Networks",
};
const ORDER: ListName[] = ["containers", "images", "volumes", "networks"];

// An engine that did not answer in time has a number that nobody knows.
const UNKNOWN: Partial<Record<EngineReason, true>> = { "timed-out": true };
const isCounted = ({ state, reason }: EngineAnswer) =>
  state === "ready" || (reason !== undefined && UNKNOWN[reason] === true);

/** How many `list` the engines have, or `null` when one of them did not say. The containers
 * are counted in their own list; the other numbers are those of `numbers`. */
export function countOf(
  daemons: DaemonContainers[],
  list: ListName,
  numbers: Numbers,
): number | null {
  const counts = daemons.flatMap(({ daemon, engines }) =>
    engines
      .filter((one) => isCounted(one))
      .map((engine) => {
        if (list !== "containers") return numbers[numberKey(daemon, engine)]?.[list];
        return engine.state === "ready" ? engine.containers.length + engine.more : undefined;
      }),
  );
  if (counts.length === 0) return null;
  return counts.reduce<number | null>(
    (sum, count) => (sum === null || count === undefined ? null : sum + count),
    0,
  );
}

const numbered = (word: string, count: number | null) =>
  count === null ? word : `${word} ${count}`;

export function segmentsOf(daemons: DaemonContainers[], numbers: Numbers): Segment[] {
  return ORDER.map((list) => ({
    list,
    label: numbered(LISTS[list], countOf(daemons, list, numbers)),
  }));
}

/** "All 23" and "Unused 4", with no number before the list was read. */
export function unusedLabels(tally: Tally | null, list: ListName) {
  const own = tally?.list === list ? tally : null;
  const unused = numbered("Unused", own?.unused ?? null);
  const isCut = own !== null && own.shown < own.all;
  return {
    all: numbered("All", own?.all ?? null),
    unused: isCut ? `${unused} of ${own.shown} shown` : unused,
  };
}

/** One object of any of the three lists. */
export type Item =
  | { kind: "images"; row: EngineImage }
  | { kind: "volumes"; row: EngineVolume }
  | { kind: "networks"; row: EngineNetwork };

/** The objects of the kind `list` that `engine` gave; `null` when it gave no such list. */
function itemsOf(engine: EngineAnswer, list: ObjectKind): Item[] | null {
  switch (list) {
    case "images":
      return engine.images?.map((row) => ({ kind: "images" as const, row })) ?? null;
    case "volumes":
      return engine.volumes?.map((row) => ({ kind: "volumes" as const, row })) ?? null;
    case "networks":
      return engine.networks?.map((row) => ({ kind: "networks" as const, row })) ?? null;
    default: {
      const unknown: never = list;
      return unknown;
    }
  }
}

const HEX = /^[0-9a-f]{64}$/u;
/** The name of a volume that has no name of its own is 64 hex digits. */
export const volumeName = (name: string) =>
  HEX.test(name) ? `${name.slice(0, 4)}…${name.slice(-6)}` : name;

export const imageName = (tags: string[]) => tags[0] ?? "<none>";

export const idOf = (item: Item) => (item.kind === "volumes" ? item.row.name : item.row.id);

export function nameOf(item: Item): string {
  switch (item.kind) {
    case "images":
      return imageName(item.row.tags);
    case "volumes":
      return volumeName(item.row.name);
    case "networks":
      return item.row.name;
    default: {
      const unknown: never = item;
      return unknown;
    }
  }
}

// Networks have All only: the engine makes its own, and they are never "Unused".
const isUnused = (item: Item) => item.kind !== "networks" && item.row.containers.length === 0;

function holds(item: Item, wanted: string): boolean {
  const names = item.kind === "images" ? item.row.tags : [item.row.name];
  return names.some((name) => name.toLowerCase().includes(wanted));
}

export type Chip = { key: string; text: string };

export type Cell = {
  key: string;
  text: string;
  chips: Chip[];
  /** `kept`: a narrow list shows this cell beside the name. */
  classes: string;
};

export type ObjectRow = {
  key: string;
  id: string;
  kind: ObjectKind;
  name: string;
  title: string;
  tone: "" | "muted";
  cells: Cell[];
};

const cell = (key: string, text: string, classes = "", chips: Chip[] = []): Cell => ({
  key,
  text,
  classes,
  chips,
});

export const containerName = ({ id, name }: UsingContainer) => name ?? id.slice(0, 12);

function usedCell(users: UsingContainer[], otherwise: string): Cell {
  const chips = users.map((user) => ({ key: user.id, text: containerName(user) }));
  return cell("used", chips.length === 0 ? otherwise : "", "", chips);
}

/** "3d ago", from a time of the engine in seconds. */
export function sinceText(seconds: number | null, now: number): string {
  if (seconds === null) return DASH;
  const age = ageText(new Date(seconds * 1000).toISOString(), now);
  return age === "Now" ? "Now" : `${age} ago`;
}

function baseText({ images }: EngineImage): string {
  const count = images?.length ?? 0;
  if (count === 0) return "Unused";
  return `Base of ${count} ${count === 1 ? "image" : "images"}`;
}

function imageRow(image: EngineImage, now: number) {
  const more = image.tags.length - 1;
  return {
    title: [...image.tags, image.created === null ? "" : fullTime(image.created * 1000)]
      .filter((line) => line !== "")
      .join("\n"),
    cells: [
      cell("size", sizeText(image.size), "right kept"),
      cell("built", sinceText(image.created, now)),
      usedCell(image.containers, baseText(image)),
    ],
    name: more > 0 ? `${imageName(image.tags)} +${more}` : imageName(image.tags),
  };
}

/** Where a measured size is kept. */
export const sizeKey = (daemon: string | null, engine: string, name: string) =>
  `${daemon ?? ""}/${engine}/${name}`;

function volumeRow(volume: EngineVolume, size: number | null) {
  return {
    title: volume.name,
    name: volumeName(volume.name),
    cells: [
      cell("driver", volume.driver),
      usedCell(volume.containers, "Unused"),
      cell("size", sizeText(size), "right kept"),
    ],
  };
}

function networkRow(network: EngineNetwork) {
  return {
    title: network.name,
    name: network.name,
    cells: [
      cell("driver", network.driver ?? DASH),
      cell("subnet", network.subnets.join(", ") || DASH),
      cell("containers", String(network.containers.length), "right kept"),
    ],
  };
}

/** What the page knows beside the reply. */
export type Listing = {
  list: ObjectKind;
  unused: boolean;
  query: string;
  groups: Group[];
  /** The measured sizes, by `sizeKey`. */
  sizes: Record<string, number>;
  now: number;
};

function drawn(item: Item, size: number | null, now: number) {
  switch (item.kind) {
    case "images":
      return imageRow(item.row, now);
    case "volumes":
      return volumeRow(item.row, size);
    case "networks":
      return networkRow(item.row);
    default: {
      const unknown: never = item;
      return unknown;
    }
  }
}

/** The list of one engine under its host, or why there is none. */
export type Section = {
  key: string;
  group: Group | null;
  daemonName: string;
  daemon: string | null;
  /** The ID of the engine; `null` for a host with no engine here. */
  engine: string | null;
  /** "Docker Linux", or "" for a host with no engine here. */
  title: string;
  reason: string;
  engineText: string;
  rows: ObjectRow[];
};

const NO_MATCH: Record<ObjectKind, string> = {
  images: "No image matches.",
  volumes: "No volume matches.",
  networks: "No network matches.",
};

function emptyText(listing: Listing): string {
  if (listing.query.trim() !== "") return NO_MATCH[listing.list];
  return listing.unused ? `No unused ${listing.list}.` : `No ${listing.list}.`;
}

/** The line under an engine: why it has no rows, or what the reply leaves out. */
function reasonOf(engine: EngineAnswer, items: Item[] | null, shown: number, listing: Listing) {
  if (engine.state !== "ready") return stateText(engine);
  if (items === null) return "Update Ralphy on this computer.";
  if (shown === 0) return emptyText(listing);
  return engine.more > 0 ? `${engine.more} more ${listing.list} are not shown.` : "";
}

function shownBy({ unused, query, list }: Listing) {
  const wanted = query.trim().toLowerCase();
  const onlyUnused = unused && list !== "networks";
  return (item: Item) => (!onlyUnused || isUnused(item)) && (wanted === "" || holds(item, wanted));
}

// An engine gives its volumes and networks in no order, and another one at each read.
const inOrder = (rows: ObjectRow[], list: ObjectKind) =>
  list === "images" ? rows : rows.toSorted((a, b) => a.name.localeCompare(b.name));

function sectionOf(
  host: { group: Group | null; daemon: string | null },
  engine: EngineAnswer,
  key: string,
  listing: Listing,
): Section {
  const items = itemsOf(engine, listing.list);
  const shown = (items ?? []).filter(shownBy(listing));
  const rows = shown.map((item) => {
    const id = idOf(item);
    const size = listing.sizes[sizeKey(host.daemon, engine.id ?? "", id)] ?? null;
    return {
      key: `${key}/${id}`,
      id,
      kind: item.kind,
      tone: isUnused(item) ? ("muted" as const) : ("" as const),
      ...drawn(item, size, listing.now),
    };
  });
  const { name, system } = KINDS[engine.kind];
  return {
    key,
    group: host.group,
    daemonName: daemonNameOf(host.group),
    daemon: host.daemon,
    engine: engine.id,
    title: `${name} ${system}`,
    reason: reasonOf(engine, items, rows.length, listing),
    engineText: engine.engine_text ?? "",
    rows: inOrder(rows, listing.list),
  };
}

function hostSections({ row, group }: Placed, all: Placed[], listing: Listing): Section[] {
  const host = { group, daemon: row.daemon };
  const key = hostKey(row);
  const keys = engineKeys(key, row.engines);
  const sections = row.engines.map((engine, n) => sectionOf(host, engine, keys[n] ?? key, listing));
  const rows = all.map((one) => one.row);
  const note = hasNoEngine(row, rows) ? "No container engine was found." : noteOf(row);
  if (note === "") return sections;
  const empty = { engine: null, title: "", reason: note, engineText: "", rows: [] };
  return [{ key, ...host, daemonName: daemonNameOf(group), ...empty }, ...sections];
}

/** The hosts of the reply in the order of the sidebar, one section for each engine. */
export function sectionsOf(daemons: DaemonContainers[], listing: Listing): Section[] {
  const all = placed(daemons, listing.groups);
  return all.flatMap((host) => hostSections(host, all, listing));
}

/** How many objects of the kind `list` there are, and how many of them are unused. */
export function tallyOf(daemons: DaemonContainers[], list: ObjectKind): Tally {
  const read = daemons
    .flatMap((row) => row.engines)
    .flatMap((engine) => {
      const items = itemsOf(engine, list);
      return items === null ? [] : [{ items, more: engine.more }];
    });
  const items = read.flatMap((one) => one.items);
  const all = read.reduce((sum, { more }) => sum + more, items.length);
  return { list, all, shown: items.length, unused: items.filter((item) => isUnused(item)).length };
}

const HEADS: Record<ObjectKind, [string, string][]> = {
  images: [
    ["Image", "kept"],
    ["Size", "right kept"],
    ["Built", ""],
    ["Used by", ""],
  ],
  volumes: [
    ["Volume", "kept"],
    ["Driver", ""],
    ["Used by", ""],
    ["Size", "right kept"],
  ],
  networks: [
    ["Network", "kept"],
    ["Driver", ""],
    ["Subnet", ""],
    ["Containers", "right kept"],
  ],
};

export const headsOf = (list: ObjectKind) =>
  HEADS[list].map(([text, classes]) => ({ text, classes }));
