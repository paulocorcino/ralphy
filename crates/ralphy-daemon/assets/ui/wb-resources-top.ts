/* ---------------------------------------------------------------------------
   The Top consumers sub-tab of the Resources tab: the 10 heaviest processes of
   a machine, sorted by CPU, memory or I/O, each with what it belongs to
   (ADR-0107 D4, D15; ADR-0073 D2).

   An Alpine component on the `.resources-top` element, inside the tab of
   `wb-resources.ts`: the tab holds the `detail` channel and keeps the last
   `top` frame of each machine; this component reads it through the scope of
   the tab (`TopHost`) and shows it. Every name and path is written with
   `x-text`: a process name is text, never markup.

   `main.ts` and `detached-resources-main.ts` register it.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { showConsoleWindow } from "./wb-console-place.ts";
import type { MeterEntry } from "./wb-machine-load.ts";
import { DASH, reasonText } from "./wb-machine-reason.ts";
import type { UnknownReason } from "./wb-machine-reason.ts";
import type { NotPortsFrame, TopBelongs, TopRow, TopSort, Unknown } from "./wb-machine-wire.d.ts";
import { decimal, memorySize, rateParts } from "./wb-number.ts";

/** What the tab gives this component, through the scope it nests in. */
type TopHost = {
  /** The last `top` frame of each machine, by daemon key. */
  tops: Record<string, NotPortsFrame>;
  machineKey(): string | null;
  /** Whether the Top consumers sub-tab is the one on screen. */
  topOn(): boolean;
  /** Whether the tab is on the desk: the window of one machine has no consoles. */
  onDesk(): boolean;
  /** Ask the daemon for the rows of `sort`. */
  sortTop(sort: TopSort): void;
};

/** A value as a cell shows it: its text, and why it is not known, or "". */
export type TopCell = { text: string; why: string };

/** The Belongs to cell: a console is a button on the desk, any other holder is text. */
export type BelongsCell = TopCell & { console: number | null; button: boolean; plain: boolean };

/** One process, as its row shows it. */
export type TopRowView = {
  key: number;
  /** The title of the name: the PID. */
  pid: string;
  name: TopCell;
  path: TopCell;
  cpu: TopCell;
  memory: TopCell;
  io: TopCell;
  /** The GPU cell; `shown` only when the rows of the frame carry a GPU share. */
  gpu: TopCell & { shown: boolean };
  belongs: BelongsCell;
  owner: TopCell;
};

/** One head of the table. */
export type TopColumn = {
  key: string;
  label: string;
  /** The sort a click asks for; null for a column that is not sortable. */
  sort: TopSort | null;
  on: boolean;
  sortable: boolean;
  /** Whether the head is plain text, not a button. */
  plain: boolean;
  /** `top-<key>`, and `top-num` for a figure column, which is right aligned. */
  cls: string;
  /** The `aria-sort` of the head. */
  aria: string;
};

const COLUMNS: { key: string; label: string; sort: TopSort | null }[] = [
  { key: "name", label: "Name", sort: null },
  { key: "cpu", label: "CPU", sort: "cpu" },
  { key: "memory", label: "Memory", sort: "memory" },
  { key: "io", label: "I/O", sort: "io" },
  { key: "belongs", label: "Belongs to", sort: null },
  { key: "owner", label: "User", sort: null },
];
const GPU_COLUMN = { key: "gpu", label: "GPU", sort: null };
const FIGURES = new Set(["cpu", "memory", "io", "gpu"]);
const NOTE = [
  "The 10 heaviest, every 5 s.",
  "Sort by a column.",
  "“—” means the value is not known: its tooltip says why.",
].join(" ");

const NOT_RANKED = "Processes left out, because the system does not let Ralphy read them:";

/** The cell of a value: its text, or `—` and the reason when the value is `null`. */
function cell<V>(
  value: V | null,
  text: (known: V) => string,
  why: UnknownReason | undefined,
): TopCell {
  return value === null ? { text: DASH, why: reasonText(why) } : { text: text(value), why: "" };
}

/** What a process uses, as the wire gives it. */
type Usage = {
  cpu: number | null;
  memory: number | null;
  io: number | null;
  unknown: Unknown<"cpu" | "memory" | "io">;
};

/** The CPU, memory and I/O cells of a process. */
export function usageCells({ cpu, memory, io, unknown }: Usage) {
  return {
    cpu: cell(cpu, (known) => `${decimal(known)} %`, unknown.cpu),
    memory: cell(memory, memorySize, unknown.memory),
    io: cell(io, (known) => rateParts(known).join(" "), unknown.io),
  };
}

const asText = (value: string) => value;

const NO_HOLDER = "No console, container or service was found for it";

/** `why` is the reason the process is not known, when it is not. */
export function belongsCell(belongs: TopBelongs, onDesk: boolean, why = NO_HOLDER): BelongsCell {
  if (belongs.kind === "unknown") {
    return { text: DASH, why, console: null, button: false, plain: true };
  }
  if (belongs.kind !== "console") {
    return { text: belongs.label, why: "", console: null, button: false, plain: true };
  }
  return { text: belongs.label, why: "", console: belongs.console, button: onDesk, plain: !onDesk };
}

/** Whether the rows carry a GPU share: only then does the table have the column. */
export function hasGpu(rows: TopRow[]): boolean {
  return rows.some((row) => row.gpu !== undefined);
}

// The GPU cell: a dash with its reason when this row has no share but others do.
function gpuCell(row: TopRow, shown: boolean): TopRowView["gpu"] {
  const value = row.gpu === undefined ? null : row.gpu;
  return { ...cell(value, (gpu) => `${decimal(gpu)} %`, row.unknown.gpu), shown };
}

/** The row of a process, as the table shows it; `withGpu` adds the GPU cell. */
export function rowView(row: TopRow, onDesk: boolean, withGpu = false): TopRowView {
  return {
    key: row.pid,
    pid: `PID ${row.pid}`,
    name: cell(row.name, asText, row.unknown.name),
    path: cell(row.path, asText, row.unknown.path),
    ...usageCells(row),
    gpu: gpuCell(row, withGpu),
    belongs: belongsCell(row.belongs, onDesk),
    owner: cell(row.owner, asText, row.unknown.owner),
  };
}

/** The heads of the table; the column of `sort` is the sorted one. */
export function columnsOf(sort: TopSort, withGpu = false): TopColumn[] {
  const at = COLUMNS.findIndex((c) => c.key === "io") + 1;
  const all = withGpu ? [...COLUMNS.slice(0, at), GPU_COLUMN, ...COLUMNS.slice(at)] : COLUMNS;
  return all.map((c) => ({
    ...c,
    on: c.sort === sort,
    sortable: c.sort !== null,
    plain: c.sort === null,
    cls: FIGURES.has(c.key) ? `top-num top-${c.key}` : `top-${c.key}`,
    aria: c.sort === sort ? "descending" : "none",
  }));
}

/** What a note reads of a frame: its state, and its rows, which are null before the first read. */
type NoteFrame = { state: MeterEntry["state"]; rows?: unknown[] | null; unknown?: Unknown<"rows"> };

/** The line above a table: `ready` when it has rows, or why it has none. */
export function tableNote(frame: NoteFrame, unsupported: string, ready: string): string {
  switch (frame.state) {
    case "disconnected":
      return "Disconnected.";
    case "unsupported":
      return unsupported;
    case "live":
      break;
    default: {
      const state: never = frame.state;
      return String(state);
    }
  }
  if (frame.rows === undefined) return "";
  return frame.rows === null ? reasonText(frame.unknown?.rows) : ready;
}

/** The line above the table: what it is, or why it has no rows. */
export function noteOf(frame: NotPortsFrame | undefined): string {
  if (frame === undefined) return "";
  const note = tableNote(frame, "This daemon does not send its top consumers.", NOTE);
  const left = frame.not_ranked?.[frame.sort ?? "cpu"] ?? 0;
  return note === NOTE && left > 0 ? `${note} ${NOT_RANKED} ${left}.` : note;
}

/** The desk record of the console `id` of the machine `key`, or null. */
function recordOf(host: AlpineMagics, key: string, id: number): string | null {
  const projects = host.$store.projects;
  const sessions = key === "local" ? projects.localSessions() : projects.peerSessions(key);
  return sessions.find((s) => s.id === id)?.record ?? null;
}

/** Show the console `id` of the machine on screen, as the Go-to picker shows one. */
export function showMachineConsole(
  host: { machineKey(): string | null } & AlpineMagics,
  id: number | null,
) {
  const key = host.machineKey();
  const record = key === null || id === null ? null : recordOf(host, key, id);
  if (record === null) return;
  showConsoleWindow(
    host.$store.tabs,
    (reveal) => {
      void host.$nextTick(reveal);
    },
    record,
  );
}

// The last `top` frame of the machine on screen.
function frameOf(host: TopHost): NotPortsFrame | undefined {
  const key = host.machineKey();
  return key === null ? undefined : host.tops[key];
}

export function wbResourcesTop() {
  return component([], {
    shown(this: TopHost) {
      return this.topOn();
    },
    rows(this: TopHost): TopRowView[] {
      const rows = frameOf(this)?.rows ?? [];
      const withGpu = hasGpu(rows);
      return rows.map((row) => rowView(row, this.onDesk(), withGpu));
    },
    columns(this: TopHost): TopColumn[] {
      const frame = frameOf(this);
      return columnsOf(frame?.sort ?? "cpu", hasGpu(frame?.rows ?? []));
    },
    note(this: TopHost) {
      return noteOf(frameOf(this));
    },
    sortBy(this: TopHost, sort: TopSort | null) {
      if (sort !== null) this.sortTop(sort);
    },
    openConsole(this: TopHost & AlpineMagics, id: number | null) {
      showMachineConsole(this, id);
    },
  });
}
