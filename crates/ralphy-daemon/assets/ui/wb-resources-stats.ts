// The stat row of the Performance sub-tab: the numbers of the selected item under
// the large chart (ADR-0107 D14). Pure functions of the frames the tab keeps.
import { gigabytes, rateParts } from "./wb-machine-load.ts";
import { DASH, reasonText } from "./wb-machine-reason.ts";
import type { UnknownReason } from "./wb-machine-reason.ts";
import { gpuAt } from "./wb-resources-gpu.ts";
import {
  diskOf,
  freeOf,
  gpuIndex,
  hourData,
  interfaceOf,
  nameOf,
} from "./wb-resources-performance.ts";
import type { ItemKey, Readings } from "./wb-resources-performance.ts";
import type { DetailDisk, DetailFrame, DetailGpu, DetailInterface } from "./wb-machine-wire.d.ts";

const NO_PEAK = "No reading in the last hour";

/** One cell of the stat row: `value` is "—" and `why` says why when not known. */
export type Stat = { label: string; value: string; unit: string; why: string };

function percentText(n: number | null | undefined): string {
  return n == null ? DASH : String(Math.round(n));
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
