// The load of one machine in numbers and words: the entry of the `meter` frames,
// the levels, the texts the views share, and the rows of the load summary
// (ADR-0107 D10, D14). Pure functions; `wb-machine-store.ts` holds the readings.
import { DASH, reasonText } from "./wb-machine-reason.ts";
import type { UnknownReason } from "./wb-machine-reason.ts";
import type { DetailFrame, DetailInterface, DetailVolume } from "./wb-machine-wire.d.ts";
import { gpuLines } from "./wb-resources-gpu.ts";
import type { GpuLine } from "./wb-resources-gpu.ts";

/** The parts of an entry that may be not known. */
type MeterPart = "cpu" | "memory" | "commit" | "swap";

/** An amount used of a whole, in bytes. */
export type Amount = { used: number; total: number };

/** The load of one machine (`Entry` in `machine/wire.rs`). */
export type MeterEntry = {
  /** The daemon id, or `local` for the machine of this daemon. */
  daemon: string;
  /** `disconnected` and `unsupported` carry no number: `at` and every value are null. */
  state: "live" | "disconnected" | "unsupported";
  /** When it was read, in ms since the epoch. */
  at: number | null;
  /** The busy share of the CPU, 0 to 100. */
  cpu: number | null;
  memory: Amount | null;
  commit: { used: number; limit: number } | null;
  swap: Amount | null;
  /** The reason of each `null` value the system did not give. */
  unknown: Partial<Record<MeterPart, UnknownReason>>;
};

/** The level of a bar: plain, `is-warn`, `is-high`, or `is-unknown` for no value. */
export type BarLevel = "" | "is-warn" | "is-high" | "is-unknown";

/** One row of the load summary. */
export type SummaryRow = {
  key: MeterPart | "disk" | `disk:${string}` | "network" | GpuLine["key"];
  /** The name of the row's icon, for `x-icon`. */
  icon: string;
  label: string;
  level: BarLevel;
  /** The `:style` of the bar's fill. */
  fill: string;
  /** The percentage, or "—". */
  value: string;
  /** The amount (`6.0 of 16.0 GB`), or "". */
  detail: string;
  /** What Windows promised to programs (`Reserved 33.2 of 40.5 GB`), or "". */
  reserved?: string;
  /** `is-warn` or `is-high` when the promised memory is near its limit. */
  reservedLevel?: BarLevel;
  /** The title of the row: a GPU's name, why the value is not known, or "". */
  title: string;
  /** `is-text` for a row with no bar. */
  cls?: string;
};

const WARN_AT = 80;
const HIGH_AT = 95;
/** The commit shares at which the daemon calls memory low, then short (`memory_state.rs`). */
const RESERVED_WARN_AT = 90;
const RESERVED_HIGH_AT = 95;
/** The disks the load summary shows before the operator asks for all. */
const SHOWN_DISKS = 3;
const GIB = 1024 ** 3;
const MIB = 1024 ** 2;
const RATE_UNITS = ["B/s", "KB/s", "MB/s", "GB/s"];

/** The level of a bar for `percent`; `null` is a value that is not known. */
export function barLevel(percent: number | null): BarLevel {
  if (percent === null) return "is-unknown";
  if (percent >= HIGH_AT) return "is-high";
  if (percent >= WARN_AT) return "is-warn";
  return "";
}

/** The whole percentage of `used` in `whole`, at most 100. */
function percentOf(used: number, whole: number): number {
  return whole > 0 ? Math.min(100, Math.round((used / whole) * 100)) : 0;
}

/** Bytes as GB of 1024³ bytes, with one decimal. */
export function gigabytes(bytes: number): string {
  return (bytes / GIB).toFixed(1);
}

/** Bytes of memory as a table cell shows them: `212 MB`, `1.2 GB`. */
export function memorySize(bytes: number): string {
  if (bytes >= GIB) return `${gigabytes(bytes)} GB`;
  if (bytes >= MIB) return `${Math.round(bytes / MIB)} MB`;
  return `${Math.round(bytes / 1024)} KB`;
}

/** Bytes per second as a number with one decimal and its unit, in steps of 1024. */
export function rateParts(bytes: number): [string, string] {
  let value = bytes;
  let step = 0;
  while (value >= 1024 && step < RATE_UNITS.length - 1) {
    value /= 1024;
    step += 1;
  }
  return [value.toFixed(1), RATE_UNITS[step] ?? "B/s"];
}

// A rate with its unit, or "—".
const rateOrDash = (n: number | null) => (n === null ? DASH : rateParts(n).join(" "));

/** Sent and received, as a row shows them: `↑ 4.0 KB/s · ↓ 8.0 KB/s`. */
export function upDownText(sent: number | null, received: number | null): string {
  return `↑ ${rateOrDash(sent)} · ↓ ${rateOrDash(received)}`;
}

/** The CPU share as a whole percentage, or `null`. */
export function cpuPercent(entry: MeterEntry): number | null {
  return entry.cpu === null ? null : Math.min(100, Math.round(entry.cpu));
}

/** The memory used as a whole percentage, or `null`. */
export function memoryPercent(entry: MeterEntry): number | null {
  return entry.memory === null ? null : percentOf(entry.memory.used, entry.memory.total);
}

/** The `:style` of a meter fill for `percent`. */
export function fillHeight(percent: number | null): string {
  return percent === null ? "" : `height: ${percent}%`;
}

// "— · why" for a value that is not known.
function dashWhy(entry: MeterEntry, part: MeterPart): string {
  return `${DASH} · ${reasonText(entry.unknown[part])}`;
}

/** The tooltip of the header meter: the exact numbers, in one line. */
export function meterTitle(entry: MeterEntry): string {
  const cpu = cpuPercent(entry);
  const cpuText = cpu === null ? dashWhy(entry, "cpu") : `${cpu} %`;
  const m = entry.memory;
  const memoryText = m === null ? dashWhy(entry, "memory") : amountText(m.used, m.total);
  return `CPU ${cpuText} · Memory ${memoryText}`;
}

/** `6.0 of 16.0 GB`. */
export function amountText(used: number, whole: number): string {
  return `${gigabytes(used)} of ${gigabytesText(whole)}`;
}

// Bytes with their unit: `16.0 GB`.
function gigabytesText(bytes: number): string {
  return `${gigabytes(bytes)} GB`;
}

const ICONS: Record<"cpu" | "memory" | "swap" | "disk" | "network" | "gpu", string> = {
  cpu: "cpu",
  memory: "memory-stick",
  swap: "arrow-left-right",
  disk: "hard-drive",
  network: "ethernet-port",
  gpu: "gpu",
};

type RowHead = Pick<SummaryRow, "key" | "icon" | "label">;

// A summary row of a value that is known.
function knownRow(head: RowHead, percent: number, detail: string): SummaryRow {
  const fill = `width: ${percent}%`;
  return { ...head, level: barLevel(percent), fill, value: `${percent} %`, detail, title: "" };
}

// A summary row of a value that is not known.
function unknownRow(head: RowHead, title: string): SummaryRow {
  return { ...head, level: "is-unknown", fill: "", value: DASH, detail: "", title };
}

// The row of an amount, or none when the daemon sends neither it nor its reason.
function amountRow(
  entry: MeterEntry,
  key: "memory" | "swap",
  label: string,
  amount: Amount | null,
): SummaryRow[] {
  const head = { key, icon: ICONS[key], label };
  if (amount !== null) {
    const detail = amountText(amount.used, amount.total);
    return [knownRow(head, percentOf(amount.used, amount.total), detail)];
  }
  const why = entry.unknown[key];
  return why === undefined ? [] : [unknownRow(head, reasonText(why))];
}

/** The level of the memory promised to programs, at the limits of the memory warning. */
function reservedLevel(used: number, limit: number): BarLevel {
  const percent = limit > 0 ? (used / limit) * 100 : 0;
  if (percent >= RESERVED_HIGH_AT) return "is-high";
  return percent >= RESERVED_WARN_AT ? "is-warn" : "";
}

// The memory row; on Windows it also says how much is promised to programs.
function memoryRow(entry: MeterEntry): SummaryRow[] {
  const rows = amountRow(entry, "memory", "Memory", entry.memory);
  const commit = entry.commit;
  if (commit === null) return rows;
  return rows.map((row) => ({
    ...row,
    reserved: `Reserved ${amountText(commit.used, commit.limit)}`,
    reservedLevel: reservedLevel(commit.used, commit.limit),
  }));
}

function cpuRow(entry: MeterEntry): SummaryRow {
  const cpu = cpuPercent(entry);
  const head = { key: "cpu", icon: ICONS.cpu, label: "CPU" } as const;
  return cpu === null ? unknownRow(head, reasonText(entry.unknown.cpu)) : knownRow(head, cpu, "");
}

// The share used of a volume, or `null` when a number is not known.
function volumePercent(v: DetailVolume): number | null {
  return v.total === null || v.free === null ? null : percentOf(v.total - v.free, v.total);
}

// The `SHOWN_DISKS` fullest volumes in the order of the daemon, so that a row
// keeps its place; a volume that is not known counts as the least full.
function fullestVolumes(volumes: DetailVolume[]): DetailVolume[] {
  const byShare = volumes.toSorted((a, b) => (volumePercent(b) ?? -1) - (volumePercent(a) ?? -1));
  const kept = new Set(byShare.slice(0, SHOWN_DISKS));
  return volumes.filter((v) => kept.has(v));
}

function volumeRow(v: DetailVolume): SummaryRow {
  const head = { key: `disk:${v.mount}`, icon: ICONS.disk, label: `Disk ${v.mount}` } as const;
  const percent = volumePercent(v);
  if (percent === null || v.free === null) {
    return unknownRow(head, reasonText(v.unknown.free ?? v.unknown.total));
  }
  return knownRow(head, percent, `${gigabytesText(v.free)} free`);
}

// The rows of the disks, or none before the first read.
function diskRows(frame: DetailFrame, allDisks: boolean): SummaryRow[] {
  const volumes = frame.volumes ?? [];
  const shown = allDisks ? volumes : fullestVolumes(volumes);
  if (shown.length > 0) return shown.map((v) => volumeRow(v));
  const why = frame.unknown?.volumes;
  const head = { key: "disk", icon: ICONS.disk, label: "Disk" } as const;
  return why === undefined ? [] : [unknownRow(head, reasonText(why))];
}

/** The text of the button that shows or hides the other disks, or "" when there are none. */
export function moreDisksText(frame: DetailFrame | undefined, allDisks: boolean): string {
  const more = (frame?.volumes ?? []).length - SHOWN_DISKS;
  if (more <= 0) return "";
  if (allDisks) return "Fewer disks";
  return more === 1 ? "+1 disk" : `+${more} disks`;
}

// The rows of the GPUs: a bar for each, or one dash row with the reason there is none.
function gpuRows(frame: DetailFrame): SummaryRow[] {
  return gpuLines(frame).map((g) => {
    const head = { key: g.key, icon: ICONS.gpu, label: g.label };
    const title = [g.model, g.why].filter((part) => part !== "").join(" · ");
    if (g.busy === null) return unknownRow(head, title);
    const memory = g.used !== null && g.total !== null ? amountText(g.used, g.total) : "";
    return { ...knownRow(head, percentOf(g.busy, 100), memory), title };
  });
}

/** The sum of one rate of every interface; unknown when one of them is. */
export function networkSum(list: DetailInterface[], key: "sent" | "received") {
  let sum = 0;
  for (const i of list) {
    const value = i[key];
    if (value === null) return { value: null, why: reasonText(i.unknown[key]) };
    sum += value;
  }
  return { value: sum, why: "" };
}

// The network row: every interface, sent and received, with no bar.
function networkRow(frame: DetailFrame): SummaryRow[] {
  if (frame.network === undefined) return [];
  const list = frame.network ?? [];
  const sent = networkSum(list, "sent");
  const received = networkSum(list, "received");
  const title =
    frame.network === null ? reasonText(frame.unknown?.network) : sent.why || received.why;
  const value = upDownText(sent.value, received.value);
  return [
    {
      key: "network",
      icon: ICONS.network,
      label: "Network",
      level: "",
      fill: "",
      value,
      detail: "",
      title,
      cls: "is-text",
    },
  ];
}

/**
 * The rows of the load summary, from the meter's `entry` and the `summary` frame, if any;
 * `allDisks` shows every disk, not only the fullest.
 */
export function summaryRows(
  entry: MeterEntry,
  frame: DetailFrame | undefined,
  allDisks: boolean,
): SummaryRow[] {
  const live = frame?.state === "live" ? frame : null;
  return [
    cpuRow(entry),
    ...memoryRow(entry),
    ...(live === null ? [] : gpuRows(live)),
    ...amountRow(entry, "swap", "Swap", entry.swap),
    ...(live === null ? [] : [...networkRow(live), ...diskRows(live, allDisks)]),
  ];
}
