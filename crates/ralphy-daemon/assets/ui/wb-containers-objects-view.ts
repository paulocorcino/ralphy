/* The Images, Volumes and Networks lists, built from the replies of the daemon: the
   numbers of the header, the rows of each engine, and what Unused and the filter keep
   (ADR-0105 D9, D21). Pure: no Alpine and no page. */
import { ageText } from "./wb-attention.ts";
import { numberKey } from "./wb-containers-counts.ts";
import type { Numbers } from "./wb-containers-counts.ts";
import { sizeText } from "./wb-containers-facts.ts";
import { goingIn, hasNoEngine, hostKey, placed, tickKey } from "./wb-containers-hosts.ts";
import type { Placed } from "./wb-containers-hosts.ts";
import { sizeKey } from "./wb-containers-sizes.ts";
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
import { groupsOf, isUnnamed, useOf } from "./wb-containers-objects-groups.ts";
import type { RowGroup, Use, UseFilter } from "./wb-containers-objects-groups.ts";
import type { Group } from "./wb-fleet.ts";
import { DASH } from "./wb-machine-reason.ts";
import { fullTime } from "./wb-time.ts";

export type ListName = "containers" | ObjectKind;

/** A segment of the header. */
export type Segment = { list: ListName; label: string };

/** The numbers of the list that shows. A long list is cut, and only the objects that are in
 * the reply can be `inUse` or `unused`, which is `null` when a daemon does not say it. */
export type Tally = {
  list: ObjectKind;
  all: number;
  shown: number;
  inUse: number;
  unused: number | null;
};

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

/** A segment of the filter of the lists of the objects. */
export type UseSegment = { use: UseFilter; label: string };

const USES: [UseFilter, string, "all" | "inUse" | "unused"][] = [
  ["all", "All", "all"],
  ["in-use", "In use", "inUse"],
  ["unused", "Unused", "unused"],
];

/** "All 23", "In use 19" and "Unused 4", with no number before the list was read. */
export function useSegments(tally: Tally | null, list: ListName): UseSegment[] {
  const own = tally?.list === list ? tally : null;
  const cut = own !== null && own.shown < own.all ? ` of ${own.shown} shown` : "";
  return USES.filter(([use]) => list !== "images" || use !== "in-use").map(
    ([use, word, count]) => ({
      use,
      label: numbered(word, own?.[count] ?? null) + (use === "all" ? "" : cut),
    }),
  );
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

export const volumeName = (name: string) =>
  isUnnamed(name) ? `${name.slice(0, 4)}…${name.slice(-6)}` : name;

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

function holds(item: Item, wanted: string): boolean {
  const names = item.kind === "images" ? item.row.tags : [item.row.name];
  return names.some((name) => name.toLowerCase().includes(wanted));
}

export type Chip = { key: string; text: string };

export type Cell = {
  key: string;
  text: string;
  chips: Chip[];
  /** "Unused", or "". */
  badge: string;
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
  /** The compose project, and a driver that is not the usual one. */
  tags: string[];
  use: Use;
  /** In seconds. */
  created: number | null;
  /** A removal takes it now. */
  going: boolean;
  /** The measured size of a volume. */
  size: number | null;
  /** The key of its checkbox, or "" when it has none. */
  tick: string;
  cells: Cell[];
};

const cell = (key: string, text: string, classes = "", chips: Chip[] = []): Cell => ({
  key,
  text,
  classes,
  chips,
  badge: "",
});

export const containerName = ({ id, name }: Pick<UsingContainer, "id" | "name">) =>
  name ?? id.slice(0, 12);

function usedCell(users: UsingContainer[], otherwise: string): Cell {
  const chips = users.map((user) => ({ key: user.id, text: containerName(user) }));
  return cell("used", chips.length === 0 ? otherwise : "", "", chips);
}

/** Who uses a volume or a network, or that a removal takes it. */
function useCell(users: UsingContainer[], { use, going }: Known): Cell {
  if (going) return cell("used", "Removing…");
  return {
    ...usedCell(users, use === "unused" ? "" : DASH),
    badge: use === "unused" ? "Unused" : "",
  };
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
    tags: [],
  };
}

// Every engine makes these when nobody asks for another one.
const USUAL = { volumes: "local", networks: "bridge" };

/** The project and the driver of `row`, when they say something. */
const tagsOf = ({ project, driver }: EngineVolume | EngineNetwork, usual: string) =>
  [project ?? "", driver === usual ? "" : (driver ?? "")].filter((tag) => tag !== "");

function volumeRow(volume: EngineVolume, known: Known) {
  return {
    title: volume.name,
    name: volumeName(volume.name),
    tags: tagsOf(volume, USUAL.volumes),
    cells: [
      cell("created", sinceText(volume.created, known.now)),
      useCell(volume.containers, known),
      cell("size", sizeText(known.size), "right kept"),
    ],
  };
}

function networkRow(network: EngineNetwork, known: Known) {
  return {
    title: network.name,
    name: network.name,
    tags: tagsOf(network, USUAL.networks),
    cells: [
      cell("created", sinceText(network.created ?? null, known.now), "kept"),
      useCell(network.containers, known),
      cell("subnet", network.subnets.join(", ") || DASH),
    ],
  };
}

/** What the page knows beside the reply. */
export type Listing = {
  list: ObjectKind;
  use: UseFilter;
  query: string;
  groups: Group[];
  /** The measured sizes, by `sizeKey`. */
  sizes: Record<string, number>;
  now: number;
};

/** What the page knows of one object beside its row in the reply. */
type Known = { use: Use; size: number | null; going: boolean; now: number };

function drawn(item: Item, known: Known) {
  switch (item.kind) {
    case "images":
      return imageRow(item.row, known.now);
    case "volumes":
      return volumeRow(item.row, known);
    case "networks":
      return networkRow(item.row, known);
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
  /** Whether a removal runs on the engine. */
  removing: boolean;
  /** Every row, in the order of `groups`. */
  rows: ObjectRow[];
  groups: RowGroup[];
};

const NO_MATCH: Record<ObjectKind, string> = {
  images: "No image matches.",
  volumes: "No volume matches.",
  networks: "No network matches.",
};

function emptyText(listing: Listing): string {
  if (listing.query.trim() !== "") return NO_MATCH[listing.list];
  const no = { all: "No", "in-use": "No used", unused: "No unused" }[listing.use];
  return `${no} ${listing.list}.`;
}

/** The line under an engine: why it has no rows, or what the reply leaves out. */
function reasonOf(engine: EngineAnswer, items: Item[] | null, shown: number, listing: Listing) {
  if (engine.state !== "ready") return stateText(engine);
  if (items === null) return "Update Ralphy on this computer.";
  const isUntold = listing.use === "unused" && items.some((item) => useOf(item) === "unknown");
  if (isUntold) return "Update Ralphy on this computer.";
  if (shown === 0) return emptyText(listing);
  return engine.more > 0 ? `${engine.more} more ${listing.list} are not shown.` : "";
}

function shownBy({ use, query }: Listing) {
  const wanted = query.trim().toLowerCase();
  return (item: Item) =>
    (use === "all" || useOf(item) === use) && (wanted === "" || holds(item, wanted));
}

/** The kind of `list` in the words of a removal. */
const ONE = { images: "image", volumes: "volume", networks: "network" } as const;

function sectionOf(
  host: { group: Group | null; daemon: string | null },
  engine: EngineAnswer,
  key: string,
  listing: Listing,
): Section {
  const items = itemsOf(engine, listing.list);
  const shown = (items ?? []).filter(shownBy(listing));
  const { list } = listing;
  const canTick =
    engine.id !== null && list !== "images" && engine.removes?.includes(list) === true;
  const tickOf = (id: string) =>
    list === "images" ? "" : tickKey(list, host.daemon ?? "local", engine.id ?? "", id);
  const leaving = goingIn(engine, ONE[listing.list]);
  const rows = shown.map((item) => {
    const [id, use] = [idOf(item), useOf(item)];
    const made = { name: id, created: item.row.created ?? null };
    const size = listing.sizes[sizeKey(host.daemon, engine.id ?? "", made)] ?? null;
    const going = leaving.has(id);
    return {
      key: `${key}/${id}`,
      id,
      kind: item.kind,
      tone: use === "unused" ? ("muted" as const) : ("" as const),
      use,
      created: item.row.created ?? null,
      going,
      size,
      tick: canTick && use === "unused" && !going ? tickOf(id) : "",
      ...drawn(item, { use, size, going, now: listing.now }),
    };
  });
  const groups = groupsOf(listing.list, key, rows);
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
    removing: engine.removing !== undefined,
    rows: groups.flatMap((group) => group.rows),
    groups,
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
  const empty = {
    engine: null,
    title: "",
    reason: note,
    engineText: "",
    removing: false,
    rows: [],
    groups: [],
  };
  return [{ key, ...host, daemonName: daemonNameOf(group), ...empty }, ...sections];
}

/** The hosts of the reply in the order of the sidebar, one section for each engine. */
export function sectionsOf(daemons: DaemonContainers[], listing: Listing): Section[] {
  const all = placed(daemons, listing.groups);
  return all.flatMap((host) => hostSections(host, all, listing));
}

/** How many objects of the kind `list` there are, in use and unused. */
export function tallyOf(daemons: DaemonContainers[], list: ObjectKind): Tally {
  const read = daemons
    .flatMap((row) => row.engines)
    .flatMap((engine) => {
      const items = itemsOf(engine, list);
      return items === null ? [] : [{ items, more: engine.more }];
    });
  const items = read.flatMap((one) => one.items);
  const all = read.reduce((sum, { more }) => sum + more, items.length);
  const count = (use: Use) => items.filter((item) => useOf(item) === use).length;
  const unused = count("unknown") > 0 ? null : count("unused");
  return { list, all, shown: items.length, inUse: count("in-use"), unused };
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
    ["Created", ""],
    ["Used by", ""],
    ["Size", "right kept"],
  ],
  networks: [
    ["Network", "kept"],
    ["Created", "kept"],
    ["Used by", ""],
    ["Subnet", ""],
  ],
};

export const headsOf = (list: ObjectKind) =>
  HEADS[list].map(([text, classes]) => ({ text, classes }));
