// The Performance sub-tab of the Resources tab: the rows of the disks and the
// network interfaces, the large chart of the selected item over its range, and
// its stat row (ADR-0107 D7, D14). Pure functions of the `machine.detail`
// frames the tab keeps; `wb-resources.ts` holds the frames and the choices.
import type { ChartData, SeriesSpec, TimeSpec } from "./wb-chart.ts";
import {
  DASH,
  amountText,
  gigabytes,
  rateParts,
  reasonText,
  upDownText,
} from "./wb-machine-store.ts";
import type { UnknownReason } from "./wb-machine-store.ts";
import { gpuAt, gpusOf } from "./wb-resources-gpu.ts";
import type {
  DetailDisk,
  DetailFrame,
  DetailGpu,
  DetailInterface,
  History,
} from "./wb-machine-wire.d.ts";

/** An item of the Performance list: CPU, memory, a disk, an interface or a GPU. */
export type ItemKey = "cpu" | "memory" | `disk:${string}` | `net:${string}` | `gpu:${number}`;

/** A range of the large chart. */
export type RangeKey = "60s" | "5m" | "1h" | "24h";

/** One range button. */
export type RangeButton = { key: RangeKey; label: string; on: boolean; cls: string };

/** One cell of the stat row: `value` is "—" and `why` says why when not known. */
export type Stat = { label: string; value: string; unit: string; why: string };

/** The frames the tab kept of one machine, oldest first, and the daemon's history. */
export type Readings = { frames: DetailFrame[]; history: History | null };

/** A row of a disk or an interface, as the list shows it. */
export type DeviceRow = {
  key: ItemKey;
  label: string;
  value: string;
  detail: string;
  why: string;
  spark: SeriesSpec;
  data: ChartData;
};

/** The large chart of an item: its spec, its data, and a key that changes with the spec. */
export type LargeChart = { spec: TimeSpec; data: ChartData; specKey: string };

const KIB = 1024;
/** The readings the tab keeps: 5 minutes, one a second. */
const KEPT_MS = 300_000;
const RANGES: { key: RangeKey; label: string; ms: number }[] = [
  { key: "60s", label: "60 s", ms: 60_000 },
  { key: "5m", label: "5 min", ms: KEPT_MS },
  { key: "1h", label: "1 h", ms: 3_600_000 },
  { key: "24h", label: "24 h", ms: 86_400_000 },
];
const PERCENT: [number, number] = [0, 100];
const GOLD: SeriesSpec = { stroke: "--console-text", fill: "--console-bg" };
const BLUE: SeriesSpec = { stroke: "--info", fill: "--surface" };
const PER_DISK = "Known for each volume, not for each disk";
const NO_PEAK = "No reading in the last hour";
const NO_DAY: History["day"] = {
  at: [],
  cpu_mean: [],
  cpu_peak: [],
  memory_mean: [],
  memory_peak: [],
};
const DAY_COLUMNS = {
  cpu: ["cpu_mean", "cpu_peak"],
  memory: ["memory_mean", "memory_peak"],
} as const;

/** The frames of `readings` with `frame` added, older than 5 minutes dropped. */
export function keep(readings: Readings, frame: DetailFrame): Readings {
  const history = frame.history ?? readings.history;
  if (frame.state !== "live" || frame.view !== "performance" || frame.at == null) {
    return { frames: readings.frames, history };
  }
  const since = frame.at - KEPT_MS;
  const frames = [...readings.frames.filter((f) => (f.at ?? 0) >= since), frame];
  return { frames, history };
}

/** The name of a disk or an interface item: what follows `disk:` or `net:`. */
const nameOf = (item: ItemKey) => item.slice(item.indexOf(":") + 1);

/** Whether `item` is CPU or memory, the two values the daemon keeps for a day. */
function isTotal(item: ItemKey): item is "cpu" | "memory" {
  return item === "cpu" || item === "memory";
}

/** The ranges `item` offers: 1 h and 24 h only for CPU and memory. */
export function rangesOf(item: ItemKey, chosen: RangeKey): RangeButton[] {
  const offered = RANGES.filter((r) => isTotal(item) || r.ms <= KEPT_MS);
  const on = offered.some((r) => r.key === chosen) ? chosen : "60s";
  return offered.map((r) => ({
    key: r.key,
    label: r.label,
    on: r.key === on,
    cls: r.key === on ? "on" : "",
  }));
}

/** The range shown for `item`: the chosen one, or 60 s when the item has not it. */
export function rangeShown(item: ItemKey, chosen: RangeKey): RangeKey {
  return rangesOf(item, chosen).find((r) => r.on)?.key ?? "60s";
}

function percentText(n: number | null | undefined): string {
  return n == null ? DASH : String(Math.round(n));
}

function memoryShare(frame: DetailFrame): number | null {
  const m = frame.memory;
  return m == null || m.total <= 0 ? null : (m.used / m.total) * 100;
}

function diskOf(frame: DetailFrame | undefined, name: string): DetailDisk | undefined {
  return frame?.disks?.find((d) => d.name === name);
}

function interfaceOf(frame: DetailFrame | undefined, name: string): DetailInterface | undefined {
  return frame?.network?.find((i) => i.name === name);
}

/** The free space of `disk`: known only when the machine has one disk. */
function freeOf(frame: DetailFrame): { bytes: number | null; why: string } {
  if ((frame.disks ?? []).length !== 1) return { bytes: null, why: PER_DISK };
  const volumes = frame.volumes;
  if (volumes == null || volumes.length === 0) {
    return { bytes: null, why: reasonText(frame.unknown?.volumes) };
  }
  let bytes = 0;
  for (const v of volumes) {
    if (v.free === null) return { bytes: null, why: reasonText(v.unknown.free) };
    bytes += v.free;
  }
  return { bytes, why: "" };
}

// The busy share of each frame, a gap where not known.
const busySeries = (frames: DetailFrame[], name: string) =>
  frames.map((f) => diskOf(f, name)?.busy ?? null);

// The received rate of each frame as a share of the highest, for a 0 to 100 sparkline.
function relativeSeries(frames: DetailFrame[], name: string): (number | null)[] {
  const values = frames.map((f) => interfaceOf(f, name)?.received ?? null);
  const top = Math.max(1, ...values.map((v) => v ?? 0));
  return values.map((v) => (v === null ? null : (v / top) * 100));
}

const times = (frames: DetailFrame[]) => frames.map((f) => (f.at ?? 0) / 1000);

function diskRow(frame: DetailFrame, disk: DetailDisk, frames: DetailFrame[]): DeviceRow {
  const free = freeOf(frame);
  const freeText = free.bytes === null ? "" : ` · ${gigabytes(free.bytes)} GB free`;
  const busy = disk.busy === null ? DASH : `${Math.round(disk.busy)} %`;
  return {
    key: `disk:${disk.name}`,
    label: disk.name,
    value: disk.model ?? "",
    detail: `${busy} busy${freeText}`,
    why: disk.busy === null ? reasonText(disk.unknown.busy) : "",
    spark: GOLD,
    data: [times(frames), busySeries(frames, disk.name)],
  };
}

function interfaceRow(i: DetailInterface, frames: DetailFrame[]): DeviceRow {
  const unknown = i.unknown.sent ?? i.unknown.received;
  return {
    key: `net:${i.name}`,
    label: i.name,
    value: upDownText(i.sent, i.received),
    detail: "",
    why: unknown === undefined ? "" : reasonText(unknown),
    spark: BLUE,
    data: [times(frames), relativeSeries(frames, i.name)],
  };
}

const gpuIndex = (item: ItemKey) => Number(nameOf(item));
const busyText = (busy: number | null) => (busy === null ? DASH : `${Math.round(busy)} %`);

function memoryText(gpu: DetailGpu): string {
  const { memory_used: used, memory_total: total } = gpu;
  if (used === null) return "";
  return total === null ? `${gigabytes(used)} GB` : amountText(used, total);
}

function gpuRow(gpu: DetailGpu, index: number, frames: DetailFrame[]): DeviceRow {
  return {
    key: `gpu:${index}`,
    label: gpu.name,
    value: busyText(gpu.busy),
    detail: memoryText(gpu),
    why: gpu.busy === null ? reasonText(gpu.unknown.busy) : "",
    spark: GOLD,
    data: [times(frames), frames.map((f) => gpuAt(f, index)?.busy ?? null)],
  };
}

/** The rows of every disk, every interface, then every GPU, of the last frame. */
export function deviceRows(readings: Readings): DeviceRow[] {
  const frame = readings.frames.at(-1);
  if (frame === undefined) return [];
  const recent = readings.frames.slice(-60);
  return [
    ...(frame.disks ?? []).map((d) => diskRow(frame, d, recent)),
    ...(frame.network ?? []).map((i) => interfaceRow(i, recent)),
    ...gpusOf(frame).map((g, i) => gpuRow(g, i, recent)),
  ];
}

/** The name, the model and what the chart shows, for the head of the large chart. */
export function headOf(item: ItemKey, frame?: DetailFrame) {
  if (item === "cpu") return { title: "CPU", model: "", unit: "% of the CPU in use" };
  if (item === "memory") return { title: "Memory", model: "", unit: "% of the memory in use" };
  const name = nameOf(item);
  if (item.startsWith("disk:")) {
    const model = diskOf(frame, name)?.model ?? "";
    return { title: name, model, unit: "Read and write, KB/s" };
  }
  if (item.startsWith("gpu:")) {
    return {
      title: gpuAt(frame, gpuIndex(item))?.name ?? "GPU",
      model: "",
      unit: "% of the GPU in use",
    };
  }
  return { title: name, model: "", unit: "Received and sent, KB/s" };
}

const kib = (n: number | null | undefined) => (n == null ? null : n / KIB);

// The frames inside the last `ms` of the newest.
function within(frames: DetailFrame[], ms: number): DetailFrame[] {
  const since = (frames.at(-1)?.at ?? 0) - ms;
  return frames.filter((f) => (f.at ?? 0) >= since);
}

const totalOf = (item: "cpu" | "memory", f: DetailFrame) =>
  item === "cpu" ? (f.cpu ?? null) : memoryShare(f);

// The daemon's hour, then the readings of the page after it.
function hourData(item: "cpu" | "memory", readings: Readings): ChartData {
  const hour = readings.history?.hour ?? { at: [], cpu: [], memory: [] };
  const last = hour.at.at(-1) ?? 0;
  const after = readings.frames.filter((f) => (f.at ?? 0) > last);
  return [
    [...hour.at.map((t) => t / 1000), ...times(after)],
    [...hour[item], ...after.map((f) => totalOf(item, f))],
  ];
}

function dayChart(item: "cpu" | "memory", history: History | null): LargeChart {
  const day = history?.day ?? NO_DAY;
  const [mean, peak] = DAY_COLUMNS[item];
  const series = [
    { ...BLUE, label: "Mean" },
    { ...GOLD, label: "Peak" },
  ];
  const data: ChartData = [day.at.map((t) => t / 1000), day[mean], day[peak]];
  return { spec: { series, range: PERCENT }, data, specKey: `${item}:day` };
}

function totalChart(item: "cpu" | "memory", range: RangeKey, readings: Readings): LargeChart {
  if (range === "24h") return dayChart(item, readings.history);
  const spec: TimeSpec = {
    series: [{ ...(item === "cpu" ? GOLD : BLUE), label: headOf(item).title }],
    range: PERCENT,
  };
  const ms = RANGES.find((r) => r.key === range)?.ms ?? KEPT_MS;
  const frames = within(readings.frames, ms);
  const data: ChartData =
    range === "1h"
      ? hourData(item, readings)
      : [times(frames), frames.map((f) => totalOf(item, f))];
  return { spec, data, specKey: `${item}:line` };
}

function gpuShare(gpu: DetailGpu | undefined): number | null {
  const used = gpu?.memory_used ?? null;
  const total = gpu?.memory_total ?? null;
  return used === null || total === null || total <= 0 ? null : (used / total) * 100;
}

function gpuChart(item: ItemKey, frames: DetailFrame[]): LargeChart {
  const gpus = frames.map((f) => gpuAt(f, gpuIndex(item)));
  const series = [
    { ...GOLD, label: "Busy" },
    { ...BLUE, label: "Memory" },
  ];
  const data: ChartData = [
    times(frames),
    gpus.map((g) => g?.busy ?? null),
    gpus.map((g) => gpuShare(g)),
  ];
  return { spec: { series, range: PERCENT }, data, specKey: "gpu" };
}

/** The large chart of `item` over `range`. */
export function largeChart(item: ItemKey, range: RangeKey, readings: Readings): LargeChart {
  if (isTotal(item)) return totalChart(item, range, readings);
  const name = nameOf(item);
  const frames = within(readings.frames, range === "5m" ? KEPT_MS : 60_000);
  if (item.startsWith("gpu:")) return gpuChart(item, frames);
  if (item.startsWith("disk:")) {
    const disks = frames.map((f) => diskOf(f, name));
    const series = [
      { ...GOLD, label: "Read" },
      { ...BLUE, label: "Write" },
    ];
    const data: ChartData = [
      times(frames),
      disks.map((d) => kib(d?.read)),
      disks.map((d) => kib(d?.write)),
    ];
    return { spec: { series }, data, specKey: "disk" };
  }
  const nets = frames.map((f) => interfaceOf(f, name));
  const series = [
    { ...GOLD, label: "Received" },
    { ...BLUE, label: "Sent" },
  ];
  const data: ChartData = [
    times(frames),
    nets.map((i) => kib(i?.received)),
    nets.map((i) => kib(i?.sent)),
  ];
  return { spec: { series }, data, specKey: "net" };
}

// A cell, or "—" with `why` when `value` is not known.
function stat(label: string, value: string | null, unit: string, why: string): Stat {
  return value === null ? { label, value: DASH, unit: "", why } : { label, value, unit, why: "" };
}

function rateStat(label: string, bytes: number | null, why: UnknownReason | undefined): Stat {
  if (bytes === null) return stat(label, null, "", reasonText(why));
  const [value, unit] = rateParts(bytes);
  return stat(label, value, unit, "");
}

const count = (n: number | null) => (n === null ? null : n.toLocaleString("en-US"));
const two = (n: number) => String(n).padStart(2, "0");

/** Seconds as `h:mm:ss`, with the days in front when there are any. */
export function uptimeText(seconds: number): string {
  const s = Math.floor(seconds);
  const days = Math.floor(s / 86_400);
  const hours = Math.floor((s % 86_400) / 3600);
  const clock = `${two(Math.floor((s % 3600) / 60))}:${two(s % 60)}`;
  return days > 0 ? `${days}:${two(hours)}:${clock}` : `${hours}:${clock}`;
}

// The highest of the daemon's hour and the page's readings, or null.
function peakOfHour(item: "cpu" | "memory", readings: Readings): number | null {
  const [, values] = hourData(item, readings);
  const known = (values ?? []).filter((v): v is number => v !== null);
  return known.length === 0 ? null : Math.max(...known);
}

// Processes, threads and up time; all three not known when the read failed.
function uptimeStats(frame: DetailFrame): Stat[] {
  const up = frame.uptime;
  if (up == null) {
    const why = reasonText(frame.unknown?.uptime);
    return ["Processes", "Threads", "Up time"].map((label) => stat(label, null, "", why));
  }
  const seconds = up.seconds === null ? null : uptimeText(up.seconds);
  return [
    stat("Processes", count(up.processes), "", reasonText(up.unknown.processes)),
    stat("Threads", count(up.threads), "", reasonText(up.unknown.threads)),
    stat("Up time", seconds, "", reasonText(up.unknown.seconds)),
  ];
}

function cpuStats(frame: DetailFrame, readings: Readings): Stat[] {
  const cpu = frame.cpu == null ? null : percentText(frame.cpu);
  return [
    stat("Utilization", cpu, "%", reasonText(frame.unknown?.cpu)),
    ...uptimeStats(frame),
    peakStat("cpu", readings),
  ];
}

function peakStat(item: "cpu" | "memory", readings: Readings): Stat {
  const peak = peakOfHour(item, readings);
  return stat("Peak, last hour", peak === null ? null : percentText(peak), "%", NO_PEAK);
}

function memoryStats(frame: DetailFrame, readings: Readings): Stat[] {
  const m = frame.memory ?? null;
  const why = reasonText(frame.unknown?.memory);
  return [
    stat("In use", m === null ? null : gigabytes(m.used), "GB", why),
    stat("Total", m === null ? null : gigabytes(m.total), "GB", why),
    peakStat("memory", readings),
  ];
}

function diskStats(frame: DetailFrame, disk: DetailDisk): Stat[] {
  const free = freeOf(frame);
  const busy = disk.busy === null ? null : percentText(disk.busy);
  return [
    stat("Busy", busy, "%", reasonText(disk.unknown.busy)),
    rateStat("Read", disk.read, disk.unknown.read),
    rateStat("Write", disk.write, disk.unknown.write),
    stat("Free", free.bytes === null ? null : gigabytes(free.bytes), "GB", free.why),
  ];
}

function interfaceStats(i: DetailInterface): Stat[] {
  return [
    rateStat("Received", i.received, i.unknown.received),
    rateStat("Sent", i.sent, i.unknown.sent),
  ];
}

function gpuStats(gpu: DetailGpu): Stat[] {
  const bytes = (n: number | null, part: "memory_used" | "memory_total") =>
    stat(
      part === "memory_used" ? "Memory in use" : "Memory total",
      n === null ? null : gigabytes(n),
      "GB",
      reasonText(gpu.unknown[part]),
    );
  const busy = gpu.busy === null ? null : percentText(gpu.busy);
  return [
    stat("Busy", busy, "%", reasonText(gpu.unknown.busy)),
    bytes(gpu.memory_used, "memory_used"),
    bytes(gpu.memory_total, "memory_total"),
  ];
}

/** The stat row of `item` from the last frame. */
export function stats(item: ItemKey, readings: Readings): Stat[] {
  const frame = readings.frames.at(-1);
  if (frame === undefined) return [];
  if (item === "cpu") return cpuStats(frame, readings);
  if (item === "memory") return memoryStats(frame, readings);
  if (item.startsWith("gpu:")) {
    const gpu = gpuAt(frame, gpuIndex(item));
    return gpu === undefined ? [] : gpuStats(gpu);
  }
  const name = nameOf(item);
  const disk = item.startsWith("disk:") ? diskOf(frame, name) : undefined;
  if (disk !== undefined) return diskStats(frame, disk);
  const i = interfaceOf(frame, name);
  return i === undefined ? [] : interfaceStats(i);
}
