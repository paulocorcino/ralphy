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
import { volumeName } from "./wb-containers-objects-view.ts";
import { memorySize } from "./wb-machine-load.ts";

export type TargetKind = "container" | "project" | "image";

/** What a removal is of, with the names of where it is. */
export type RemovalTarget = {
  kind: TargetKind;
  /** `null` for this daemon when it has no identity. */
  daemon: string | null;
  engine: string;
  /** The ID of the container or of the image, or the name of the project. */
  id: string;
  name: string;
  /** The host and the engine. */
  place: string;
};

/** What the operator ticked or unticked, by `keyOfItem`. */
export type Ticks = Record<string, boolean>;

export type Row = { key: string; label: string; note: string; ticked: boolean; locked: boolean };

export const keyOfItem = ({ kind, id }: ReportedItem) => `${kind} ${id}`;

export const keyOfTarget = ({ kind, daemon, engine, id }: RemovalTarget) =>
  `${kind} ${daemon ?? ""} ${engine} ${id}`;

const HEX = /^[0-9a-f]{64}$/u;

/** The thing that the operator asked to remove: it always goes when it can. */
function isOwn({ kind, id }: RemovalTarget, item: RemovalItem): boolean {
  switch (kind) {
    case "container":
      return item.kind === "container" && item.id === id;
    case "project":
      return item.kind === "container";
    case "image":
      return item.kind === "image" && item.id === id;
    default: {
      const unknown: never = kind;
      return unknown;
    }
  }
}

/** A volume that somebody made, or may have made: its data may matter. */
const keepsData = (item: RemovalItem) =>
  item.kind === "volume" &&
  item.goes_with === undefined &&
  !item.selected &&
  (item.offered || !HEX.test(item.name));

type Asked = { target: RemovalTarget; items: RemovalItem[]; ticks: Ticks };

function isTicked(item: RemovalItem, asked: Asked): boolean {
  if (item.goes_with !== undefined) {
    // What the engine takes with another item goes when that one goes.
    const taker = asked.items.find((one) => one.id === item.goes_with && one !== item);
    return taker !== undefined && isTicked(taker, asked);
  }
  if (!item.offered) return false;
  return isOwn(asked.target, item) || (asked.ticks[keyOfItem(item)] ?? item.selected);
}

const imageNames = ({ tags, id }: RemovalItem) =>
  tags !== undefined && tags.length > 0 ? tags.join(", ") : `<none> ${id.slice(0, 12)}`;

function labelOf(item: RemovalItem): string {
  switch (item.kind) {
    case "container":
      return `Container ${item.name}`;
    case "network":
      return `Network ${item.name}`;
    case "volume":
      return `Volume ${volumeName(item.name)}`;
    case "image":
      return `Image ${imageNames(item)}`;
    default: {
      const unknown: never = item.kind;
      return unknown;
    }
  }
}

const some = (names: string[]) => (names.length > 3 ? `${names.length} objects` : names.join(", "));

const WHY: Record<KeptWhy, (by: string) => string> = {
  "used-by": (by) => `used by ${by}`,
  "built-on": (by) => `other images are built on it: ${by}`,
  "named-alike": (by) => `${by} has a similar name`,
  "needed-by": (by) => `${by} needs it`,
  "pod-infra": () => "part of a pod",
  "goes-with-container": () => "goes with the container",
  "goes-with-image": () => "goes with the image",
  "volumes-unknown": () => "its volumes are not known",
  "odd-name": () => "its name cannot be removed here",
  "other-names": () => "it has a name in another repository",
  "not-confirmed": () => "something that goes with it was not ticked",
  "not-part": () => "it is not part of this",
  changed: () => "it changed",
  refused: () => "the engine refused it",
  "not-read": () => "the engine could not be read",
  "no-program": () => "the program of the engine is missing",
  "no-time": () => "there was not enough time",
  stopping: () => "Ralphy is stopping",
};

const whyText = (why: KeptWhy, usedBy: string[] | undefined) => WHY[why](some(usedBy ?? []));

function noteOf(item: RemovalItem, target: RemovalTarget): string {
  const free = item.kind === "image" && item.offered && !isOwn(target, item);
  return [
    item.size === undefined ? "" : memorySize(item.size),
    item.why === undefined ? "" : whyText(item.why, item.used_by),
    free ? "no other container uses it" : "",
  ]
    .filter((part) => part !== "")
    .join(" · ");
}

function rowOf(item: RemovalItem, asked: Asked): Row {
  return {
    key: keyOfItem(item),
    label: labelOf(item),
    note: noteOf(item, asked.target),
    ticked: isTicked(item, asked),
    locked: !item.offered || isOwn(asked.target, item),
  };
}

/** The rows of the dialog: those of the named volumes are apart. */
export function rowsOf(asked: Asked): { plain: Row[]; data: Row[] } {
  const rows = (data: boolean) =>
    asked.items.filter((item) => keepsData(item) === data).map((item) => rowOf(item, asked));
  return { plain: rows(false), data: rows(true) };
}

const counted = (count: number, one: string) => `${count} ${count === 1 ? one : `${one}s`}`;

/** "container api, 1 anonymous volume", from what is ticked. */
function goingText(going: RemovalItem[]): string {
  const of = (kind: RemovalItem["kind"]) => going.filter((item) => item.kind === kind);
  const containers = of("container");
  const [first] = containers;
  const volumes = of("volume");
  const unnamed = volumes.filter((item) => !keepsData(item));
  const networks = of("network");
  return [
    containers.length === 1 && first !== undefined ? `container ${first.name}` : "",
    containers.length > 1 ? counted(containers.length, "container") : "",
    networks.length > 0 ? counted(networks.length, "network") : "",
    unnamed.length > 0 ? counted(unnamed.length, "anonymous volume") : "",
    ...volumes.filter((item) => keepsData(item)).map((item) => `volume ${item.name}`),
    ...of("image").map((item) => `image ${imageNames(item)}`),
  ]
    .filter((part) => part !== "")
    .join(", ");
}

const goingOf = (asked: Asked) => asked.items.filter((item) => isTicked(item, asked));

/** Whether there is something to remove: a container that stays keeps the rest too. */
export function canConfirm(asked: Asked): boolean {
  const going = goingOf(asked);
  const { kind } = asked.target;
  return going.length > 0 && (kind === "project" || going.some((i) => isOwn(asked.target, i)));
}

export function summaryText(asked: Asked): string {
  return canConfirm(asked) ? `${goingText(goingOf(asked))}.` : "";
}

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
  project: "engine.compose.remove",
  image: "engine.image.remove",
} as const;

export type KeptLine = { key: string; text: string; engineText: string };

/** What became of a removal that left something. */
export type Outcome = { gone: string; kept: KeptLine[]; unknown: string[] };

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

/** `null` when every confirmed item is gone. */
export function outcomeOf(items: RemovalItem[], reply: RemovalReply): Outcome | null {
  const { removed = [], kept = [], unknown = [] } = reply;
  if (kept.length === 0 && unknown.length === 0) return null;
  const gone = removed.map((item) => nameIn(items, item)).join(", ");
  return {
    gone: gone === "" ? "Nothing was removed." : `Removed: ${gone}.`,
    kept: kept.map((item) => keptLine(items, item)),
    unknown: unknown.map((item) => withDone(`${nameIn(items, item)} may be gone.`, item)),
  };
}

/** The one line for a removal whose dialog was closed. */
export function endText(name: string, outcome: Outcome | null): string {
  if (outcome === null) return `Removed ${name}.`;
  const [first] = outcome.kept;
  return first?.text ?? outcome.unknown[0] ?? outcome.gone;
}
