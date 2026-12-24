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
import type { DetailFrame } from "./wb-machine-wire.d.ts";
import {
  barLevel,
  cpuPercent,
  diskRow,
  fillHeight,
  gpuRows,
  memoryPercent,
  meterTitle,
  networkRow,
  summaryRows,
} from "./wb-machine-load.ts";
import type { MeterEntry, SummaryRow } from "./wb-machine-load.ts";

/** The payload of a `machine.meter` frame. */
export type MeterFrame = { daemons: MeterEntry[] };

/** The last readings of one daemon, oldest first: the time in seconds and two percentages. */
export type Recent = { at: number[]; cpu: (number | null)[]; memory: (number | null)[] };

/** What `main.ts` gives the store. */
export type MachineStoreDeps = {
  /** The door for operator messages. */
  messages: Messages;
};

/** The readings a sparkline shows: 5 minutes of the meter's 5 s. */
const RECENT_READINGS = 60;
/** The start of the id of a Resources tab; the daemon key follows it. */
export const RESOURCES_TAB = "resources:";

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
      const devices =
        frame?.state === "live" ? [...diskRow(frame), ...networkRow(frame), ...gpuRows(frame)] : [];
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
