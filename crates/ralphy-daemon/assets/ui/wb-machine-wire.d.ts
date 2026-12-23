/* ---------------------------------------------------------------------------
   The `machine.detail` frame of the `machine` channel, as the page reads it
   (`section` in `machine/views.rs`; ADR-0107 D10). The load summary and the
   Resources tab read it.
   --------------------------------------------------------------------------- */
import type { Amount, MeterEntry, UnknownReason } from "./wb-machine-store.ts";

/** The views of the `detail` level (`View` in `machine/views.rs`). */
export type DetailView = "summary" | "performance" | "top";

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
/** One GPU: its busy share and its video memory in bytes. */
export type DetailGpu = {
  name: string;
  busy: number | null;
  memory_used: number | null;
  memory_total: number | null;
  unknown: Unknown<"busy" | "memory_used" | "memory_total">;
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
/** The sorts of the `top` view; the daemon sends the 10 heaviest of one. */
export type TopSort = "cpu" | "memory" | "io";
/** What holds a process: a console of the daemon, an engine container or a service. */
export type TopBelongs =
  | { kind: "console"; label: string; console: number }
  | { kind: "container"; label: string }
  | { kind: "service"; label: string }
  | { kind: "unknown" };
/** One process of the `top` view; a value the system does not give is `null`. */
export type TopRow = {
  pid: number;
  name: string | null;
  path: string | null;
  owner: string | null;
  /** Percent of the whole machine. */
  cpu: number | null;
  /** Resident bytes. */
  memory: number | null;
  /** Bytes read and written per second. */
  io: number | null;
  /** Percent of the GPU; the key is absent where no row has a reading. */
  gpu?: number | null;
  belongs: TopBelongs;
  unknown: Unknown<"name" | "path" | "owner" | "cpu" | "memory" | "io" | "gpu">;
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
  /** A list, `[]` for a machine with no GPU, `null` when not known; absent from an older peer. */
  gpus?: DetailGpu[] | null;
  /** Only in the first `performance` frame after the view opens. */
  history?: History;
  /** `top` only: the sort of `rows`, and the rows; `rows` is null until the table is read. */
  sort?: TopSort;
  rows?: TopRow[] | null;
  unknown?: Unknown<
    "cpu" | "memory" | "uptime" | "disks" | "network" | "volumes" | "gpus" | "rows"
  >;
};
