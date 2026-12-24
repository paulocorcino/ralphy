// The CPU of the Performance sub-tab beyond its total: the name and the cores of
// the processor, and one small chart per logical processor (ADR-0107 D6, D14).
// Pure functions of the frames the tab keeps.
import type { ChartData, SeriesSpec } from "./wb-chart.ts";
import { DASH } from "./wb-machine-reason.ts";
import type { DetailFrame } from "./wb-machine-wire.d.ts";

/** The chart of one logical processor. */
export type CoreRow = {
  /** Its number, from 1. */
  key: number;
  value: string;
  spark: SeriesSpec;
  data: ChartData;
};

const SPARK: SeriesSpec = { stroke: "--console-text", fill: "--console-bg" };

const counted = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** The processor of `frame`: its name, cores and logical processors, those that are known. */
export function processorText(frame: DetailFrame | undefined): string {
  const p = frame?.processor;
  if (p == null) return "";
  const cores = p.cores === null ? "" : counted(p.cores, "core", "cores");
  const logical =
    p.logical === null ? "" : counted(p.logical, "logical processor", "logical processors");
  const counts = [cores, logical].filter((part) => part !== "").join(", ");
  return [p.name ?? "", counts].filter((part) => part !== "").join(" · ");
}

/** Whether `frame` has the use of each logical processor; an older peer sends none. */
export function hasCores(frame: DetailFrame | undefined): boolean {
  return (frame?.cores ?? []).length > 0;
}

/** One row per logical processor of the last of `frames`, each with its line over them. */
export function coreRows(frames: DetailFrame[]): CoreRow[] {
  const at = frames.map((f) => (f.at ?? 0) / 1000);
  return (frames.at(-1)?.cores ?? []).map((now, index) => ({
    key: index + 1,
    value: now === null ? DASH : `${Math.round(now)} %`,
    spark: SPARK,
    data: [at, frames.map((f) => f.cores?.[index] ?? null)],
  }));
}
