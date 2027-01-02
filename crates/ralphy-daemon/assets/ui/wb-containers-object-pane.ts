/* What the pane of an image, a volume or a network writes (ADR-0105 D9, D17). Pure: no
   Alpine and no page. */
import { joined, sizeText, MASK, word } from "./wb-containers-facts.ts";
import { containerName, imageName, volumeName } from "./wb-containers-objects-view.ts";
import { stateText } from "./wb-containers-view.ts";
import type {
  ContainerPort,
  ImageDetail,
  NetworkDetail,
  ObjectDetailReply,
  ObjectKind,
  ObjectLabel,
  ProjectFile,
  UsingContainer,
  VolumeDetail,
} from "./wb-containers-wire.d.ts";
import { DASH } from "./wb-machine-reason.ts";
import { fullTime } from "./wb-time.ts";

export type PaneCell = { key: number; text: string; dot: string };
export type PaneCard = {
  key: string;
  name: string;
  dot: string;
  fields: { label: string; text: string }[];
};
export type PaneTable = {
  title: string;
  head: string[];
  rows: { key: string; cells: PaneCell[] }[];
  /** The rows again, for a narrow page; empty for a table that stays a table there. */
  cards: PaneCard[];
};
export type PaneFact = { label: string; text: string; file: ProjectFile | null };

export type ObjectPane = {
  icon: string;
  name: string;
  badges: string[];
  /** After the host and the engine. */
  place: string[];
  used: string;
  dockerfile: ProjectFile | null;
  facts: PaneFact[];
  layers: { key: number; size: string; text: string }[];
  tables: PaneTable[];
  truncated: boolean;
};

const WORDS: Record<ObjectKind, { one: string; icon: string }> = {
  images: { one: "image", icon: "bi-layers" },
  volumes: { one: "volume", icon: "bi-hdd" },
  networks: { one: "network", icon: "bi-diagram-3" },
};

export const iconOf = (kind: ObjectKind) => WORDS[kind].icon;

export const readingText = (kind: ObjectKind) => `Reading the ${WORDS[kind].one}…`;
export const unreadText = (kind: ObjectKind) => `Could not read this ${WORDS[kind].one}.`;

/** What the pane says instead of an object, or "". */
export function objectNotice(reply: ObjectDetailReply, kind: ObjectKind): string {
  switch (reply.state) {
    case "ready":
      return "";
    case "no-object":
      return `This ${WORDS[kind].one} was removed.`;
    case "no-engine":
      return "This engine is no longer here.";
    case "off":
      return "The containers view is off.";
    case "not-read":
      return stateText(reply.failure);
    default: {
      const unknown: never = reply;
      return String(unknown);
    }
  }
}

const day = (seconds: number | null) => (seconds === null ? "" : fullTime(seconds * 1000));

const UNUSED_VOLUME = "No container uses it. The engine does not say which one did.";

const usedText = (count: number, otherwise = "") =>
  count === 0 ? otherwise : `Used by ${count} ${count === 1 ? "container" : "containers"}`;

const fact = (label: string, text: string, file: ProjectFile | null = null): PaneFact => ({
  label,
  text,
  file,
});

/** A table with one row for each of `rows`: its key and the text of each column. */
function table(title: string, head: string[], rows: [string, string[], string?][]): PaneTable {
  return {
    title,
    head,
    rows: rows.map(([key, texts, dot = ""]) => ({
      key,
      cells: texts.map((text, at) => ({ key: at, text, dot: at === 0 ? dot : "" })),
    })),
    cards: [],
  };
}

/** `made` with each row also as a card: the first column is its name. */
function carded(made: PaneTable): PaneTable {
  const cards = made.rows.map(({ key, cells: [first, ...rest] }) => ({
    key,
    name: first?.text ?? "",
    dot: first?.dot ?? "",
    fields: rest.map(({ text }, at) => ({ label: made.head[at + 1] ?? "", text })),
  }));
  return { ...made, cards };
}

const dotOf = ({ state }: { state: UsingContainer["state"] }) =>
  state === "running" ? "running" : "idle";

const labelsTable = (title: string, labels: ObjectLabel[]) =>
  table(
    title,
    ["Name", "Value"],
    labels.map(({ key }) => [key, [key, MASK]]),
  );

const declared = (file: ProjectFile | null, nameOf: (repo: string) => string) =>
  file === null ? [] : [fact("Declared in", `${nameOf(file.repo)} · ${file.path}`, file)];

/** What a reply of a ready object adds to it. */
type Files = {
  compose: ProjectFile | null;
  dockerfile: ProjectFile | null;
  nameOf: (repo: string) => string;
};

function usersTable(users: UsingContainer[]): PaneTable {
  return table(
    "Used by",
    ["Container", "State", "Status"],
    users.map((user) => [
      user.id,
      [containerName(user), word(user.state), user.status ?? DASH],
      dotOf(user),
    ]),
  );
}

function basedTable({ images }: ImageDetail): PaneTable {
  const rows = (images ?? []).map(({ id, name }): [string, string[]] => [
    id,
    [name ?? id.slice(0, 12)],
  ]);
  return table("Images built on this one", ["Image"], rows);
}

function imagePane(image: ImageDetail, files: Files): ObjectPane {
  return {
    icon: WORDS.images.icon,
    name: imageName(image.tags),
    badges: [
      image.size === null ? "" : sizeText(image.size),
      `${image.layers.length} ${image.layers.length === 1 ? "layer" : "layers"}`,
    ],
    place: [
      image.compose?.project ?? "",
      `sha256:${image.id.slice(0, 12)}`,
      image.created === null ? "" : `built ${day(image.created)}`,
    ],
    used: usedText(image.containers.length),
    dockerfile: files.dockerfile,
    facts: declared(files.compose, files.nameOf),
    layers: image.layers.map(({ text, size }, key) => ({ key, text, size: sizeText(size) })),
    tables: [usersTable(image.containers), basedTable(image), labelsTable("Labels", image.labels)],
    truncated: image.truncated,
  };
}

function volumePane(volume: VolumeDetail, size: number | null, files: Files): ObjectPane {
  const mounted = table(
    "Mounted by",
    ["Container", "Path in the container", "Mode"],
    volume.containers.map((one) => [
      `${one.id} ${one.destination ?? ""}`,
      [containerName(one), one.destination ?? DASH, one.read_only ? "ro" : "rw"],
      dotOf(one),
    ]),
  );
  return {
    icon: WORDS.volumes.icon,
    name: volumeName(volume.name),
    badges: [size === null ? "" : sizeText(size), volume.driver],
    place: [
      volume.compose?.project ?? "",
      volume.created === null ? "" : `created ${day(volume.created)}`,
    ],
    used: usedText(new Set(volume.containers.map((one) => one.id)).size, UNUSED_VOLUME),
    dockerfile: null,
    facts: [
      ...(volume.mount_point === null ? [] : [fact("Mount point", volume.mount_point)]),
      ...declared(files.compose, files.nameOf),
      fact("Scope", volume.scope ?? DASH),
    ],
    layers: [],
    tables: [mounted, labelsTable("Labels", volume.labels), labelsTable("Options", volume.options)],
    truncated: volume.truncated,
  };
}

/** `:8080→80` for each published port once, or a dash. */
function publishedText(ports: ContainerPort[]): string {
  const published = ports.flatMap((port) =>
    port.public === null ? [] : [`:${port.public}→${port.private}`],
  );
  return [...new Set(published)].join(", ") || DASH;
}

function networkPane(network: NetworkDetail, files: Files): ObjectPane {
  const members = table(
    "Containers on this network",
    ["Container", "IP", "Aliases", "Published"],
    network.containers.map((one) => [
      one.id,
      [
        one.name ?? one.id.slice(0, 12),
        one.address ?? DASH,
        one.aliases.join(", ") || DASH,
        publishedText(one.ports),
      ],
      dotOf(one),
    ]),
  );
  return {
    icon: WORDS.networks.icon,
    name: network.name,
    badges: [network.driver ?? ""],
    place: [
      network.compose?.project ?? "",
      network.subnets.join(", "),
      network.gateway === null ? "" : `gateway ${network.gateway}`,
    ],
    used: usedText(network.containers.length, "No container uses it."),
    dockerfile: null,
    facts: [
      fact("Internal", network.internal ? "yes · no outside network" : "no"),
      fact("IPv6", network.ipv6 ? "on" : "off"),
      ...declared(files.compose, files.nameOf),
    ],
    layers: [],
    tables: [carded(members), labelsTable("Labels", network.labels)],
    truncated: network.truncated,
  };
}

/** The pane of the object of a ready `reply`, or `null`; `size` is that of a measured volume. */
export function paneOf(
  reply: ObjectDetailReply | null,
  size: number | null,
  nameOf: (repo: string) => string,
): ObjectPane | null {
  if (reply?.state !== "ready") return null;
  const compose = reply.compose_file ?? null;
  const files = { compose, dockerfile: reply.dockerfile ?? null, nameOf };
  const { image, volume, network } = reply;
  let pane: ObjectPane | null = null;
  if (image) pane = imagePane(image, files);
  if (volume) pane = volumePane(volume, size, files);
  if (network) pane = networkPane(network, files);
  if (pane === null) return null;
  return {
    ...pane,
    badges: pane.badges.filter((badge) => badge !== ""),
    place: [joined(...pane.place)],
    tables: pane.tables.filter((one) => one.rows.length > 0),
  };
}
