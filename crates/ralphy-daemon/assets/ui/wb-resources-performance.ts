// The Performance sub-tab of the Resources tab: the rows of the disks and the
// network interfaces, and the large chart of the selected item over its range
// (ADR-0107 D7, D14). Pure functions of the `machine.detail`
// frames the tab keeps; `wb-resources.ts` holds the frames and the choices.
import type { ChartData, SeriesSpec, TimeSpec } from "./wb-chart.ts";
import { upDownText } from "./wb-machine-load.ts";
import { DASH, reasonText } from "./wb-machine-reason.ts";
import { gigabytes } from "./wb-number.ts";
import { processorText } from "./wb-resources-cores.ts";
import { gpuAt, gpuLabel, gpuModel, gpusOf } from "./wb-resources-gpu.ts";
import { addressText, inUse, moreText } from "./wb-resources-network.ts";
import type {
  DetailDisk,
  DetailFrame,
  DetailGpu,
  DetailInterface,
  DetailVolume,
  History,
} from "./wb-machine-wire.d.ts";

/** An item of the Performance list: CPU, memory, a disk, an interface or a GPU. */
export type ItemKey = "cpu" | "memory" | `disk:${string}` | `net:${string}` | `gpu:${number}`;

/** A range of the large chart. */
export type RangeKey = "60s" | "5m" | "1h" | "24h";

/** One range button. */
export type RangeButton = { key: RangeKey; label: string; on: boolean; cls: string };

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
const HOUR_MS = 3_600_000;
/** The step of the daemon's hour. */
const HOUR_STEP_MS = 5000;
const RANGES: { key: RangeKey; label: string; ms: number }[] = [
  { key: "60s", label: "60 s", ms: 60_000 },
  { key: "5m", label: "5 min", ms: KEPT_MS },
  { key: "1h", label: "1 h", ms: 3_600_000 },
  { key: "24h", label: "24 h", ms: 86_400_000 },
];
const PERCENT: [number, number] = [0, 100];
const GOLD: SeriesSpec = { stroke: "--console-text", fill: "--console-bg" };
const BLUE: SeriesSpec = { stroke: "--info", fill: "--surface" };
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

// The daemon sends its hour once, so the page carries it on: the frames that `left`
// the 5 minutes join it at its step, and what is older than an hour goes.
function hourOn(history: History | null, left: DetailFrame[], now: number): History | null {
  if (history === null) return null;
  const { at, cpu, memory } = history.hour;
  const points = at.map((t, i) => ({ t, cpu: cpu[i] ?? null, memory: memory[i] ?? null }));
  for (const f of left) {
    const t = f.at ?? 0;
    if (t < (points.at(-1)?.t ?? 0) + HOUR_STEP_MS) continue;
    points.push({ t, cpu: totalOf("cpu", f), memory: totalOf("memory", f) });
  }
  const kept = points.filter((p) => p.t >= now - HOUR_MS);
  const hour = {
    at: kept.map((p) => p.t),
    cpu: kept.map((p) => p.cpu),
    memory: kept.map((p) => p.memory),
  };
  return { ...history, hour };
}

/** The frames of `readings` with `frame` added. Those older than 5 minutes go to the hour. */
export function keep(readings: Readings, frame: DetailFrame): Readings {
  const history = frame.history ?? readings.history;
  if (frame.state !== "live" || frame.view !== "performance" || frame.at == null) {
    return { frames: readings.frames, history };
  }
  const since = frame.at - KEPT_MS;
  const left = readings.frames.filter((f) => (f.at ?? 0) < since);
  const frames = [...readings.frames.filter((f) => (f.at ?? 0) >= since), frame];
  return { frames, history: hourOn(history, left, frame.at) };
}

/** The name of a disk or an interface item: what follows `disk:` or `net:`. */
export const nameOf = (item: ItemKey) => item.slice(item.indexOf(":") + 1);

/** Whether `item` is CPU or memory, the two values the daemon keeps for a day. */
function isTotal(item: ItemKey): item is "cpu" | "memory" {
  return item === "cpu" || item === "memory";
}

/** The ranges `item` offers: 1 h and 24 h only for the totals the daemon keeps for a
 * day, so not for `eachCore`. */
export function rangesOf(item: ItemKey, chosen: RangeKey, eachCore = false): RangeButton[] {
  const kept = isTotal(item) && !eachCore;
  const offered = RANGES.filter((r) => kept || r.ms <= KEPT_MS);
  const on = offered.some((r) => r.key === chosen) ? chosen : "60s";
  return offered.map((r) => ({
    key: r.key,
    label: r.label,
    on: r.key === on,
    cls: r.key === on ? "on" : "",
  }));
}

/** The range shown for `item`: the chosen one, or 60 s when the item has not it. */
export function rangeShown(item: ItemKey, chosen: RangeKey, eachCore = false): RangeKey {
  return rangesOf(item, chosen, eachCore).find((r) => r.on)?.key ?? "60s";
}

function memoryShare(frame: DetailFrame): number | null {
  const m = frame.memory;
  return m == null || m.total <= 0 ? null : (m.used / m.total) * 100;
}

export function diskOf(frame: DetailFrame | undefined, name: string): DetailDisk | undefined {
  return frame?.disks?.find((d) => d.name === name);
}

export function interfaceOf(
  frame: DetailFrame | undefined,
  name: string,
): DetailInterface | undefined {
  return frame?.network?.find((i) => i.name === name);
}

/**
 * The volumes on `disk`. A volume that names no disk is on it when the machine
 * has only that one.
 */
export function volumesOf(frame: DetailFrame, disk: DetailDisk): DetailVolume[] {
  const only = (frame.disks ?? []).length === 1;
  return (frame.volumes ?? []).filter((v) => {
    const on = v.disks ?? [];
    return on.length === 0 ? only : on.includes(disk.name);
  });
}

/** The volumes that a title names; the rest is counted. */
const NAMED_VOLUMES = 2;

/** A disk by its volumes, `Disk C:` or `Disk /, /home +2`; by its own name when none is known. */
function diskTitle(name: string, volumes: DetailVolume[]): string {
  if (volumes.length === 0) return name;
  const named = volumes.slice(0, NAMED_VOLUMES).map((v) => v.mount);
  const rest = volumes.length - named.length;
  return `Disk ${named.join(", ")}${rest > 0 ? ` +${rest}` : ""}`;
}

/** The title of a disk, and under it its model, after its own name when the title is not that. */
function diskNames(frame: DetailFrame | undefined, name: string) {
  const disk = diskOf(frame, name);
  const volumes = frame === undefined || disk === undefined ? [] : volumesOf(frame, disk);
  const title = diskTitle(name, volumes);
  const model = [title === name ? "" : name, disk?.model ?? ""].filter(Boolean).join(" · ");
  return { title, model };
}

/** The space in use and the whole space of `v`, or null when one is not known. */
export function spaceOf(v: DetailVolume): { used: number; total: number } | null {
  return v.free === null || v.total === null ? null : { used: v.total - v.free, total: v.total };
}

// "384.0 of 512.0 GB", with the name of each volume when the disk has more than
// one; the size of the disk when no volume of it is known.
function spaceText(disk: DetailDisk, volumes: DetailVolume[]): string {
  const known = volumes.flatMap((v) => {
    const space = spaceOf(v);
    const name = volumes.length === 1 ? "" : `${v.mount} `;
    return space === null
      ? []
      : [`${name}${gigabytes(space.used)} of ${gigabytes(space.total)} GB`];
  });
  if (known.length > 0) return known.join(", ");
  return disk.size == null ? "" : `${gigabytes(disk.size)} GB`;
}

// The busy share of each frame, a gap where not known.
const busySeries = (frames: DetailFrame[], name: string) =>
  frames.map((f) => diskOf(f, name)?.busy ?? null);

// The received rate of each frame, a gap where not known.
const receivedSeries = (frames: DetailFrame[], name: string) =>
  frames.map((f) => interfaceOf(f, name)?.received ?? null);

// The bytes read and written in each frame, a gap where not known.
const readWriteSeries = (frames: DetailFrame[], name: string) =>
  frames.map((f) => {
    const disk = diskOf(f, name);
    return disk == null || disk.read === null || disk.write === null
      ? null
      : disk.read + disk.write;
  });

// Each value as a share of the highest, for a 0 to 100 sparkline.
function relative(values: (number | null)[]): (number | null)[] {
  const top = Math.max(1, ...values.map((v) => v ?? 0));
  return values.map((v) => (v === null ? null : (v / top) * 100));
}

const times = (frames: DetailFrame[]) => frames.map((f) => (f.at ?? 0) / 1000);

function diskRow(frame: DetailFrame, disk: DetailDisk, frames: DetailFrame[]): DeviceRow {
  // macOS gives no busy time: the row then shows how much the disk reads and writes.
  const hasBusy = disk.unknown.busy !== "not_supported";
  const busy = hasBusy ? `${busyText(disk.busy)} busy` : "";
  const { title, model } = diskNames(frame, disk.name);
  const recent = hasBusy
    ? busySeries(frames, disk.name)
    : relative(readWriteSeries(frames, disk.name));
  return {
    key: `disk:${disk.name}`,
    label: title,
    value: model,
    detail: [busy, spaceText(disk, volumesOf(frame, disk))].filter(Boolean).join(" · "),
    why: hasBusy && disk.busy === null ? reasonText(disk.unknown.busy) : "",
    spark: hasBusy ? GOLD : BLUE,
    data: [times(frames), recent],
  };
}

function interfaceRow(i: DetailInterface, frames: DetailFrame[]): DeviceRow {
  const unknown = i.unknown.sent ?? i.unknown.received;
  return {
    key: `net:${i.name}`,
    label: i.name,
    value: upDownText(i.sent, i.received),
    detail: addressText(i),
    why: unknown === undefined ? "" : reasonText(unknown),
    spark: BLUE,
    data: [times(frames), relative(receivedSeries(frames, i.name))],
  };
}

export const gpuIndex = (item: ItemKey) => Number(nameOf(item));
const busyText = (busy: number | null) => (busy === null ? DASH : `${Math.round(busy)} %`);

function gpuRow(frame: DetailFrame, index: number, gpu: DetailGpu, frames: DetailFrame[]) {
  return {
    key: `gpu:${index}`,
    label: gpuLabel(frame, index),
    value: busyText(gpu.busy),
    detail: gpuModel(gpu),
    why: gpu.busy === null ? reasonText(gpu.unknown.busy) : "",
    spark: GOLD,
    data: [times(frames), frames.map((f) => gpuAt(f, index)?.busy ?? null)],
  } satisfies DeviceRow;
}

/** Which interfaces the list shows: `chosen` is the selected item. */
export type ListChoice = { allInterfaces: boolean; chosen: ItemKey };
const EVERY_ROW: ListChoice = { allInterfaces: true, chosen: "cpu" };

function interfacesShown(frame: DetailFrame, choice: ListChoice): DetailInterface[] {
  const all = frame.network ?? [];
  return choice.allInterfaces ? all : inUse(all, nameOf(choice.chosen));
}

/** The text of the button that shows the other interfaces, or "". */
export function moreInterfaces(frame: DetailFrame | undefined, choice: ListChoice): string {
  if (frame === undefined) return "";
  return moreText((frame.network ?? []).length - interfacesShown(frame, choice).length);
}

/** The rows of every GPU, the interfaces of `choice`, then every disk, of the last frame. */
export function deviceRows(readings: Readings, choice: ListChoice = EVERY_ROW): DeviceRow[] {
  const frame = readings.frames.at(-1);
  if (frame === undefined) return [];
  const recent = readings.frames.slice(-60);
  return [
    ...gpusOf(frame).map((g, i) => gpuRow(frame, i, g, recent)),
    ...interfacesShown(frame, choice).map((i) => interfaceRow(i, recent)),
    ...(frame.disks ?? []).map((d) => diskRow(frame, d, recent)),
  ];
}

/** The name, the model and what the chart shows, for the head of the large chart. */
export function headOf(item: ItemKey, frame?: DetailFrame) {
  if (item === "cpu") {
    return { title: "CPU", model: processorText(frame), unit: "% of the CPU in use" };
  }
  if (item === "memory") return { title: "Memory", model: "", unit: "% of the memory in use" };
  const name = nameOf(item);
  if (item.startsWith("disk:")) {
    return { ...diskNames(frame, name), unit: "Read and write, KB/s" };
  }
  if (item.startsWith("gpu:")) {
    const index = gpuIndex(item);
    const model = gpuModel(gpuAt(frame, index));
    return { title: gpuLabel(frame, index), model, unit: "% of the GPU in use" };
  }
  return { title: name, model: "", unit: "Received and sent, KB/s" };
}

const kib = (n: number | null | undefined) => (n == null ? null : n / KIB);

/** The frames inside a short range, 60 s or 5 min, of the newest. */
export function framesIn(readings: Readings, range: RangeKey): DetailFrame[] {
  return within(readings.frames, range === "5m" ? KEPT_MS : 60_000);
}

// The frames inside the last `ms` of the newest.
function within(frames: DetailFrame[], ms: number): DetailFrame[] {
  const since = (frames.at(-1)?.at ?? 0) - ms;
  return frames.filter((f) => (f.at ?? 0) >= since);
}

const totalOf = (item: "cpu" | "memory", f: DetailFrame) =>
  item === "cpu" ? (f.cpu ?? null) : memoryShare(f);

// The daemon's hour, then the readings of the page after it.
export function hourData(item: "cpu" | "memory", readings: Readings): ChartData {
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
  const frames = framesIn(readings, range);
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
