/* The load of the containers over the last five minutes, from the load frames of the
   `containers` channel: the ring of each container, the rates, the lines of the charts and the
   tiles of the Stats tab (ADR-0105 D14, D20). Pure: no Alpine and no page. */
import type { ChartData } from "./wb-chart.ts";
import type { ContainerLoad, ContainersLoad, DaemonContainers } from "./wb-containers-wire.d.ts";
import { DASH } from "./wb-machine-reason.ts";
import { count, decimal, memorySize, rateParts } from "./wb-number.ts";

/** Five minutes at one load sample every 5 s. */
export const KEPT = 60;
const KEPT_MS = 300_000;
/** Two samples that are farther apart have at least one missing between them. */
const GAP_MS = 12_500;
const MIB = 1024 * 1024;

export type Point = { at: number; load: ContainerLoad };

/** The samples of each container, the oldest first, by `loadKey`. */
export type Ring = Map<string, Point[]>;

export const loadKey = (daemon: string, engine: string, id: string) => `${daemon}/${engine}/${id}`;

/** Adds the samples of `frame`, and drops what is older than five minutes on that daemon. */
export function keepLoad(ring: Ring, frame: ContainersLoad): void {
  const daemon = frame.daemon ?? "local";
  for (const { id: engine, containers } of frame.engines) {
    if (engine === null) continue;
    for (const load of containers) {
      const key = loadKey(daemon, engine, load.id);
      ring.set(key, [...(ring.get(key) ?? []), { at: frame.at_ms, load }]);
    }
  }
  for (const [key, points] of ring) {
    if (!key.startsWith(`${daemon}/`)) continue;
    const kept = points.filter((p) => p.at > frame.at_ms - KEPT_MS).slice(-KEPT);
    if (kept.length === 0) ring.delete(key);
    else ring.set(key, kept);
  }
}

// Drops each sample ring under `prefix` whose container is not in `listed`.
function forgetUnder(ring: Ring, prefix: string, listed: Set<string>): void {
  for (const key of ring.keys()) {
    if (key.startsWith(prefix) && !listed.has(key)) ring.delete(key);
  }
}

/** Drops the containers that a ready engine no longer lists. */
export function forgetGone(ring: Ring, rows: DaemonContainers[]): void {
  for (const row of rows) {
    for (const engine of row.engines) {
      if (engine.id === null || engine.state !== "ready") continue;
      const prefix = loadKey(row.daemon ?? "local", engine.id, "");
      forgetUnder(ring, prefix, new Set(engine.containers.map((c) => `${prefix}${c.id}`)));
    }
  }
}

/** The times in seconds and each line of `values`, with a gap where samples are missing. */
function linesOf(points: Point[], values: ((p: Point) => number | null)[]): ChartData {
  const times: number[] = [];
  const lines: (number | null)[][] = values.map(() => []);
  let before: number | null = null;
  for (const point of points) {
    if (before !== null && point.at - before > GAP_MS) {
      times.push((before + GAP_MS) / 1000);
      for (const line of lines) line.push(null);
    }
    times.push(point.at / 1000);
    for (const [at, value] of values.entries()) lines[at]?.push(value(point));
    before = point.at;
  }
  return [times, ...lines];
}

const tenth = (n: number | null) => (n === null ? null : Math.round(n * 10) / 10);
const mib = (bytes: number | null) => (bytes === null ? null : tenth(bytes / MIB));

/** CPU in percent of one core, and memory in MB. */
export function loadChart(points: Point[]): ChartData {
  return linesOf(points, [(p) => tenth(p.load.cpu), (p) => mib(p.load.memory)]);
}

/** The line of a row: the CPU as a share of the engine's `cpus`, from 0 to 100. */
export function rowLine(points: Point[], cpus: number): ChartData {
  const share = ({ load }: Point) => (load.cpu === null ? null : Math.min(100, load.cpu / cpus));
  return linesOf(points, [share]);
}

export type Total = "net_in" | "net_out" | "disk_read" | "disk_write";

/** Bytes a second between the last two samples. A total that fell counts from zero again, so it
 * gives no rate. */
export function rateOf(points: Point[], total: Total): number | null {
  const [before, last] = points.slice(-2);
  if (before === undefined || last === undefined || last.at <= before.at) return null;
  const from = before.load[total];
  const to = last.load[total];
  if (from === null || to === null || to < from) return null;
  return (to - from) / ((last.at - before.at) / 1000);
}

export type Tile = {
  key: "cpu" | "memory" | "network" | "disk" | "processes";
  label: string;
  value: string;
  note: string;
  /** The `:style` of the bar of the memory limit, or "". */
  bar: string;
};

// A pair of rates that does not fit breaks at the `/`, never between a number and its unit.
const rateText = (rate: number | null) => (rate === null ? DASH : rateParts(rate).join("\u00A0"));
const bytesText = (bytes: number | null) => (bytes === null ? DASH : memorySize(bytes));

function memoryTile({ memory, memory_limit: limit }: ContainerLoad): Tile {
  const known = memory !== null && limit !== null && limit > 0;
  return {
    key: "memory",
    label: "Memory",
    value: bytesText(memory),
    note: limit === null ? "" : `Limit ${memorySize(limit)}`,
    bar: known ? `width: ${Math.min(100, (memory / limit) * 100)}%` : "",
  };
}

type Pair = { key: "network" | "disk"; label: string; totals: [Total, Total] };

const PAIRS: Pair[] = [
  { key: "network", label: "Network in / out", totals: ["net_in", "net_out"] },
  { key: "disk", label: "Disk read / write", totals: ["disk_read", "disk_write"] },
];

function pairTile(points: Point[], load: ContainerLoad, { key, label, totals }: Pair): Tile {
  const value = totals.map((total) => rateText(rateOf(points, total))).join(" / ");
  const known = totals.some((total) => load[total] !== null);
  const since = totals.map((total) => bytesText(load[total])).join(" / ");
  return { key, label, value, note: known ? `${since} since start` : "", bar: "" };
}

/** The tiles of a container that does not run: no number of its last sample is true now. */
export const idleTiles = (points: Point[]): Tile[] =>
  tilesOf(points).map((tile) => ({ ...tile, value: DASH, note: "", bar: "" }));

/** The tiles of the last sample; none without a sample. */
export function tilesOf(points: Point[]): Tile[] {
  const load = points.at(-1)?.load;
  if (load === undefined) return [];
  const cpu = load.cpu === null ? DASH : `${decimal(load.cpu)} %`;
  return [
    { key: "cpu", label: "CPU", value: cpu, note: "", bar: "" },
    memoryTile(load),
    ...PAIRS.map((pair) => pairTile(points, load, pair)),
    {
      key: "processes",
      label: "Processes",
      value: load.pids === null ? DASH : count(load.pids),
      note: "PIDs",
      bar: "",
    },
  ];
}
