/* ---------------------------------------------------------------------------
   The `machine.detail` frame of the `machine` channel, as the page reads it
   (`section` in `machine/views.rs`; ADR-0107 D10). The load summary and the
   Resources tab read it.
   --------------------------------------------------------------------------- */
import type { Amount, MeterEntry } from "./wb-machine-load.ts";
import type { UnknownReason } from "./wb-machine-reason.ts";

/** The views of the `detail` level (`View` in `machine/views.rs`). */
export type DetailView = "summary" | "performance" | "top" | "ports";

/** The reason of each `null` value of an object, by its key. */
export type Unknown<K extends string> = Partial<Record<K, UnknownReason>>;

/** One disk: its busy share and its bytes per second. */
export type DetailDisk = {
  name: string;
  model: string | null;
  /** In bytes; absent from an older peer. */
  size?: number | null;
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
  /** `null` when the system does not list it; absent from an older peer. */
  facts?: InterfaceFacts | null;
  unknown: Unknown<"received" | "sent">;
};
/** What one interface is connected to; one that is not connected has no address. */
export type InterfaceFacts = {
  connected: boolean;
  ipv4: { address: string; mask: string; prefix: number }[];
  ipv6: string[];
  gateway: string | null;
  mac: string | null;
  bits_per_second: number | null;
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
  /** The names of its disks; empty when the system does not say, absent from an older peer. */
  disks?: string[];
  unknown: Unknown<"total" | "free">;
};
/** The up time in seconds, and the process and thread counts. */
export type Uptime = {
  seconds: number | null;
  processes: number | null;
  threads: number | null;
  unknown: Unknown<"seconds" | "processes" | "threads">;
};
/** What the CPU is: its name, its physical cores and its logical processors. */
export type Processor = {
  name: string | null;
  cores: number | null;
  logical: number | null;
  unknown: Unknown<"name" | "cores" | "logical">;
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
/**
 * One open port of the `ports` view; a value the system does not give is `null`.
 * An older peer sends no field that is optional here, and no UDP port.
 */
export type PortRow = {
  port: number;
  protocol?: "tcp" | "udp";
  /** Whether the port is part of the operating system. */
  system?: boolean;
  /** The first address, and every address the port listens on. */
  address: string;
  addresses?: string[];
  /** Whether the socket listens on this machine only, or on the network. */
  reach: "this_machine" | "network";
  pid: number | null;
  process: string | null;
  belongs_to: TopBelongs;
  /** The open connections of a TCP port. */
  connections?: number | null;
  /** Percent of the whole machine. */
  cpu?: number | null;
  /** Resident bytes. */
  memory?: number | null;
  /** Bytes read and written per second. */
  io?: number | null;
  path?: string | null;
  owner?: string | null;
  /** When the process started, in milliseconds since the Unix epoch. */
  started?: number | null;
  /** The reason of each `null` value; for the first three it is text to show. */
  unknown: Partial<Record<"pid" | "process" | "connections", string>> &
    Unknown<"cpu" | "memory" | "io" | "path" | "owner" | "started">;
};
/** The reason of each `null` value of a frame, by its key. */
type FrameUnknown = Unknown<
  | "cpu"
  | "memory"
  | "commit"
  | "swap"
  | "uptime"
  | "cores"
  | "processor"
  | "disks"
  | "network"
  | "volumes"
  | "gpus"
  | "rows"
>;
/** What every `machine.detail` frame has. */
type DetailBase = Partial<Omit<MeterEntry, "unknown">> & {
  daemon: string;
  state: MeterEntry["state"];
  uptime?: Uptime | null;
  /** The busy share of each logical processor; absent from an older peer. */
  cores?: (number | null)[] | null;
  /** Absent from an older peer. */
  processor?: Processor | null;
  disks?: DetailDisk[] | null;
  network?: DetailInterface[] | null;
  volumes?: DetailVolume[] | null;
  /** A list, `[]` for a machine with no GPU, `null` when not known; absent from an older peer. */
  gpus?: DetailGpu[] | null;
  /** Only in the first `performance` frame after the view opens. */
  history?: History;
};
/** A `ports` frame: `rows` is null until the table is read; `cut` says why a read stopped early. */
export type PortsFrame = DetailBase & {
  view: "ports";
  rows?: PortRow[] | null;
  cut?: string | null;
  unknown?: FrameUnknown;
};
/** A frame of any other view; `top` has `sort` and `rows`, null until the table is read. */
export type NotPortsFrame = DetailBase & {
  view: Exclude<DetailView, "ports">;
  sort?: TopSort;
  /** How many processes each sort leaves out: the system refuses them. Absent from an older peer. */
  not_ranked?: Record<TopSort, number>;
  rows?: TopRow[] | null;
  unknown?: FrameUnknown;
};
/** The payload of a `machine.detail` frame; a frame that is not `live` has no numbers. */
export type DetailFrame = PortsFrame | NotPortsFrame;
