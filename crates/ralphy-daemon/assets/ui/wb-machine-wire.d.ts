/* ---------------------------------------------------------------------------
   The `machine.detail` frame of the `machine` channel, as the page reads it
   (`section` in `machine/views.rs`; ADR-0107 D10). The load summary and the
   Resources tab read it.
   --------------------------------------------------------------------------- */
import type { Amount, MeterEntry, UnknownReason } from "./wb-machine-store.ts";

/** The views of the `detail` level (`View` in `machine/views.rs`). */
export type DetailView = "summary" | "performance";

/** The reason of each `null` value of an object, by its key. */
export type Unknown<K extends string> = Partial<Record<K, UnknownReason>>;

/** One disk: its busy share and its bytes per second. */
export type DetailDisk = {
  name: string;
  model: string | null;
  busy: number | null;
  read: number | null;
  write: number | null;
  unknown: Unknown<"busy" | "read" | "write">;
};
/** One network interface, in bytes per second. */
export type DetailInterface = {
  name: string;
  received: number | null;
  sent: number | null;
  unknown: Unknown<"received" | "sent">;
};
/** One volume, by its mount point, in bytes. */
export type DetailVolume = {
  mount: string;
  total: number | null;
  free: number | null;
  unknown: Unknown<"total" | "free">;
};
/** The up time in seconds, and the process and thread counts. */
export type Uptime = {
  seconds: number | null;
  processes: number | null;
  threads: number | null;
  unknown: Unknown<"seconds" | "processes" | "threads">;
};
/** The CPU and memory percentages the daemon keeps, in columns, oldest first, `at` in ms. */
export type History = {
  hour: { at: number[]; cpu: (number | null)[]; memory: (number | null)[] };
  day: {
    at: number[];
    cpu_mean: (number | null)[];
    cpu_peak: (number | null)[];
    memory_mean: (number | null)[];
    memory_peak: (number | null)[];
  };
};
/** The payload of a `machine.detail` frame; a frame that is not `live` has no numbers. */
export type DetailFrame = Partial<Omit<MeterEntry, "unknown">> & {
  daemon: string;
  state: MeterEntry["state"];
  view: DetailView;
  uptime?: Uptime | null;
  disks?: DetailDisk[] | null;
  network?: DetailInterface[] | null;
  volumes?: DetailVolume[] | null;
  /** Only in the first `performance` frame after the view opens. */
  history?: History;
  unknown?: Unknown<"cpu" | "memory" | "uptime" | "disks" | "network" | "volumes">;
};
