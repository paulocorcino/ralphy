/* ---------------------------------------------------------------------------
   The Stats tab of the detail pane: the tiles of the last load sample of a
   container, and its CPU and memory over the last five minutes (ADR-0105 D14,
   D20).

   `wbContainersStats` is nested in the pane of `wb-containers-detail.ts`,
   which says which container shows on which tab. It reads nothing: `wbContainers`
   keeps the samples of the load frames (`wb-containers-load.ts`) and says when
   one came. It draws only while its tab shows.

   `main.ts` registers it as `wbContainersStats` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { liveChartDeps, sparkline, timeChart } from "./wb-chart.ts";
import type { Chart, ChartData, ChartDeps, TimeSpec } from "./wb-chart.ts";
import { idleTiles, loadChart, loadKey, tilesOf } from "./wb-containers-load.ts";
import type { Point, Ring, Tile } from "./wb-containers-load.ts";
import type { PaneView } from "./wb-containers-origin.ts";
import type { DaemonContainers } from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";

const CPU = { stroke: "--console-text", fill: "--console-bg" };
const BOTH: TimeSpec = {
  series: [
    { ...CPU, label: "CPU %" },
    // No color under it: the CPU area stays visible.
    { label: "Memory", stroke: "--info", side: "right" },
  ],
  units: { left: "%", right: " MB" },
};

/** The CPU line of the tile: from 0 to the highest sample, with one percent as the least. */
function cpuLine(points: Point[]): ChartData {
  const [times, cpu] = loadChart(points);
  const top = Math.max(1, ...(cpu ?? []).map((v) => v ?? 0));
  return [times, (cpu ?? []).map((v) => (v === null ? null : (v / top) * 100))];
}

export function wbContainersStats(deps: ChartDeps = liveChartDeps) {
  let ring: Ring = new Map();
  let spark: { holder: HTMLElement; chart: Chart } | null = null;
  let large: Chart | null = null;
  return component([], {
    /** The container while the tab shows it. */
    target: null as Selection | null,
    running: false,
    /** Whether the pane has read the container. */
    read: false,
    daemons: [] as DaemonContainers[],
    /** Counts the load frames, so that the bindings read the ring again. */
    beat: 0,

    follow({ view, target, detail }: PaneView) {
      this.target = view === "stats" ? target : null;
      this.read = detail !== null;
      this.running = detail?.state === "running";
    },
    listed({ daemons }: { daemons: DaemonContainers[] }) {
      this.daemons = daemons;
    },
    sample(frame: { ring: Ring }) {
      ring = frame.ring;
      this.beat += 1;
    },
    open() {
      return this.target !== null;
    },
    engine() {
      const { target } = this;
      const row = this.daemons.find((one) => one.daemon === target?.daemon);
      return row?.engines.find((one) => one.id === target?.engine);
    },
    points(): Point[] {
      const { target } = this;
      // The ring is no state of Alpine: the count of the frames is what changes.
      if (target === null || this.beat === 0) return [];
      return ring.get(loadKey(target.daemon ?? "local", target.engine, target.id)) ?? [];
    },
    limited() {
      return this.engine()?.limited === true;
    },
    /** Why there is no load now, or "". */
    note() {
      if (!this.read) return "";
      if (this.limited()) {
        return "This engine does not give the load of its containers.";
      }
      if (!this.running) return "The container is not running.";
      return this.points().length === 0 ? "No load sample yet." : "";
    },
    /** Whether there are lines to show: a container that stopped keeps those it has. */
    loaded() {
      return this.read && !this.limited() && this.points().length > 0;
    },
    live() {
      return this.loaded() && this.running;
    },
    tiles() {
      if (!this.loaded()) return [];
      return this.running ? tilesOf(this.points()) : idleTiles(this.points());
    },
    drawSpark(holder: HTMLElement, tile: Tile) {
      const points = this.points();
      if (tile.key !== "cpu" || points.length === 0) return;
      if (spark?.holder !== holder) {
        spark?.chart.destroy();
        spark = { holder, chart: sparkline(holder, CPU, deps) };
      }
      spark.chart.update(cpuLine(points));
    },
    drawChart(holder: HTMLElement) {
      const points = this.points();
      if (points.length === 0) return;
      large ??= timeChart(holder, BOTH, deps);
      large.update(loadChart(points));
    },
  });
}
