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
import type { Group } from "./wb-fleet.ts";
import { cpuPercent, gigabytes, memorySize } from "./wb-machine-load.ts";
import type { MeterEntry } from "./wb-machine-load.ts";
import { DASH } from "./wb-machine-reason.ts";
import { fullTime } from "./wb-time.ts";

/** Which containers the list shows. */
export type Filter = "running" | "all";

export type RowView = {
  key: string;
  name: string;
  title: string;
  cpu: string;
  /** The `:style` of the CPU bar, or "" when there is no number. */
  cpuFill: string;
  memory: string;
  ports: string;
  status: string;
  statusTitle: string;
  dot: "running" | "warn" | "failed" | "idle";
  tone: "" | "warn" | "failed";
};

export type GroupView = {
  key: string;
  name: string;
  compose: boolean;
  icon: string;
  count: string;
  rows: RowView[];
};

export type EngineView = {
  key: string;
  /** The ID of the engine, which a read of one of its containers names. */
  id: string | null;
  name: string;
  system: "Linux" | "Windows";
  icon: string;
  tags: string[];
  facts: string;
  reason: string;
  /** What the engine said about its failure, or "". */
  engineText: string;
  groups: GroupView[];
};

export type HostView = {
  key: string;
  group: Group | null;
  note: string;
  running: string;
  engines: EngineView[];
};

type Kind = { name: string; system: "Linux" | "Windows"; icon: string };

const KINDS: Record<EngineKind, Kind> = {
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

/** The load cells of a row; a container that does not run has none. */
function loadCells(entry: ContainerEntry, load: ContainerLoad | undefined) {
  const shown = entry.state === "running" ? load : undefined;
  const cpu = shown?.cpu ?? null;
  const memory = shown?.memory ?? null;
  return {
    cpu: cpu === null ? DASH : `${cpu.toFixed(1)} %`,
    cpuFill: cpu === null ? "" : `width: ${Math.min(100, cpu)}%`,
    memory: memory === null ? DASH : memorySize(memory),
  };
}

function rowOf(entry: ContainerEntry, load: ContainerLoad | undefined): RowView {
  const dot = markOf(entry);
  return {
    key: entry.id,
    name: entry.name ?? entry.id.slice(0, 12),
    title: entry.image ?? "",
    ...loadCells(entry, load),
    ports: portsText(entry.ports),
    status: statusText(entry),
    statusTitle: statusTitle(entry),
    dot,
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

type Grouped = { engine: string; shown: Shown; loads: Loads };

function groupOf(project: string, all: ContainerEntry[], from: Grouped): GroupView {
  const { engine, shown, loads } = from;
  const compose = project !== "";
  return {
    key: `${engine}/${project}`,
    name: compose ? project : "Single containers",
    compose,
    icon: compose ? "bi-stack" : "bi-box",
    count: compose ? `${runningOf(all)} / ${all.length} running` : String(all.length),
    rows: all.filter((e) => shown(e)).map((e) => rowOf(e, loads.get(e.id))),
  };
}

function factsOf({ state, version, cpus, memory, containers }: EngineAnswer): string {
  const facts = [
    version ?? "",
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
function loadsOf(engine: EngineAnswer, frame: ContainersLoad | undefined): Loads {
  const sampled = frame?.engines.find((one) => one.id === engine.id)?.containers ?? [];
  return new Map(sampled.map((load) => [load.id, load]));
}

function engineOf(engine: EngineAnswer, from: Grouped, query: string): EngineView {
  const key = from.engine;
  const groups = byProject(engine.containers)
    .map(([project, all]) => groupOf(project, all, from))
    .filter((group) => group.rows.length > 0);
  return {
    key,
    id: engine.id,
    ...KINDS[engine.kind],
    tags: [engine.experimental ? "experimental" : "", engine.limited ? "limited" : ""].filter(
      (tag) => tag !== "",
    ),
    facts: factsOf(engine),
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
function engineKeys(host: string, engines: EngineAnswer[]): string[] {
  const names = engines.map((engine) => nameOf(engine));
  return names.map((name, at) => {
    const before = names.slice(0, at).filter((other) => other === name).length;
    return before === 0 ? `${host}/${name}` : `${host}/${name} ${before + 1}`;
  });
}

/** The sidebar group of the daemon of `row`; this computer's when none has its id. */
function groupFor(row: DaemonContainers, groups: Group[]): Group | null {
  return groups.find((g) => g.daemon === row.daemon) ?? groups.find((g) => g.local) ?? null;
}

/** What the page knows beside the reply: the sidebar groups, the last load of each daemon. */
export type PageFacts = { groups: Group[]; loads: Record<string, ContainersLoad> };

/** The hosts of the reply, with the rows that the filter and the text keep. */
export function hostsView(
  rows: DaemonContainers[],
  filter: Filter,
  query: string,
  { groups, loads }: PageFacts,
): HostView[] {
  const shown = shownBy(filter, query);
  return rows.map((row) => {
    const key = row.daemon ?? "local";
    const keys = engineKeys(key, row.engines);
    return {
      key,
      group: groupFor(row, groups),
      note: row.state === "off" ? "The containers view is off on this host." : "",
      running: `${runningOf(row.engines.flatMap((e) => e.containers))} running`,
      engines: row.engines.map((engine, at) => {
        const from = { engine: keys[at] ?? key, shown, loads: loadsOf(engine, loads[key]) };
        return engineOf(engine, from, query);
      }),
    };
  });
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
