/* What the removal dialog of the Containers tab writes and sends, from the plan of the daemon
   (ADR-0105 D16). Pure: no Alpine and no page. */
import type {
  KeptItem,
  KeptWhy,
  LeftItem,
  RemovalItem,
  RemovalReply,
  ReportedItem,
} from "./wb-containers-removal-wire.d.ts";
import { sizeText } from "./wb-containers-facts.ts";
import { isUnnamed } from "./wb-containers-objects-groups.ts";
import { sinceText, volumeName } from "./wb-containers-objects-view.ts";

export type TargetKind = "container" | "containers" | "project" | "image" | "volumes" | "networks";

export const COMPOSE_MAKES = "Compose makes it again when the project starts.";

/** What a removal is of, with the names of where it is. */
export type RemovalTarget = {
  kind: TargetKind;
  /** `null` for this daemon when it has no identity. */
  daemon: string | null;
  engine: string;
  /** The ID of the container or of the image, or the name of the project. The IDs of the
   * containers or of the networks, or the names of the volumes, with a `,` between them. */
  id: string;
  name: string;
  /** The host and the engine. */
  place: string;
  /** The measured sizes of the volumes, by name. */
  sizes?: Record<string, number>;
  /** What the operator must know first, in place of the usual line. */
  lead?: string;
};

/** What the operator ticked or unticked, by `keyOfItem`. */
export type Ticks = Record<string, boolean>;

/** `classes`: a row that stays, whatever the operator ticks, looks like none that is free. */
export type Row = {
  key: string;
  /** What many rows of its kind are called in one line, or "" for a row that has its own. */
  many: string;
  name: string;
  label: string;
  /** It is a volume with a name, which has a choice. */
  named: boolean;
  note: string;
  ticked: boolean;
  locked: boolean;
  classes: string;
};

export const keyOfItem = ({ kind, id }: ReportedItem) => `${kind} ${id}`;

export const keyOfTarget = ({ kind, daemon, engine, id }: RemovalTarget) =>
  `${kind} ${daemon ?? ""} ${engine} ${id}`;

// A peer can be newer than this page, so a kind or a reason can be one that it does not know.
const KIND_NAMES: Partial<Record<string, string>> = {
  container: "Container",
  network: "Network",
  volume: "Volume",
  image: "Image",
} satisfies Record<RemovalItem["kind"], string>;
const isKnown = ({ kind }: ReportedItem) => KIND_NAMES[kind] !== undefined;

/** The thing that the operator asked to remove: it always goes when it can. */
function isOwn({ kind, id }: RemovalTarget, item: RemovalItem): boolean {
  switch (kind) {
    case "container":
      return item.kind === "container" && item.id === id;
    case "containers":
      return item.kind === "container" && id.split(",").includes(item.id);
    case "project":
      return item.kind === "container";
    case "image":
      return item.kind === "image" && item.id === id;
    case "volumes":
      return item.kind === "volume";
    case "networks":
      return item.kind === "network";
    default: {
      const unknown: never = kind;
      return unknown;
    }
  }
}

/** A volume that somebody made, or may have made: it is in the box of the named volumes. */
const keepsData = (item: RemovalItem) =>
  item.kind === "volume" &&
  item.goes_with === undefined &&
  !item.selected &&
  (item.offered || !isUnnamed(item.name));

export type Asked = {
  target: RemovalTarget;
  items: RemovalItem[];
  ticks: Ticks;
  now: number;
};

/** Whether `item` is in the red box. A volume that is the target is there, if it goes. */
const isInBox = (item: RemovalItem, { target }: Asked) =>
  target.kind === "volumes" ? item.offered : keepsData(item);

/** Whether the engine takes `item` along with a ticked one. */
function goesAlong(item: RemovalItem, asked: Asked): boolean {
  if (item.goes_with === undefined) return false;
  const taker = asked.items.find((one) => one.id === item.goes_with && one !== item);
  return taker !== undefined && isTicked(taker, asked);
}

function isTicked(item: RemovalItem, asked: Asked): boolean {
  if (!isKnown(item)) return false;
  if (item.goes_with !== undefined) return goesAlong(item, asked);
  if (!item.offered) return false;
  return isOwn(asked.target, item) || (asked.ticks[keyOfItem(item)] ?? item.selected);
}

/** The first three names, and how many more there are. */
export const some = (names: string[]) =>
  names.length > 3
    ? `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`
    : names.join(", ");

function imageNames({ tags = [], id }: RemovalItem, join: (names: string[]) => string): string {
  return tags.length > 0 ? join(tags) : `<none> ${id.slice(0, 12)}`;
}

const everyName = (names: string[]) => names.join(", ");

const shownName = (item: RemovalItem) =>
  item.kind === "image" ? imageNames(item, everyName) : volumeName(item.name);

const labelOf = (item: RemovalItem) => `${KIND_NAMES[item.kind] ?? "Object"} ${shownName(item)}`;

const WHY: Partial<Record<string, (by: string) => string>> = {
  "used-by": (by) => `used by ${by}`,
  "built-on": (by) => `other images are built on it: ${by}`,
  "needed-by": (by) => `${by} needs it`,
  "pod-infra": () => "part of a pod",
  "built-in": () => "every engine has it",
  "goes-with-container": () => "goes with the container",
  "goes-with-image": () => "goes with the image",
  "volumes-unknown": () => "its volumes are not known",
  "odd-name": () => "its name cannot be removed here",
  "other-names": () => "it has a name in another repository",
  "not-confirmed": () => "something that goes with it was not ticked",
  "not-part": () => "it is not part of this",
  changed: () => "it changed",
  refused: () => "the engine refused it",
  "not-read": (by) => `${by === "" ? "the engine" : `container ${by}`} could not be read`,
  "history-not-read": () => "some images could not be read",
  "no-program": () => "the program of the engine is missing",
  "no-time": () => "there was not enough time",
  stopping: () => "Ralphy is stopping",
  cancelled: () => "you stopped the removal",
} satisfies Record<KeptWhy, (by: string) => string>;

const whyText = (why: KeptWhy, usedBy: string[] | undefined) =>
  WHY[why]?.(some(usedBy ?? [])) ?? "the reason is not known";

/** Why a row has no choice, or what takes it along. */
function reasonOf(item: RemovalItem): string {
  if (!isKnown(item)) return "this page cannot remove it";
  if (item.why === undefined) return "";
  const why = whyText(item.why, item.used_by);
  return item.goes_with === undefined ? `Stays: ${why}` : why;
}

/** What the operator must know of a volume with no name. */
function unnamedText(item: RemovalItem, ticked: boolean, isTarget: boolean): string {
  if (item.kind !== "volume" || !isUnnamed(item.name)) return "";
  // The red box says that its data is lost.
  if (isTarget) return "No name.";
  if (keepsData(item)) return "No name. Who made it is not known.";
  return ticked ? "No name. Its data is lost." : "No name.";
}

/** The size and the age of a volume that is the target: what helps to decide. */
function volumeFacts({ id, created }: RemovalItem, { target, now }: Asked): string[] {
  if (target.kind !== "volumes") return [];
  const made = created === undefined ? Number.NaN : Date.parse(created);
  const size = target.sizes?.[id];
  return [
    size === undefined ? "" : sizeText(size),
    Number.isNaN(made) ? "" : sinceText(made / 1000, now),
  ];
}

function noteOf(item: RemovalItem, asked: Asked, ticked: boolean): string {
  const isTarget = isOwn(asked.target, item);
  const free = item.kind === "image" && item.offered && !isTarget;
  return [
    item.size === undefined ? "" : sizeText(item.size),
    ...volumeFacts(item, asked),
    reasonOf(item),
    unnamedText(item, ticked, isTarget),
    free ? "no other container uses it" : "",
  ]
    .filter((part) => part !== "")
    .join(" · ");
}

const MANY: Partial<Record<string, string>> = {
  container: "containers",
  network: "networks",
  image: "images",
} satisfies Record<Exclude<RemovalItem["kind"], "volume">, string>;

/** A row that stays, and a volume that may hold data of somebody, have a line of their own. */
function manyOf(item: RemovalItem, { target }: Asked, stays: boolean): string {
  if (stays) return "";
  if (item.kind === "volume") {
    // Nobody knows who made such a volume, and its own row says so.
    const isDoubt = target.kind !== "volumes" && keepsData(item);
    return isUnnamed(item.name) && !isDoubt ? "volumes with no name" : "";
  }
  return MANY[item.kind] ?? "";
}

function rowOf(item: RemovalItem, asked: Asked): Row {
  const ticked = isTicked(item, asked);
  const locked = !item.offered || !isKnown(item) || isOwn(asked.target, item);
  return {
    key: keyOfItem(item),
    many: manyOf(item, asked, locked && !ticked),
    name: shownName(item),
    label: labelOf(item),
    named: item.kind === "volume" && !isUnnamed(item.name) && !locked,
    note: noteOf(item, asked, ticked),
    ticked,
    locked,
    classes: locked && !ticked ? "stays" : "",
  };
}

/** The rows of the dialog: those of the volumes that hold data are in their own box. */
export function rowsOf(asked: Asked): { plain: Row[]; data: Row[] } {
  const rows = (data: boolean) =>
    asked.items.filter((item) => isInBox(item, asked) === data).map((item) => rowOf(item, asked));
  return { plain: rows(false), data: rows(true) };
}

const counted = (count: number, one: string) => `${count} ${count === 1 ? one : `${one}s`}`;

/** "container api, 1 anonymous volume", from what is ticked. A long list is a number, so that
 * this line stays in view. */
function goingText(going: RemovalItem[], target: RemovalTarget): string {
  if (target.kind === "volumes" || target.kind === "networks") {
    const one = target.kind === "volumes" ? "volume" : "network";
    const [only, ...others] = going.map((item) => shownName(item));
    return others.length === 0 ? `${one} ${only ?? ""}` : counted(going.length, one);
  }
  const of = (kind: RemovalItem["kind"]) => going.filter((item) => item.kind === kind);
  const numbered = (items: RemovalItem[], one: string) =>
    items.length === 0 ? "" : counted(items.length, one);
  const volumes = of("volume");
  const named = volumes.filter((item) => keepsData(item)).map((item) => volumeName(item.name));
  const [first, ...containers] = of("container");
  const images = of("image").map((item) => imageNames(item, some));
  return [
    first === undefined || containers.length > 0
      ? numbered(of("container"), "container")
      : `container ${first.name}`,
    numbered(of("network"), "network"),
    numbered(
      volumes.filter((item) => !keepsData(item)),
      "anonymous volume",
    ),
    named.length === 0 ? "" : `${counted(named.length, "named volume")} (${some(named)})`,
    images.length > 3
      ? counted(images.length, "image")
      : images.map((i) => `image ${i}`).join(", "),
  ]
    .filter((part) => part !== "")
    .join(", ");
}

const goingOf = (asked: Asked) => asked.items.filter((item) => isTicked(item, asked));

/** Whether the plan would remove a thing that this page cannot name. */
const hasUnknown = (asked: Asked) =>
  asked.items.some((item) => !isKnown(item) && (item.selected || goesAlong(item, asked)));

/** Whether there is something to remove: a container that stays keeps the rest too. */
export function canConfirm(asked: Asked): boolean {
  if (hasUnknown(asked)) return false;
  const going = goingOf(asked);
  const { kind } = asked.target;
  return going.length > 0 && (kind === "project" || going.some((i) => isOwn(asked.target, i)));
}

export function summaryText(asked: Asked): string {
  if (!canConfirm(asked)) return "";
  const going = goingOf(asked);
  // With many containers the row of one that stays can be out of view.
  const own = asked.items.filter((item) => isOwn(asked.target, item));
  const stays = own.filter((item) => !going.includes(item)).length;
  const isSeveral = asked.target.kind === "containers" && stays > 0;
  const rest = isSeveral ? ` ${counted(stays, "container")} will stay.` : "";
  return `${goingText(going, asked.target)}.${rest}`;
}

/** Why nothing can be removed, when the page is the reason. */
export const refusalText = (asked: Asked) =>
  hasUnknown(asked) ? "Update Ralphy on this computer to remove this." : "";

/** The items of the verb: each ticked one, an image with its tags and a volume with its time. */
export function verbItems(asked: Asked) {
  return goingOf(asked).map(({ kind, id, tags, created }) => ({
    kind,
    id,
    ...(tags === undefined ? {} : { tags }),
    ...(created === undefined ? {} : { created }),
  }));
}

export const VERBS = {
  container: "engine.container.remove",
  containers: "engine.containers.remove",
  project: "engine.compose.remove",
  image: "engine.image.remove",
  volumes: "engine.volumes.remove",
  networks: "engine.networks.remove",
} as const;

export type KeptLine = { key: string; text: string; engineText: string };

/** What became of a removal that left something, or after which something else was gone. */
export type Outcome = {
  /** What is gone, or "" when that is not certain. */
  gone: string;
  kept: KeptLine[];
  unknown: string[];
  /** The volumes that nobody asked for. */
  lost: string[];
  /** Why more may be gone than that, or "". */
  unchecked: string;
  /** "2 removed, 1 kept". */
  counts: string;
};

/** The label of `item` in the plan, or its ID. */
function nameIn(items: RemovalItem[], item: ReportedItem): string {
  const planned = items.find((one) => keyOfItem(one) === keyOfItem(item));
  return planned === undefined ? `${item.kind} ${item.id.slice(0, 12)}` : labelOf(planned);
}

/** `said` of an item, with what the removal did to it. */
function withDone(said: string, { stopped, tags_gone: tags }: LeftItem): string {
  return [
    said,
    stopped === true ? "It is stopped now." : "",
    tags === undefined || tags.length === 0 ? "" : `Tags removed: ${tags.join(", ")}.`,
  ]
    .filter((part) => part !== "")
    .join(" ");
}

function keptLine(items: RemovalItem[], item: KeptItem): KeptLine {
  const said = `${nameIn(items, item)} was kept: ${whyText(item.why, item.used_by)}.`;
  return {
    key: keyOfItem(item),
    text: withDone(said, item),
    engineText: item.engine_text ?? "",
  };
}

/** "Nothing was removed." only when that is certain. */
function goneText(items: RemovalItem[], reply: RemovalReply) {
  const { removed = [], kept = [] } = reply;
  if (removed.length > 0) return `Removed: ${removed.map((i) => nameIn(items, i)).join(", ")}.`;
  const isSure = !hasMore(reply) && kept.every(({ tags_gone: tags = [] }) => tags.length === 0);
  return isSure ? "Nothing was removed." : "";
}

/** Whether more is gone, or may be, than what the operator confirmed. */
const hasMore = ({ unknown = [], gone_too: lost = [], alike_unchecked }: RemovalReply) =>
  unknown.length > 0 || lost.length > 0 || alike_unchecked === true;

const countsText = ({ removed = [], kept = [], unknown = [] }: RemovalReply) =>
  [
    removed.length > 0 ? `${removed.length} removed` : "",
    kept.length > 0 ? `${kept.length} kept` : "",
    unknown.length > 0 ? `${unknown.length} may be gone` : "",
  ]
    .filter((part) => part !== "")
    .join(", ");

const UNCHECKED = "Could not check the volumes with a similar name.";

/** `null` when every confirmed item is gone, and nothing else is. */
export function outcomeOf(items: RemovalItem[], reply: RemovalReply): Outcome | null {
  const { kept = [], unknown = [], gone_too: lost = [] } = reply;
  if (kept.length === 0 && !hasMore(reply)) return null;
  return {
    gone: goneText(items, reply),
    kept: kept.map((item) => keptLine(items, item)),
    unknown: unknown.map((item) => withDone(`${nameIn(items, item)} may be gone.`, item)),
    lost: lost.map((name) => `Volume ${volumeName(name)} is gone too.`),
    unchecked: reply.alike_unchecked === true ? UNCHECKED : "",
    counts: countsText(reply),
  };
}

/** The toast for a removal whose dialog was closed. `cause` is why it was not done. */
export function endText(name: string, cause: string | null, outcome: Outcome | null): string {
  if (cause !== null) return `${name}: ${cause}`;
  if (outcome === null) return `Removed ${name}.`;
  const more = outcome.unchecked === "" ? outcome.lost : [...outcome.lost, outcome.unchecked];
  return [`${name}: ${outcome.counts}.`, ...more].join(" ");
}
