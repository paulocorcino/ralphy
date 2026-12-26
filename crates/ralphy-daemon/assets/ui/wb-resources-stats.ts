// The stat row of the Performance sub-tab: the numbers of the selected item under
// the large chart (ADR-0107 D14). Pure functions of the frames the tab keeps.
import { gigabytes, rateParts } from "./wb-machine-load.ts";
import { DASH, reasonText } from "./wb-machine-reason.ts";
import type { UnknownReason } from "./wb-machine-reason.ts";
import { gpuAt, sharesMemory } from "./wb-resources-gpu.ts";
import {
  diskOf,
  gpuIndex,
  hourData,
  interfaceOf,
  nameOf,
  volumesOf,
} from "./wb-resources-performance.ts";
import { momentTime, runningTime } from "./wb-time.ts";
import type { ItemKey, Readings } from "./wb-resources-performance.ts";
import type { DetailDisk, DetailFrame, DetailGpu, DetailInterface } from "./wb-machine-wire.d.ts";

/** One cell of the stat row: `value` is "—" and `why` says why when not known. */
export type Stat = {
  label: string;
  value: string;
  unit: string;
  why: string;
  /** The line under the value that explains it, or "". */
  note: string;
};

const NO_VOLUME = "No volume of this disk is known";
const count = (n: number) => n.toLocaleString("en-US");

type Why = UnknownReason | undefined;

// A cell, or "—" with `why` when `value` is not known.
function stat(label: string, value: string | null, unit: string, why?: Why): Stat {
  return value === null
    ? { label, value: DASH, unit: "", why: reasonText(why), note: "" }
    : { label, value, unit, why: "", note: "" };
}

// `cell` with the line that explains it; the line stays when the value is not known.
const noted = (cell: Stat, note: string): Stat => ({ ...cell, note });

function percentStat(label: string, percent: number | null | undefined, why: Why): Stat {
  return stat(label, percent == null ? null : String(Math.round(percent)), "%", why);
}

function sizeStat(label: string, bytes: number | null | undefined, why?: Why): Stat {
  return stat(label, bytes == null ? null : gigabytes(bytes), "GB", why);
}

function rateStat(label: string, bytes: number | null, why: Why): Stat {
  if (bytes === null) return stat(label, null, "", why);
  const [value, unit] = rateParts(bytes);
  return stat(label, value, unit);
}

// "Highest in the last hour: 62 %", of the daemon's hour and the page's readings, or "".
function highestText(item: "cpu" | "memory", readings: Readings): string {
  const [, values] = hourData(item, readings);
  const known = (values ?? []).filter((v): v is number => v !== null);
  if (known.length === 0) return "";
  return `Highest in the last hour: ${Math.round(Math.max(...known))} %`;
}

// "Since 15 Dec, 15:35", from when the frame was read, or "".
function sinceText(frame: DetailFrame, seconds: number | null): string {
  if (seconds === null || frame.at == null) return "";
  return `Since ${momentTime(frame.at - seconds * 1000, frame.at)}`;
}

// Processes with their threads, and up time; both not known when the read failed.
function uptimeStats(frame: DetailFrame): Stat[] {
  const up = frame.uptime;
  if (up == null) {
    const why = frame.unknown?.uptime;
    return ["Processes", "Up time"].map((label) => stat(label, null, "", why));
  }
  const { processes, seconds, threads } = up;
  const total = threads === null ? "" : `${count(threads)} threads in total`;
  const running = processes === null ? null : count(processes);
  const ran = seconds === null ? null : runningTime(seconds);
  return [
    noted(stat("Processes", running, "", up.unknown.processes), total),
    noted(stat("Up time", ran, "", up.unknown.seconds), sinceText(frame, seconds)),
  ];
}

function cpuStats(frame: DetailFrame, readings: Readings): Stat[] {
  const highest = highestText("cpu", readings);
  return [
    noted(percentStat("CPU in use", frame.cpu, frame.unknown?.cpu), highest),
    ...uptimeStats(frame),
  ];
}

// What programs were promised (Windows), or swap (Linux, macOS); none when neither is sent.
function beyondMemory(frame: DetailFrame): Stat[] {
  const { commit, swap, unknown } = frame;
  if (commit != null) {
    const note = `Of ${gigabytes(commit.limit)} GB, RAM and page file`;
    return [noted(sizeStat("Reserved memory", commit.used), note)];
  }
  if (swap != null) {
    return [noted(sizeStat("Swap", swap.used), `Of ${gigabytes(swap.total)} GB`)];
  }
  if (unknown?.commit !== undefined) return [sizeStat("Reserved memory", null, unknown.commit)];
  return unknown?.swap === undefined ? [] : [sizeStat("Swap", null, unknown.swap)];
}

function memoryStats(frame: DetailFrame, readings: Readings): Stat[] {
  const m = frame.memory;
  const whole = m == null ? "" : `Of ${gigabytes(m.total)} GB`;
  const note = [whole, highestText("memory", readings)].filter((part) => part !== "").join(". ");
  return [noted(sizeStat("In use", m?.used, frame.unknown?.memory), note), ...beyondMemory(frame)];
}

// The free space of each volume on the disk; one cell that says why when none is known.
function freeStats(frame: DetailFrame, disk: DetailDisk): Stat[] {
  const volumes = volumesOf(frame, disk);
  if (volumes.length > 0) {
    return volumes.map((v) => {
      const free = sizeStat(`Free on ${v.mount}`, v.free, v.unknown.free);
      return noted(free, v.total === null ? "" : `Of ${gigabytes(v.total)} GB`);
    });
  }
  const why = frame.unknown?.volumes;
  const none = sizeStat("Free", null, why);
  return [why === undefined ? { ...none, why: NO_VOLUME } : none];
}

function diskStats(frame: DetailFrame, disk: DetailDisk): Stat[] {
  return [
    percentStat("Busy", disk.busy, disk.unknown.busy),
    rateStat("Read", disk.read, disk.unknown.read),
    rateStat("Write", disk.write, disk.unknown.write),
    ...freeStats(frame, disk),
  ];
}

function interfaceStats(i: DetailInterface): Stat[] {
  return [
    rateStat("Received", i.received, i.unknown.received),
    rateStat("Sent", i.sent, i.unknown.sent),
  ];
}

function videoMemoryStat(gpu: DetailGpu): Stat {
  const { memory_used: used, memory_total: total } = gpu;
  if (sharesMemory(gpu)) {
    const note = "This GPU uses the memory of the computer";
    return noted(stat("Video memory", "Shared", ""), note);
  }
  const note = total === null ? "" : `Of ${gigabytes(total)} GB`;
  return noted(sizeStat("Video memory", used, gpu.unknown.memory_used), note);
}

/** The stat row of `item` from the last frame. */
export function stats(item: ItemKey, readings: Readings): Stat[] {
  const frame = readings.frames.at(-1);
  if (frame === undefined) return [];
  if (item === "cpu") return cpuStats(frame, readings);
  if (item === "memory") return memoryStats(frame, readings);
  if (item.startsWith("gpu:")) {
    const gpu = gpuAt(frame, gpuIndex(item));
    if (gpu === undefined) return [];
    return [percentStat("GPU in use", gpu.busy, gpu.unknown.busy), videoMemoryStat(gpu)];
  }
  const name = nameOf(item);
  const disk = item.startsWith("disk:") ? diskOf(frame, name) : undefined;
  if (disk !== undefined) return diskStats(frame, disk);
  const i = interfaceOf(frame, name);
  return i === undefined ? [] : interfaceStats(i);
}
