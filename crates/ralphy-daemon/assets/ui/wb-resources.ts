/* ---------------------------------------------------------------------------
   The Resources tab of a machine: an Alpine component on the
   `.resources-tab` element (ADR-0107 D7, D14; ADR-0073 D2).

   One tab per machine, with the id `resources:<daemon key>`; the store
   `machine` asks for it ("Expand", wb-machine-store.ts). The component shows
   the active Resources tab: its sub-tabs and the Performance list of CPU and
   memory, each with a sparkline. The numbers and the last readings are the
   store's; the component keeps only what the operator chose, by machine.
   Its charts are drawn through `wb-chart.ts`, the one module that knows
   uPlot.

   `main.ts` registers it.
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import { liveChartDeps, sparkline } from "./wb-chart.ts";
import type { Chart, ChartData, ChartDeps, SeriesSpec } from "./wb-chart.ts";
import {
  RESOURCES_TAB,
  cpuPercent,
  gigabytes,
  memoryPercent,
  reasonText,
} from "./wb-machine-store.ts";
import type { MeterEntry, Recent } from "./wb-machine-store.ts";

/** The sub-tabs of a Resources tab. */
export type SubTab = "performance" | "top" | "ports";

/** The items of the Performance list. */
export type ItemKey = "cpu" | "memory";

/** One sub-tab button. */
type SubTabButton = { key: SubTab; label: string; on: boolean; unavailable: boolean };

/** One item of the Performance list, as its row shows it. */
export type ResourceItem = {
  key: ItemKey;
  label: string;
  /** The percentage, or "—". */
  value: string;
  /** A second line of numbers, or "". */
  detail: string;
  /** Why the value is not known, or "". */
  why: string;
  selected: boolean;
  spark: SeriesSpec;
  data: ChartData;
};

/** What the operator chose in the tab of one machine. */
type MachineView = { sub: SubTab; item: ItemKey };

const DASH = "—";
const SUB_TABS: { key: SubTab; label: string }[] = [
  { key: "performance", label: "Performance" },
  { key: "top", label: "Top consumers" },
  { key: "ports", label: "Ports" },
];
const CPU_SPARK: SeriesSpec = { stroke: "--console-text", fill: "--console-bg" };
const MEMORY_SPARK: SeriesSpec = { stroke: "--info", fill: "--surface" };

function percentText(percent: number | null): string {
  return percent === null ? DASH : `${percent} %`;
}

function cpuItem(entry: MeterEntry, recent: Recent): Omit<ResourceItem, "selected"> {
  const cpu = cpuPercent(entry);
  return {
    key: "cpu",
    label: "CPU",
    value: percentText(cpu),
    detail: "",
    why: cpu === null ? reasonText(entry.unknown.cpu) : "",
    spark: CPU_SPARK,
    data: [recent.at, recent.cpu],
  };
}

function memoryItem(entry: MeterEntry, recent: Recent): Omit<ResourceItem, "selected"> {
  const m = entry.memory;
  return {
    key: "memory",
    label: "Memory",
    value: percentText(memoryPercent(entry)),
    detail: m === null ? "" : `${gigabytes(m.used)} of ${gigabytes(m.total)} GB`,
    why: m === null ? reasonText(entry.unknown.memory) : "",
    spark: MEMORY_SPARK,
    data: [recent.at, recent.memory],
  };
}

// Plain arrays for the chart: Alpine hands the markup a proxy of each item.
function plain(data: ChartData): ChartData {
  const [at, ...series] = data;
  return [[...at], ...series.map((s) => [...s])];
}

export function wbResources(chartDeps: ChartDeps = liveChartDeps) {
  // The sparkline of each holder; out of Alpine's reach, which would proxy uPlot.
  const sparks = new WeakMap<HTMLElement, Chart>();
  return component([], {
    /** What the operator chose, by daemon key. */
    views: emptyRecord<MachineView>(),

    /** The daemon key of the active Resources tab, or null when another tab is active. */
    machineKey(): string | null {
      const active = this.$store.tabs.active;
      return active.startsWith(RESOURCES_TAB) ? active.slice(RESOURCES_TAB.length) : null;
    },
    shown() {
      return this.machineKey() !== null;
    },
    viewOf(key: string): MachineView {
      return this.views[key] ?? { sub: "performance", item: "cpu" };
    },
    choose(change: Partial<MachineView>) {
      const key = this.machineKey();
      if (key !== null) this.views = { ...this.views, [key]: { ...this.viewOf(key), ...change } };
    },

    // ---- the toolbar ----
    subTabs(): SubTabButton[] {
      const key = this.machineKey();
      const sub = key === null ? "performance" : this.viewOf(key).sub;
      // Top consumers and Ports come later; they show, and cannot be chosen.
      return SUB_TABS.map((t) => ({
        ...t,
        on: t.key === sub,
        unavailable: t.key !== "performance",
      }));
    },
    setSubTab(sub: SubTab) {
      if (sub === "performance") this.choose({ sub });
    },
    performanceShown() {
      const key = this.machineKey();
      return key !== null && this.viewOf(key).sub === "performance";
    },

    // ---- the Performance list ----
    items(): ResourceItem[] {
      const key = this.machineKey();
      const entry = key === null ? undefined : this.$store.machine.entries[key];
      if (key === null || entry?.state !== "live") return [];
      const recent = this.$store.machine.recent(key);
      const chosen = this.viewOf(key).item;
      return [cpuItem(entry, recent), memoryItem(entry, recent)].map((item) => ({
        ...item,
        selected: item.key === chosen,
      }));
    },
    select(item: ItemKey) {
      this.choose({ item });
    },
    // The sparkline of a row, made once per holder and fed on each reading.
    drawSpark(holder: HTMLElement, item: ResourceItem) {
      let chart = sparks.get(holder);
      if (chart === undefined) {
        chart = sparkline(holder, item.spark, chartDeps);
        sparks.set(holder, chart);
      }
      chart.update(plain(item.data));
    },
  });
}
