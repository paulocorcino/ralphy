/* The list of the Containers tab, built from the reply of the daemon: hosts,
   engines, compose projects and rows, the filters and the texts of each state
   (ADR-0105 D7). Pure: no Alpine and no page. */
import type {
  ContainerEntry,
  ContainerLoad,
  ContainerPort,
  ContainerState,
  ContainersLoad,
  DaemonContainers,
  EngineAnswer,
  EngineKind,
  EngineReason,
} from "./wb-containers-wire.d.ts";
import {
  elsewhere,
  goingIn,
  hasNoEngine,
  hostKey,
  lastListText,
  placed,
  tickKey,
} from "./wb-containers-hosts.ts";
import type { Elsewhere, Heard, Placed } from "./wb-containers-hosts.ts";
import { offered } from "./wb-containers-actions.ts";
import type { Operation } from "./wb-containers-actions.ts";
import { loadKey } from "./wb-containers-load.ts";
import type { RowLine } from "./wb-containers-sparks.ts";
import { WBFleet } from "./wb-fleet.ts";
import type { Group } from "./wb-fleet.ts";
import { cpuPercent } from "./wb-machine-load.ts";
import type { MeterEntry } from "./wb-machine-load.ts";
import { DASH } from "./wb-machine-reason.ts";
import { decimal, gigabytes, memorySize } from "./wb-number.ts";
import { fullTime } from "./wb-time.ts";

/** Which containers the list shows. */
export type Filter = "running" | "all";

export type RowView = {
  key: string;
  name: string;
  title: string;
  cpu: string;
  /** The CPU line of the row, or `null` when there is no number. */
  line: RowLine | null;
  memory: string;
  ports: string;
  status: string;
  statusTitle: string;
  dot: "running" | "warn" | "failed" | "idle";
  /** Whether a removal takes the container now. */
  going: boolean;
  /** The key of its checkbox, or "" when it has none. */
  tick: string;
  offers: Operation[];
  tone: "" | "warn" | "failed";
};

export type GroupView = {
  key: string;
  name: string;
  compose: boolean;
  icon: string;
  count: string;
  rows: RowView[];
  /** The keys of the checkboxes of its rows. */
  ticks: string[];
};

export type EngineView = {
  key: string;
  /** The ID of the engine, which a read of one of its containers names. */
  id: string | null;
  /** Whether its daemon removes several containers at one time. */
  removes: boolean;
  /** Whether a removal runs on it. */
  removing: boolean;
  name: string;
  system: "Linux" | "Windows";
  icon: string;
  tags: string[];
  facts: string;
  /** The versions of the engine and of its program, or "". */
  versions: string;
  reason: string;
  /** What the engine said about its failure, or "". */
  engineText: string;
  groups: GroupView[];
};

export type HostView = {
  key: string;
  group: Group | null;
  /** The name of the daemon, when two hosts have one environment, or "". */
  daemonName: string;
  /** Why the host shows no engine, or "". */
  note: string;
  /** Whether the host gave no answer, so that nothing of it is current. */
  silent: boolean;
  /** How old the list of a silent host is, or "". */
  last: string;
  running: string;
  /** The engines that this host reaches and another host lists. */
  elsewhere: string[];
  engines: EngineView[];
};

export type Kind = { name: string; system: "Linux" | "Windows"; icon: string };

export const KINDS: Record<EngineKind, Kind> = {
  "docker-linux": { name: "Docker", system: "Linux", icon: "bi-box" },
  "docker-windows": { name: "Docker", system: "Windows", icon: "bi-windows" },
  podman: { name: "Podman", system: "Linux", icon: "bi-box" },
  "wsl-containers": { name: "WSL containers", system: "Linux", icon: "bi-ubuntu" },
};

const EXITED = /^Exited \((-?\d+)\)\s*(.*)$/u;
const NOTE_AT_END = /\s*\((?:health: )?(healthy|unhealthy|starting|Paused)\)$/u;

function notSupported({ reason, endpoint }: Failed): string {
  const texts: Partial<Record<EngineReason, string>> = {
    "not-on-this-system": "does not work on this system",
  };
  const where = (reason && texts[reason]) ?? "is not a local socket or pipe";
  return `Not supported: ${endpoint ?? "this address"} ${where}.`;
}

/** Why an engine that is at its address gives no answer. */
function notReachable({ reason, code }: Failed): string {
  const texts: Partial<Record<EngineReason, string>> = {
    "timed-out": "The engine did not answer in time.",
    refused: "The engine refused the request.",
    "bad-answer": "The engine sent an answer that cannot be read.",
  };
  const text = (reason && texts[reason]) ?? "Could not connect to the engine.";
  return code === undefined ? text : `${text.slice(0, -1)} (${code}).`;
}

function notInstalled({ endpoint }: Failed): string {
  return endpoint === undefined ? "Not installed." : `Not installed: ${endpoint}.`;
}

/** What tells why an engine cannot be read. */
export type Failed = Pick<EngineAnswer, "state" | "reason" | "code" | "endpoint">;

/** Why the engine cannot be read, or "" for a ready one. */
export function stateText(engine: Failed): string {
  switch (engine.state) {
    case "ready":
      return "";
    case "no-access":
      return "No access: this account may not use the engine.";
    case "stopped":
      return "The engine is stopped.";
    case "socket-off":
      return "Podman socket is off.";
    case "not-installed":
      return notInstalled(engine);
    case "not-reachable":
      return notReachable(engine);
    case "not-supported":
      return notSupported(engine);
    default: {
      const unknown: never = engine.state;
      return String(unknown);
    }
  }
}

/** `8080→80` for a published port, `9000/udp` for one that is not. */
function portText({ public: host, private: inside, protocol }: ContainerPort): string {
  const other = protocol === null || protocol === "tcp" ? "" : `/${protocol}`;
  return host === null ? `${inside}${other}` : `${host}→${inside}${other}`;
}

/** Each port once: an engine lists a published port once for each address. */
function portsText(ports: ContainerPort[]): string {
  return [...new Set(ports.map((port) => portText(port)))].join(", ") || DASH;
}

/** The words of the engine, with the code and what stands in brackets set apart. */
function statusText(entry: ContainerEntry): string {
  const status = entry.status ?? "";
  if (status === "") return entry.state;
  const exited = EXITED.exec(status);
  if (exited) {
    const [, code, when] = exited;
    return when === "" ? `Exited (${code})` : `Exited (${code}) · ${when}`;
  }
  return status.replace(NOTE_AT_END, (_all, note: string) => ` · ${note.toLowerCase()}`);
}

function markOf(entry: ContainerEntry): RowView["dot"] {
  const status = entry.status ?? "";
  if (entry.state === "running") return status.includes("(unhealthy)") ? "warn" : "running";
  const code = EXITED.exec(status)?.[1];
  return code !== undefined && code !== "0" ? "failed" : "idle";
}

function statusTitle({ status, created }: ContainerEntry): string {
  const made = created === null ? "" : `Created ${fullTime(created * 1000)}`;
  return [status ?? "", made].filter((line) => line !== "").join("\n");
}

type Loads = Map<string, ContainerLoad>;

/** What the rows of an engine take their load from. */
type Source = {
  daemon: string;
  engine: string | null;
  cpus: number;
  loads: Loads;
  /** The containers that a removal takes now. */
  going: Set<string>;
};

/** The load cells of a row; a container that does not run has none. */
function loadCells(entry: ContainerEntry, source: Source) {
  const { daemon, engine, cpus } = source;
  const load = source.loads.get(entry.id);
  const shown = entry.state === "running" ? load : undefined;
  const cpu = shown?.cpu ?? null;
  const memory = shown?.memory ?? null;
  return {
    cpu: cpu === null ? DASH : `${decimal(cpu)} %`,
    line: cpu === null || engine === null ? null : { key: loadKey(daemon, engine, entry.id), cpus },
    memory: memory === null ? DASH : memorySize(memory),
  };
}

function rowOf(entry: ContainerEntry, source: Source): RowView {
  const dot = markOf(entry);
  const going = source.going.has(entry.id);
  const { daemon, engine } = source;
  return {
    key: entry.id,
    name: entry.name ?? entry.id.slice(0, 12),
    title: entry.image ?? "",
    ...loadCells(entry, source),
    ports: portsText(entry.ports),
    status: going ? "Removing…" : statusText(entry),
    statusTitle: statusTitle(entry),
    dot,
    going,
    tick: going || engine === null ? "" : tickKey("containers", daemon, engine, entry.id),
    offers: offered(entry.state),
    tone: dot === "warn" || dot === "failed" ? dot : "",
  };
}

/** Whether the name, the image, a port or the compose project holds `wanted`. */
function holds(entry: ContainerEntry, wanted: string): boolean {
  const ports = entry.ports.flatMap((p) => [String(p.private), String(p.public ?? "")]);
  const texts = [entry.name, entry.image, entry.compose?.project, ...ports];
  return texts.some((text) => (text ?? "").toLowerCase().includes(wanted));
}

const RUNNING: ContainerState = "running";

const runningOf = (entries: ContainerEntry[]) =>
  entries.filter((entry) => entry.state === RUNNING).length;

type Shown = (entry: ContainerEntry) => boolean;

function shownBy(filter: Filter, query: string): Shown {
  const wanted = query.trim().toLowerCase();
  return (entry) =>
    (filter === "all" || entry.state === RUNNING) && (wanted === "" || holds(entry, wanted));
}

/** The containers of each compose project by name, then the others under "". */
function byProject(entries: ContainerEntry[]): [string, ContainerEntry[]][] {
  const projects = new Map<string, ContainerEntry[]>();
  for (const entry of entries) {
    const project = entry.compose?.project ?? "";
    projects.set(project, [...(projects.get(project) ?? []), entry]);
  }
  const single = projects.get("");
  projects.delete("");
  const named = [...projects].toSorted(([a], [b]) => a.localeCompare(b));
  return single ? [...named, ["", single]] : named;
}

type Grouped = { engine: string; shown: Shown; source: Source };

function groupOf(project: string, all: ContainerEntry[], from: Grouped): GroupView {
  const { engine, shown, source } = from;
  const compose = project !== "";
  const rows = all.filter((e) => shown(e)).map((e) => rowOf(e, source));
  return {
    key: `${engine}/${project}`,
    name: compose ? project : "Single containers",
    compose,
    icon: compose ? "bi-stack" : "bi-box",
    count: compose ? `${runningOf(all)} / ${all.length} running` : String(all.length),
    rows,
    ticks: rows.flatMap(({ tick }) => (tick === "" ? [] : [tick])),
  };
}

const versionOf = (name: string, number: string | null) =>
  number === null ? [] : [`${name} ${number}`];

/** WSL containers run a Docker engine, whose version is not that of `wslc`. */
function versionsOf({ kind, version, program_version: program }: EngineAnswer): string {
  const engine = kind === "podman" ? "Podman" : "Docker engine";
  return [...versionOf(engine, version), ...versionOf("wslc", program ?? null)].join(" · ");
}

function factsOf({ state, cpus, memory, containers }: EngineAnswer): string {
  const facts = [
    state === "ready" ? `${runningOf(containers)} running` : "",
    cpus === null ? "" : `${cpus} CPUs`,
    memory === null ? "" : `${gigabytes(memory)} GB`,
  ];
  return facts.filter((fact) => fact !== "").join(" · ");
}

/** The line under an engine: why it has no rows, or what it leaves out. */
function reasonOf(engine: EngineAnswer, groups: GroupView[], query: string): string {
  if (engine.state !== "ready") return stateText(engine);
  if (engine.containers.length === 0) return "No containers.";
  if (groups.length === 0) {
    return query.trim() === "" ? "No running containers." : "No container matches.";
  }
  return engine.more > 0 ? `${engine.more} more containers are not shown.` : "";
}

/** The load of each container of `engine` in the last frame of its daemon. */
function sourceOf(daemon: string, engine: EngineAnswer, frame?: ContainersLoad): Source {
  const sampled = frame?.engines.find((one) => one.id === engine.id)?.containers ?? [];
  const loads = new Map(sampled.map((load) => [load.id, load]));
  return {
    daemon,
    engine: engine.id,
    cpus: engine.cpus ?? 1,
    loads,
    going: goingIn(engine, "container"),
  };
}

function engineOf(engine: EngineAnswer, from: Grouped, query: string): EngineView {
  const key = from.engine;
  const groups = byProject(engine.containers)
    .map(([project, all]) => groupOf(project, all, from))
    .filter((group) => group.rows.length > 0);
  return {
    key,
    id: engine.id,
    removes: engine.removes?.includes("containers") === true,
    removing: engine.removing !== undefined,
    ...KINDS[engine.kind],
    tags: [engine.experimental ? "experimental" : "", engine.limited ? "limited" : ""].filter(
      (tag) => tag !== "",
    ),
    facts: factsOf(engine),
    versions: versionsOf(engine),
    reason: reasonOf(engine, groups, query),
    engineText: engine.engine_text ?? "",
    groups,
  };
}

/** What tells an engine from the others of its daemon while the list changes. */
function nameOf({ id, kind, endpoint }: EngineAnswer): string {
  return id ?? `${kind} ${endpoint ?? ""}`;
}

/** One key per engine. Two that have the same name are told apart by their order. */
export function engineKeys(host: string, engines: EngineAnswer[]): string[] {
  const names = engines.map((engine) => nameOf(engine));
  return names.map((name, at) => {
    const before = names.slice(0, at).filter((other) => other === name).length;
    return before === 0 ? `${host}/${name}` : `${host}/${name} ${before + 1}`;
  });
}

export function noteOf({ state }: DaemonContainers): string {
  switch (state) {
    case "on":
      return "";
    case "off":
      return "The containers view is off on this host.";
    case "no-answer":
      return "No answer: the list of this host is not shown.";
    case "needs-update":
      return "Update Ralphy on this computer.";
    case "newer":
      return "Its Ralphy is newer. Update the computer that serves this page.";
    case "token-refused":
      return "This host refused the token.";
    default: {
      const unknown: never = state;
      return String(unknown);
    }
  }
}

export const daemonNameOf = (group: Group | null) => (group?.showName === true ? group.name : "");

function elsewhereText({ engine, group }: Elsewhere): string {
  const { name, system } = KINDS[engine.kind];
  const peer = [WBFleet.peerName(group), daemonNameOf(group)].filter(Boolean).join(" ");
  return `${name} ${system} is shown under ${peer === "" ? "another host" : peer}.`;
}

/** What the page knows beside the reply: the sidebar groups, the last load of each daemon, the
 * time of the last list of each host, and the time now. */
export type PageFacts = {
  groups: Group[];
  loads: Record<string, ContainersLoad>;
  heard: Heard;
  now: number;
};

type Listing = { shown: Shown; query: string; all: Placed[]; facts: PageFacts };

function hostOf(at: Placed, { shown, query, all, facts }: Listing): HostView {
  const { row, group } = at;
  const key = hostKey(row);
  const keys = engineKeys(key, row.engines);
  const rows = all.map((one) => one.row);
  const running = runningOf(row.engines.flatMap((e) => e.containers));
  return {
    key,
    group,
    daemonName: daemonNameOf(group),
    note: hasNoEngine(row, rows) ? "No container engine was found." : noteOf(row),
    silent: row.state === "no-answer",
    last: lastListText(row, facts.heard, facts.now),
    running: row.state === "on" ? `${running} running` : "",
    elsewhere: elsewhere(at, all).map((one) => elsewhereText(one)),
    engines: row.engines.map((engine, n) => {
      const source = sourceOf(key, engine, facts.loads[key]);
      const from = { engine: keys[n] ?? key, shown, source };
      return engineOf(engine, from, query);
    }),
  };
}

/** The hosts of the reply, with the rows that the filter and the text keep. */
export function hostsView(
  rows: DaemonContainers[],
  filter: Filter,
  query: string,
  facts: PageFacts,
): HostView[] {
  const all = placed(rows, facts.groups);
  const listing = { shown: shownBy(filter, query), query, all, facts };
  return all.map((at) => hostOf(at, listing));
}

/** The load of a host's machine, or "" while the page has none. */
export function hostLoadText(entry: MeterEntry | null): string {
  if (entry === null) return "";
  const cpu = cpuPercent(entry);
  const m = entry.memory;
  const used = m === null ? DASH : `${gigabytes(m.used)}/${gigabytes(m.total)} GB`;
  return `CPU ${cpu === null ? DASH : `${cpu} %`} · Mem ${used}`;
}

/** How many containers there are, and how many of them run. */
export function counts(rows: DaemonContainers[]): { running: number; all: number } {
  const entries = rows.flatMap((row) => row.engines.flatMap((engine) => engine.containers));
  return { running: runningOf(entries), all: entries.length };
}

/** Whether every daemon of the reply has the view off. */
export function allOff(rows: DaemonContainers[]): boolean {
  return rows.length > 0 && rows.every((row) => row.state === "off");
}
