/* The CPU line of each row of the Containers tab, and the five minutes of load that it and the
   Stats tab draw (ADR-0105 D14, D20). Kept outside Alpine's state, which would proxy uPlot.
   `wbContainers` holds one. */
import { onScreenChartDeps, sparkline } from "./wb-chart.ts";
import type { Chart, ChartDeps, SeriesSpec } from "./wb-chart.ts";
import { forgetGone, keepLoad, rowLine } from "./wb-containers-load.ts";
import type { Ring } from "./wb-containers-load.ts";
import type { ContainersLoad, DaemonContainers } from "./wb-containers-wire.d.ts";

const LINE: SeriesSpec = { stroke: "--text-muted", fill: "--border" };

/** What a row needs to draw its line: its ring and the CPUs of its engine. */
export type RowLine = { key: string; cpus: number };

export function loadHistory(deps: ChartDeps = onScreenChartDeps) {
  const ring: Ring = new Map();
  const charts = new Map<HTMLElement, Chart>();
  // Ends the charts whose row left the page: uPlot holds a window listener.
  const endGone = () => {
    for (const [holder, chart] of charts) {
      if (holder.isConnected) continue;
      chart.destroy();
      charts.delete(holder);
    }
  };
  return {
    ring,
    take(frame: ContainersLoad) {
      keepLoad(ring, frame);
    },
    listed(rows: DaemonContainers[]) {
      forgetGone(ring, rows);
    },
    draw(holder: HTMLElement, line: RowLine) {
      endGone();
      let chart = charts.get(holder);
      if (chart === undefined) {
        chart = sparkline(holder, LINE, deps);
        charts.set(holder, chart);
      }
      chart.update(rowLine(ring.get(line.key) ?? [], line.cpus));
    },
  };
}
