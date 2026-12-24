/* ---------------------------------------------------------------------------
   The load of each machine the page shows: the Alpine store `machine`
   (ADR-0107 D10, D14).

   The store is the one owner of this fact on the page. It holds one
   `machine` channel of the page socket at the `meter` level, opened by the
   first header that shows a meter (`watch`), and the last entry of each
   daemon the `machine.meter` frame names. It keeps which load summary is
   open, by daemon, and the last readings of each daemon for the
   sparklines of the Resources tab (`wb-resources.ts`). An open summary
   holds a `detail` channel of its machine on the `summary` view, for the
   fullest disk and the network. "Expand" in the summary, and an attention
   request of a machine, ask for the Resources tab of its machine. The header meter
   (`wb-machine-meter.part.html`) and the load summary
   (`wb-machine-summary.part.html`) read it with the header
   `g` of their `x-for`: they are no component, because a component's
   scope does not see the `x-for` names around it (markup_bindings).

   `main.ts` registers it as `machine`. `machineStore` builds it without
   Alpine, so `node --test` can test it (ADR-0073 D3, D6).
   --------------------------------------------------------------------------- */
import { emptyRecord } from "./wb-alpine.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFleet } from "./wb-fleet.ts";
import type { Group } from "./wb-fleet.ts";
import type { CanvasTab } from "./wb-shell-types.d.ts";
import type { Messages } from "./wb-messages.ts";
import type { DetailFrame, DetailInterface, DetailVolume } from "./wb-machine-wire.d.ts";

/** Why a value is not known: the reason words of `machine/wire.rs`. */
export type UnknownReason =
  | "not_allowed"
  | "timed_out"
  | "not_supported"
  | "failed"
  | "first_reading";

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

/** The payload of a `machine.meter` frame. */
export type MeterFrame = { daemons: MeterEntry[] };

/** The level of a bar: plain, `is-warn`, `is-high`, or `is-unknown` for no value. */
export type BarLevel = "" | "is-warn" | "is-high" | "is-unknown";

/** One row of the load summary. */
export type SummaryRow = {
  key: MeterPart | "disk" | "network";
  label: string;
  level: BarLevel;
  /** The `:style` of the bar's fill. */
  fill: string;
  /** The percentage, or "—". */
  value: string;
  /** The amount (`6.0 of 16.0 GB`), or "". */
  detail: string;
  /** Why the value is not known, or "". */
  why: string;
  /** `is-text` for a row with no bar. */
  cls?: string;
};

/** The last readings of one daemon, oldest first: the time in seconds and two percentages. */
export type Recent = { at: number[]; cpu: (number | null)[]; memory: (number | null)[] };

/** What `main.ts` gives the store. */
export type MachineStoreDeps = {
  /** The door for operator messages. */
  messages: Messages;
};

const WARN_AT = 80;
const HIGH_AT = 95;
const GIB = 1024 ** 3;
/** The text of a value that is not known. */
export const DASH = "—";
const RATE_UNITS = ["B/s", "KB/s", "MB/s", "GB/s"];
/** The readings a sparkline shows: 5 minutes of the meter's 5 s. */
const RECENT_READINGS = 60;
/** The start of the id of a Resources tab; the daemon key follows it. */
export const RESOURCES_TAB = "resources:";

/** The level of a bar for `percent`; `null` is a value that is not known. */
export function barLevel(percent: number | null): BarLevel {
  if (percent === null) return "is-unknown";
  if (percent >= HIGH_AT) return "is-high";
  if (percent >= WARN_AT) return "is-warn";
  return "";
}

/** The words for a reason, as the tooltip and the summary give it. */
export function reasonText(reason: UnknownReason | undefined): string {
  switch (reason) {
    case "not_allowed":
      return "Not allowed by the system";
    case "timed_out":
      return "The system did not answer in time";
    case "not_supported":
      return "Not given by this system";
    case "failed":
      return "The read failed";
    case "first_reading":
      return "Waiting for the second reading";
    case undefined:
      return "Not known";
    default: {
      const word: never = reason;
      return String(word);
    }
  }
}

/** The whole percentage of `used` in `whole`, at most 100. */
function percentOf(used: number, whole: number): number {
  return whole > 0 ? Math.min(100, Math.round((used / whole) * 100)) : 0;
}

/** Bytes as GB of 1024³ bytes, with one decimal. */
export function gigabytes(bytes: number): string {
  return (bytes / GIB).toFixed(1);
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

function amountText(used: number, whole: number): string {
  return `${gigabytes(used)} of ${gigabytesText(whole)}`;
}

// Bytes with their unit: `16.0 GB`.
function gigabytesText(bytes: number): string {
  return `${gigabytes(bytes)} GB`;
}

// A summary row of a value that is known.
function knownRow(
  key: SummaryRow["key"],
  label: string,
  percent: number,
  detail: string,
): SummaryRow {
  const level = barLevel(percent);
  return { key, label, level, fill: `width: ${percent}%`, value: `${percent} %`, detail, why: "" };
}

// A summary row of a value that is not known.
function unknownRow(key: MeterPart, label: string, entry: MeterEntry): SummaryRow {
  const why = reasonText(entry.unknown[key]);
  return { key, label, level: "is-unknown", fill: "", value: DASH, detail: "", why };
}

// The row of an amount, or none when the daemon sends neither it nor its reason.
function amountRow(
  entry: MeterEntry,
  key: MeterPart,
  label: string,
  amount: Amount | null,
): SummaryRow[] {
  if (amount !== null) {
    const detail = amountText(amount.used, amount.total);
    return [knownRow(key, label, percentOf(amount.used, amount.total), detail)];
  }
  return entry.unknown[key] === undefined ? [] : [unknownRow(key, label, entry)];
}

// The volume with the largest share used, among those with both numbers.
function fullestVolume(volumes: DetailVolume[]) {
  let fullest: { mount: string; free: number; percent: number } | null = null;
  for (const v of volumes) {
    if (v.total === null || v.free === null) continue;
    const percent = percentOf(v.total - v.free, v.total);
    if (fullest === null || percent > fullest.percent) {
      fullest = { mount: v.mount, free: v.free, percent };
    }
  }
  return fullest;
}

// The row of the fullest disk, or none before the first read.
function diskRow(frame: DetailFrame): SummaryRow[] {
  const fullest = fullestVolume(frame.volumes ?? []);
  if (fullest !== null) {
    const label = `Disk ${fullest.mount}`;
    return [knownRow("disk", label, fullest.percent, `${gigabytesText(fullest.free)} free`)];
  }
  const why = frame.unknown?.volumes;
  if (why === undefined) return [];
  return [
    {
      key: "disk",
      label: "Disk",
      level: "is-unknown",
      fill: "",
      value: DASH,
      detail: "",
      why: reasonText(why),
    },
  ];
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
  const why =
    frame.network === null ? reasonText(frame.unknown?.network) : sent.why || received.why;
  const value = upDownText(sent.value, received.value);
  return [
    {
      key: "network",
      label: "Network",
      level: "",
      fill: "",
      value,
      detail: "",
      why,
      cls: "is-text",
    },
  ];
}

/** The rows of the load summary: CPU, memory, and commit or swap when sent. */
export function summaryRows(entry: MeterEntry): SummaryRow[] {
  const cpu = cpuPercent(entry);
  const commit = entry.commit && { used: entry.commit.used, total: entry.commit.limit };
  return [
    cpu === null ? unknownRow("cpu", "CPU", entry) : knownRow("cpu", "CPU", cpu, ""),
    ...amountRow(entry, "memory", "Memory", entry.memory),
    ...amountRow(entry, "commit", "Commit", commit),
    ...amountRow(entry, "swap", "Swap", entry.swap),
  ];
}

// A WSL group's load is that of the WSL virtual machine, not of Windows.
function wslPrefix(g: Group): string {
  return g.environment.startsWith("WSL") ? "WSL virtual machine · " : "";
}

/** The Resources tab of the header `g`'s machine. */
export function resourcesTab(g: Group): CanvasTab {
  return {
    id: RESOURCES_TAB + g.key,
    kind: "resources",
    title: `Resources · ${WBFleet.groupLabel(g)}`,
    icon: "bi bi-activity",
    closable: true,
  };
}

// The reading of `entry` added to `ring`, which keeps the last `RECENT_READINGS`.
function remember(ring: Recent, entry: MeterEntry) {
  if (entry.at === null || ring.at.at(-1) === entry.at / 1000) return;
  ring.at.push(entry.at / 1000);
  ring.cpu.push(cpuPercent(entry));
  ring.memory.push(memoryPercent(entry));
  if (ring.at.length <= RECENT_READINGS) return;
  ring.at.shift();
  ring.cpu.shift();
  ring.memory.shift();
}

// The Resources tab of `daemon` (null: this daemon), when the page shows its machine.
function resourcesTabOf(daemon: string | null): CanvasTab | null {
  const key = daemon ?? "local";
  const group = window.Alpine.store("projects")
    .fleetGroups()
    .find((g) => g.key === key);
  return group === undefined ? null : resourcesTab(group);
}

export function machineStore(_deps: MachineStoreDeps) {
  // The page's one `machine` channel, once a header asked for it.
  let meterSub: { close: () => void } | null = null;
  // The `detail` channel of each open summary, by daemon key.
  const summarySubs = new Map<string, { close: () => void }>();
  // Not reactive: the readings change with `entries`, which the views read.
  const rings = new Map<string, Recent>();
  return {
    /** The last entry of each daemon, by daemon id. */
    entries: emptyRecord<MeterEntry>(),
    /** Whether the load summary of a daemon is open, by daemon id. */
    opened: emptyRecord<boolean>(),
    /** The last `summary` frame of each daemon whose summary is open. */
    summaries: emptyRecord<DetailFrame>(),

    // `workbench:machine-open` (the attention rows) opens the Resources tab of that machine.
    init() {
      window.addEventListener("workbench:machine-open", (e) => {
        const tab = resourcesTabOf(e.detail.daemon);
        if (tab !== null) sendWindow(window, "workbench:tab-open", { tab });
      });
    },

    // Open the page's `machine` channel at the `meter` level, once: each
    // header's meter asks when it is built.
    watch() {
      if (meterSub !== null) return;
      meterSub = window.WBDaemon.subscribeMachine("meter", (frame) => {
        this.take(frame);
      });
    },
    // A `machine.meter` frame names every daemon that has a meter now.
    take(frame: MeterFrame) {
      const next = emptyRecord<MeterEntry>();
      for (const entry of frame.daemons) {
        next[entry.daemon] = entry;
        const ring = rings.get(entry.daemon) ?? { at: [], cpu: [], memory: [] };
        rings.set(entry.daemon, ring);
        remember(ring, entry);
      }
      this.entries = next;
      this.closeGone();
    },
    // Close the summary of each header the page no longer shows.
    closeGone() {
      const shown = new Set(
        window.Alpine.store("projects")
          .fleetGroups()
          .map((g) => g.key),
      );
      for (const key of summarySubs.keys()) if (!shown.has(key)) this.closeSummary(key);
    },
    /** A copy of the last readings of `daemon`; read with its entry, so a view follows both. */
    recent(daemon: string): Recent {
      const ring = this.entries[daemon] === undefined ? undefined : rings.get(daemon);
      return {
        at: [...(ring?.at ?? [])],
        cpu: [...(ring?.cpu ?? [])],
        memory: [...(ring?.memory ?? [])],
      };
    },
    /** The entry of the header `g`'s daemon when it is live; the local key is `local`. */
    entryOf(g: Group): MeterEntry | null {
      const entry = this.entries[g.key];
      return entry?.state === "live" ? entry : null;
    },

    // ---- the header meter: two bars and the tooltip ----
    meterShown(g: Group) {
      return this.entryOf(g) !== null;
    },
    // The word of a peer that is not connected; an unsupported peer has none.
    disconnectedShown(g: Group) {
      return this.entries[g.key]?.state === "disconnected";
    },
    meterTitle(g: Group) {
      const entry = this.entryOf(g);
      return entry === null ? "" : wslPrefix(g) + meterTitle(entry);
    },
    summaryTitle(g: Group) {
      return wslPrefix(g).replace(" · ", "");
    },
    cpuLevel(g: Group) {
      const entry = this.entryOf(g);
      return entry === null ? "" : barLevel(cpuPercent(entry));
    },
    memoryLevel(g: Group) {
      const entry = this.entryOf(g);
      return entry === null ? "" : barLevel(memoryPercent(entry));
    },
    cpuFill(g: Group) {
      const entry = this.entryOf(g);
      return entry === null ? "" : fillHeight(cpuPercent(entry));
    },
    memoryFill(g: Group) {
      const entry = this.entryOf(g);
      return entry === null ? "" : fillHeight(memoryPercent(entry));
    },

    // ---- the load summary under the header ----
    summaryOpen(g: Group) {
      return this.opened[g.key] === true;
    },
    toggleSummary(g: Group) {
      const open = !this.summaryOpen(g);
      this.closeSummary(g.key);
      if (!open) return;
      this.opened = { ...this.opened, [g.key]: true };
      const daemon = g.key === "local" ? null : g.key;
      const sub = window.WBDaemon.subscribeMachineDetail(daemon, "summary", (frame) => {
        this.summaries = { ...this.summaries, [g.key]: frame };
      });
      summarySubs.set(g.key, sub);
    },
    closeSummary(key: string) {
      summarySubs.get(key)?.close();
      summarySubs.delete(key);
      const { [key]: _gone, ...kept } = this.summaries;
      this.summaries = kept;
      const { [key]: _was, ...still } = this.opened;
      this.opened = still;
    },
    summaryShown(g: Group) {
      return this.meterShown(g) && this.summaryOpen(g);
    },
    summaryRows(g: Group): SummaryRow[] {
      const entry = this.entryOf(g);
      if (entry === null) return [];
      const frame = this.summaries[g.key];
      const devices = frame?.state === "live" ? [...diskRow(frame), ...networkRow(frame)] : [];
      return [...summaryRows(entry), ...devices];
    },
    // "Expand": the Resources tab of this machine, opened once and brought to the front.
    expand(g: Group) {
      sendWindow(window, "workbench:tab-open", { tab: resourcesTab(g) });
    },
  };
}

/** The Alpine store `machine`. */
export type MachineStore = ReturnType<typeof machineStore>;
