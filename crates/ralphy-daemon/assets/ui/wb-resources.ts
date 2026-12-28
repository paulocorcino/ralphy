/* ---------------------------------------------------------------------------
   The Resources tab of a machine: an Alpine component on the
   `.resources-tab` element (ADR-0107 D7, D14; ADR-0073 D2).

   One tab per machine, with the id `resources:<daemon key>`; the store
   `machine` asks for it ("Expand", wb-machine-store.ts). The component shows
   the active Resources tab: its sub-tabs, the Performance list of CPU,
   memory, each disk and each interface with a sparkline, and the large chart
   of the selected item (`wb-resources-performance.ts`) with its stat row
   (`wb-resources-stats.ts`). CPU and
   memory in the list are the store's meter; the rest comes from the `detail`
   channel the component holds for the active tab, on the view of its
   sub-tab. It keeps what the operator chose, by machine. Its charts are
   drawn through `wb-chart.ts`, the one module that knows uPlot.

   `main.ts` registers it for the desk; `detached-resources-main.ts` registers
   it for the window of one machine, where Detach moves the tab
   (ADR-0107 D14, `wb-resources-window.ts`).
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import { liveChartDeps, sparkline, timeChart } from "./wb-chart.ts";
import type { Chart, ChartData, ChartDeps, SeriesSpec } from "./wb-chart.ts";
import { cpuPercent, memoryPercent } from "./wb-machine-load.ts";
import type { MeterEntry } from "./wb-machine-load.ts";
import { DASH, reasonText } from "./wb-machine-reason.ts";
import { RESOURCES_TAB } from "./wb-machine-store.ts";
import type { Recent } from "./wb-machine-store.ts";
import type {
  DetailFrame,
  DetailView,
  NotPortsFrame,
  PortsFrame,
  TopSort,
} from "./wb-machine-wire.d.ts";
import { gigabytes } from "./wb-number.ts";
import {
  deviceRows,
  framesIn,
  headOf,
  keep,
  largeChart,
  moreInterfaces,
  rangeShown,
  rangesOf,
} from "./wb-resources-performance.ts";
import type {
  ItemKey,
  ListChoice,
  RangeButton,
  RangeKey,
  Readings,
} from "./wb-resources-performance.ts";
import { coreRows, hasCores } from "./wb-resources-cores.ts";
import type { CoreRow } from "./wb-resources-cores.ts";
import type { Fact } from "./wb-resources-network.ts";
import { facts, stats } from "./wb-resources-stats.ts";
import type { Stat } from "./wb-resources-stats.ts";
import { FIRST_VIEW } from "./wb-resources-window.ts";
import type { MachineView, SubTab } from "./wb-resources-window.ts";

export type { ItemKey } from "./wb-resources-performance.ts";

/** One sub-tab button. */
type SubTabButton = { key: SubTab; label: string; on: boolean };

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

/** One button of Total and Each core. */
type CoreMode = { each: boolean; label: string; cls: string };

/** The `detail` channel of the active tab, and its machine. */
type Held = {
  key: string;
  sub: { setView: (view: DetailView) => void; setSort: (sort: TopSort) => void; close: () => void };
};

const SUB_TABS: { key: SubTab; label: string }[] = [
  { key: "performance", label: "Performance" },
  { key: "top", label: "Top consumers" },
  { key: "ports", label: "Ports" },
];
// The view each sub-tab holds (ADR-0107 D10).
const SUB_TAB_VIEW: Record<SubTab, DetailView> = {
  performance: "performance",
  top: "top",
  ports: "ports",
};
// How often each sub-tab's data comes (ADR-0107 D8).
const EVERY: Record<SubTab, string> = {
  performance: "Every 1 s",
  top: "Every 5 s",
  ports: "Every 10 s",
};
const NO_READINGS: Readings = { frames: [], history: null };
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

/** The window of one machine: its daemon key, its first view, and who hears each choice. */
export type OwnWindow = {
  key: string;
  view: MachineView;
  chose: (view: MachineView) => void;
};

// Plain arrays for the chart: Alpine hands the markup a proxy of each item.
function plain(data: ChartData): ChartData {
  const [at, ...series] = data;
  return [[...at], ...series.map((s) => [...s])];
}

/** The component; `own` is the window of one machine, null on the desk. */
export function wbResources(chartDeps: ChartDeps = liveChartDeps, own: OwnWindow | null = null) {
  // The charts of each holder; out of Alpine's reach, which would proxy uPlot.
  const sparks = new Map<HTMLElement, Chart>();
  // Ends the small charts whose row left the page: uPlot holds a window listener.
  const endGone = () => {
    for (const [holder, chart] of sparks) {
      if (holder.isConnected) continue;
      chart.destroy();
      sparks.delete(holder);
    }
  };
  const large = new WeakMap<HTMLElement, { chart: Chart; specKey: string }>();
  // The frames kept of each machine; read after `latest`, so a view follows them.
  const readings = new Map<string, Readings>();
  let held: Held | null = null;
  return component([], {
    /** What the operator chose, by daemon key. */
    views: emptyRecord<MachineView>(),
    /** Whether a narrow tab shows the chosen item, not the list, by daemon key. */
    details: emptyRecord<boolean>(),
    /** Whether the list shows the interfaces with no address too, by daemon key. */
    allInterfaces: emptyRecord<boolean>(),
    /** The last `machine.detail` frame of each machine. */
    latest: emptyRecord<DetailFrame>(),
    /** The last `top` frame of each machine, for `wb-resources-top.ts`. */
    tops: emptyRecord<NotPortsFrame>(),
    /** The last `ports` frame of each machine, for `wb-resources-ports.ts`. */
    ports: emptyRecord<PortsFrame>(),

    /** The daemon key of the active Resources tab, or null when another tab is active. */
    machineKey(): string | null {
      if (own !== null) return own.key;
      const active = this.$store.tabs.active;
      return active.startsWith(RESOURCES_TAB) ? active.slice(RESOURCES_TAB.length) : null;
    },
    shown() {
      return this.machineKey() !== null;
    },
    viewOf(key: string): MachineView {
      return this.views[key] ?? own?.view ?? FIRST_VIEW;
    },
    choose(change: Partial<MachineView>) {
      const key = this.machineKey();
      if (key === null) return;
      const view = { ...this.viewOf(key), ...change };
      this.views = { ...this.views, [key]: view };
      own?.chose(view);
    },

    // ---- the `detail` channel: open while a Resources tab is active ----
    follow() {
      const key = this.machineKey();
      if (held !== null && held.key !== key) {
        held.sub.close();
        held = null;
      }
      if (key === null) return;
      // CPU and memory come from the meter, which a window of its own has no header to ask for.
      this.$store.machine.watch();
      const view = SUB_TAB_VIEW[this.viewOf(key).sub];
      if (held !== null) {
        held.sub.setView(view);
        return;
      }
      const daemon = key === "local" ? null : key;
      const sub = window.WBDaemon.subscribeMachineDetail(daemon, view, (frame) => {
        this.take(frame);
      });
      held = { key, sub };
    },
    take(frame: DetailFrame) {
      if (frame.view === "ports") {
        this.ports = { ...this.ports, [frame.daemon]: frame };
        return;
      }
      if (frame.view === "top") {
        this.tops = { ...this.tops, [frame.daemon]: frame };
        return;
      }
      readings.set(frame.daemon, keep(readings.get(frame.daemon) ?? NO_READINGS, frame));
      this.latest = { ...this.latest, [frame.daemon]: frame };
    },
    readingsOf(key: string): Readings {
      return this.latest[key] === undefined ? NO_READINGS : (readings.get(key) ?? NO_READINGS);
    },

    // ---- the toolbar ----
    subTabs(): SubTabButton[] {
      const key = this.machineKey();
      const sub = key === null ? "performance" : this.viewOf(key).sub;
      return SUB_TABS.map((t) => ({ ...t, on: t.key === sub }));
    },
    setSubTab(sub: SubTab) {
      this.choose({ sub });
    },
    performanceShown() {
      const key = this.machineKey();
      return key !== null && this.viewOf(key).sub === "performance";
    },
    topOn() {
      const key = this.machineKey();
      return key !== null && this.viewOf(key).sub === "top";
    },
    portsOn() {
      const key = this.machineKey();
      return key !== null && this.viewOf(key).sub === "ports";
    },
    sortTop(sort: TopSort) {
      held?.sub.setSort(sort);
    },
    // Detach: the tab moves to a window of its own, and comes back when that closes.
    detachShown() {
      return this.onDesk();
    },
    // The window of one machine has no desk: no console opens from it.
    onDesk() {
      return own === null;
    },
    detach() {
      const key = this.machineKey();
      if (key === null) return;
      this.$store.machine.detach(key, { ...this.viewOf(key) }, (view) => {
        this.views = { ...this.views, [key]: view };
      });
    },
    everyText() {
      const key = this.machineKey();
      return EVERY[key === null ? "performance" : this.viewOf(key).sub];
    },

    // ---- the Performance list ----
    items(): ResourceItem[] {
      const key = this.machineKey();
      const entry = key === null ? undefined : this.$store.machine.entries[key];
      if (key === null || entry?.state !== "live") return [];
      const recent = this.$store.machine.recent(key);
      const rows = [cpuItem(entry, recent), memoryItem(entry, recent)];
      const all = [...rows, ...deviceRows(this.readingsOf(key), this.listChoice(key))];
      const chosen = this.selected();
      return all.map((item) => ({ ...item, selected: item.key === chosen }));
    },
    listChoice(key: string): ListChoice {
      return { allInterfaces: this.allInterfaces[key] === true, chosen: this.selected() };
    },
    moreInterfaces(): string {
      const key = this.machineKey();
      return key === null ? "" : moreInterfaces(this.latest[key], this.listChoice(key));
    },
    showAllInterfaces() {
      const key = this.machineKey();
      if (key !== null) this.allInterfaces = { ...this.allInterfaces, [key]: true };
    },
    // The chosen item while the last frame has it; else CPU.
    selected(): ItemKey {
      const key = this.machineKey();
      if (key === null) return "cpu";
      const item = this.viewOf(key).item;
      const known = deviceRows(this.readingsOf(key)).some((row) => row.key === item);
      return item === "cpu" || item === "memory" || known ? item : "cpu";
    },
    select(item: ItemKey) {
      this.choose({ item });
      this.showDetail(true);
    },
    // A narrow tab shows the list or the chosen item; a wide one shows both (14-resources.css).
    showDetail(open: boolean) {
      const key = this.machineKey();
      if (key !== null) this.details = { ...this.details, [key]: open };
    },
    bodyClass() {
      const key = this.machineKey();
      return key !== null && this.details[key] === true ? "has-detail" : "";
    },
    // The sparkline of a row, made once per holder and fed on each reading.
    drawSpark(holder: HTMLElement, item: Pick<ResourceItem, "spark" | "data">) {
      endGone();
      let chart = sparks.get(holder);
      if (chart === undefined) {
        chart = sparkline(holder, item.spark, chartDeps);
        sparks.set(holder, chart);
      }
      chart.update(plain(item.data));
    },

    // ---- the large chart and the stat row of the selected item ----
    mainShown() {
      return this.items().length > 0;
    },
    head() {
      const key = this.machineKey();
      return headOf(this.selected(), key === null ? undefined : this.latest[key]);
    },
    mainTitle() {
      return this.head().title;
    },
    mainModel() {
      return this.head().model;
    },
    mainUnit() {
      return this.coresShown() ? "% of each logical processor in use" : this.head().unit;
    },
    range(): RangeKey {
      const key = this.machineKey();
      const chosen = key === null ? "60s" : this.viewOf(key).range;
      return rangeShown(this.selected(), chosen, this.coresShown());
    },
    ranges(): RangeButton[] {
      return rangesOf(this.selected(), this.range(), this.coresShown());
    },
    setRange(range: RangeKey) {
      this.choose({ range });
    },
    // ---- Total and Each core: the CPU of a daemon that sends its cores ----
    coresOffered() {
      const key = this.machineKey();
      return key !== null && this.selected() === "cpu" && hasCores(this.latest[key]);
    },
    coresShown() {
      const key = this.machineKey();
      return key !== null && this.coresOffered() && this.viewOf(key).eachCore;
    },
    totalShown() {
      return !this.coresShown();
    },
    coreModes(): CoreMode[] {
      const each = this.coresShown();
      return [
        { each: false, label: "Total", cls: each ? "" : "on" },
        { each: true, label: "Each core", cls: each ? "on" : "" },
      ];
    },
    setEachCore(eachCore: boolean) {
      this.choose({ eachCore });
    },
    coreRows(): CoreRow[] {
      const key = this.machineKey();
      if (key === null || !this.coresShown()) return [];
      return coreRows(framesIn(this.readingsOf(key), this.range()));
    },
    stats(): Stat[] {
      const key = this.machineKey();
      return key === null ? [] : stats(this.selected(), this.readingsOf(key));
    },
    facts(): Fact[] {
      const key = this.machineKey();
      return key === null ? [] : facts(this.selected(), this.latest[key]);
    },
    // The large chart, made again in its holder when its series change.
    drawChart(holder: HTMLElement) {
      const key = this.machineKey();
      if (key === null) return;
      const shown = largeChart(this.selected(), this.range(), this.readingsOf(key));
      let made = large.get(holder);
      if (made !== undefined && made.specKey !== shown.specKey) {
        made.chart.destroy();
        made = undefined;
      }
      if (made === undefined) {
        made = { chart: timeChart(holder, shown.spec, chartDeps), specKey: shown.specKey };
        large.set(holder, made);
      }
      made.chart.update(plain(shown.data));
    },
  });
}
