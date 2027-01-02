/* ---------------------------------------------------------------------------
   The Images, Volumes and Networks lists of the Containers tab (ADR-0105 D9, D21;
   ADR-0073 D2).

   `wbContainersObjects` holds them, beside `wbContainers`, whose header says which
   list shows. A list is read when it is shown, and again with each read of the
   containers, which follows a change. The sizes of the volumes are measured once,
   and again after a Refresh; they are kept here. It holds the selected object too, which the pane
   (`wb-containers-object-detail.ts`) hears as an event.

   `main.ts` registers it as `wbContainersObjects` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import type { UseFilter } from "./wb-containers-objects-groups.ts";
import { headsOf, sectionsOf, tallyOf } from "./wb-containers-objects-view.ts";
import type { ListName, ObjectRow, Section } from "./wb-containers-objects-view.ts";
import { lastAsked, readsInTurn } from "./wb-containers-reads.ts";
import { measureSizes, sizeKey, sizesByKey, unusedSizes } from "./wb-containers-sizes.ts";
import type { SizeFailure } from "./wb-containers-sizes.ts";
import { allOff } from "./wb-containers-view.ts";
import type { DaemonContainers, ObjectKind } from "./wb-containers-wire.d.ts";
import { objectTicks } from "./wb-containers-ticks.ts";
import type { ProjectsStore } from "./wb-projects-store.ts";
import { sendWindow } from "./wb-events.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";

/** What the header of the tab says. */
export type ListShown = { list: ListName; use: UseFilter; query: string };

/** The object that the pane shows, with the names of where it is. */
export type ObjectSelection = {
  kind: ObjectKind;
  daemon: string | null;
  engine: string;
  id: string;
  name: string;
  where: string;
  /** In seconds. */
  created: number | null;
  /** The engine made it, and none removes it. */
  builtIn: boolean;
};

/** What the pane hears: the selection, and the measured size of a volume. */
export type ObjectShown = { selected: ObjectSelection | null; size: number | null };

type Lists = Partial<Record<ObjectKind, DaemonContainers[]>>;

const TAB = "containers";
const noList = (): ObjectKind | null => null;
const noReplies = (): Lists => ({});

/** The host and the engine of a section. */
function placeIn(projects: ProjectsStore, { group, daemonName, title }: Section): string {
  const host = group === null ? "" : projects.groupHostPrefix(group) + projects.groupLabel(group);
  const where = [host, daemonName].filter(Boolean).join(" ");
  return [where, title].filter(Boolean).join(" · ");
}

export function wbContainersObjects() {
  // One slow list does not hold back another one.
  const reads = {
    images: readsInTurn<ObjectKind>(lastAsked),
    volumes: readsInTurn<ObjectKind>(lastAsked),
    networks: readsInTurn<ObjectKind>(lastAsked),
  };
  // Counts the ends of a measurement: a loop of before one goes no further.
  let measures = 0;
  // Whether the next list of the volumes starts a measurement.
  let due = true;
  return component([], {
    /** The list that shows, or `null` for the containers. */
    list: noList(),
    use: "all",
    query: "",
    /** The last reply of each list. */
    replies: noReplies(),
    error: "",
    now: 0,
    /** The measured sizes, by `sizeKey`. */
    sizes: emptyRecord<number>(),
    /** The engine whose sizes are read now, or "". */
    measuring: "",
    failures: [] as SizeFailure[],
    /** The groups that are folded, by key. */
    folded: emptyRecord<boolean>(),
    target: null as ObjectSelection | null,

    show({ list, use, query }: ListShown) {
      const next = list === "containers" ? null : list;
      const changed = next !== this.list;
      this.list = next;
      this.use = use;
      this.query = query;
      if (!changed) return;
      this.deselect();
      this.endMeasure();
      this.error = "";
      this.tally();
      if (next !== null) void this.read(next);
    },
    pullShown() {
      return this.list === "images";
    },
    openPull() {
      sendWindow(window, "workbench:containers-pull-open");
    },
    // The containers were read again, after a change or a Refresh.
    listed(read?: { fresh: boolean }) {
      if (read?.fresh === true) due = true;
      if (this.list !== null) void this.read(this.list);
    },
    // This page changed what an engine holds: a removal, or a pull that ended. Behind
    // another tab nothing is read: the return to this one reads the containers and this list.
    operated(this: AlpineMagics & { listed(): void }) {
      if (this.$store.tabs.active === TAB) this.listed();
    },
    read(list: ObjectKind) {
      return reads[list].ask(list, (asked) => this.readNow(asked));
    },
    async readNow(list: ObjectKind) {
      try {
        const res = await apiFetch("GET /api/containers?kind", { query: { kind: list } });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const { daemons } = await res.json();
        if (list === "volumes") this.forgetFreed(daemons);
        this.replies = { ...this.replies, [list]: daemons };
        this.now = Date.now();
        if (list === this.list) {
          this.error = "";
          this.tally();
          if (list === "volumes" && due) void this.measure();
        }
        // Only a list that was just read gives the header its number.
        sendWindow(window, "workbench:containers-list-read", { list, daemons });
      } catch {
        if (list === this.list) this.error = `Could not read the ${list}.`;
      }
    },
    // A container wrote in a volume after it was measured, and then left it: its size helps to
    // decide if it goes, so it is measured again.
    forgetFreed(daemons: DaemonContainers[]) {
      const before = this.replies.volumes;
      if (before === undefined) return;
      const wereFree = new Set(unusedSizes(before));
      const freed = unusedSizes(daemons).filter((key) => !wereFree.has(key));
      for (const key of freed) delete this.sizes[key];
      if (freed.length > 0) due = true;
    },
    tally() {
      const daemons = this.list === null ? undefined : this.replies[this.list];
      if (this.list !== null && daemons !== undefined) {
        sendWindow(window, "workbench:containers-tally", tallyOf(daemons, this.list));
      }
    },
    daemons() {
      return (this.list === null ? undefined : this.replies[this.list]) ?? null;
    },
    shown() {
      const daemons = this.daemons();
      return this.list !== null && !(daemons !== null && allOff(daemons));
    },
    note() {
      if (this.error !== "") return this.error;
      return this.daemons() === null && this.list !== null ? `Reading the ${this.list}…` : "";
    },
    listClass(this: AlpineMagics & Listed) {
      return [this.list ?? "", this.$store.containerTicks.mode()].join(" ").trim();
    },
    heads() {
      return this.list === null ? [] : headsOf(this.list);
    },
    sections(this: AlpineMagics & Listed): Section[] {
      const daemons = this.daemons();
      const { list, use, query, sizes, now } = this;
      if (list === null || daemons === null) return [];
      const groups = this.$store.projects.fleetGroups();
      return sectionsOf(daemons, { list, use, query, groups, sizes, now });
    },
    // Run by `x-effect`: after each read, and after a change of the filter or of the search.
    offerTicks(this: AlpineMagics & Listed & Sectioned & { opened(key: string): boolean }) {
      if (this.list === null) return;
      const placeOf = (section: Section) => placeIn(this.$store.projects, section);
      const isOpen = (key: string) => this.opened(key);
      this.$store.containerTicks.offer(objectTicks(this.sections(), { isOpen, placeOf }));
    },
    more: drawMoreDetail,
    select(this: AlpineMagics & Selecting, section: Section, row: ObjectRow) {
      const { engine, daemon } = section;
      if (engine === null) return;
      const { kind, id, name, created } = row;
      const builtIn = row.use === "built-in";
      const place = placeIn(this.$store.projects, section);
      this.target = { kind, daemon, engine, id, name, where: place, created, builtIn };
      this.tell();
    },
    deselect() {
      this.target = null;
      this.tell();
    },
    tell() {
      const at = this.target;
      const size =
        at === null ? null : this.sizes[sizeKey(at.daemon, at.engine, { ...at, name: at.id })];
      const shown = { selected: at, size: size ?? null };
      sendWindow(window, "workbench:containers-object", shown);
    },
    rowClass(section: Section, row: ObjectRow) {
      const at = this.target;
      const same =
        at?.id === row.id && at.engine === section.engine && at.daemon === section.daemon;
      return [same ? "selected" : "", row.going ? "going" : ""].join(" ").trim();
    },
    // A search shows what it found, also in a group that is folded.
    opened(key: string) {
      return this.query.trim() !== "" || this.folded[key] !== true;
    },
    toggle(key: string) {
      this.folded[key] = this.folded[key] !== true;
    },
    foldIcon(key: string) {
      return this.opened(key) ? "bi-chevron-down" : "bi-chevron-right";
    },
    isMeasuring() {
      return this.measuring !== "";
    },
    measureNote() {
      return `Reading the sizes of ${this.measuring}…`;
    },
    // Another list shows. The engine that was asked still answers, and its sizes are kept.
    endMeasure() {
      measures += 1;
      if (this.measuring !== "") due = true;
      this.measuring = "";
      this.failures = [];
    },
    // One engine at a time, so that the page can say which one it waits for.
    async measure(this: AlpineMagics & Sectioned & Measured): Promise<void> {
      if (this.measuring !== "") return;
      due = false;
      const turn = measures;
      const onScreen = this.sections().filter(({ rows }) => rows.length > 0);
      this.failures = [];
      for (const section of onScreen) {
        const { key, daemon, engine, title, daemonName } = section;
        if (engine === null) continue;
        this.measuring = [title, daemonName].filter(Boolean).join(" · ");
        const answer = await measureSizes(daemon, engine);
        const read = this.replies.volumes ?? [];
        Object.assign(this.sizes, sizesByKey(read, { daemon, engine }, answer.sizes));
        this.tell();
        if (turn !== measures) return;
        if (this.$store.tabs.active !== TAB) {
          due = true;
          break;
        }
        if (answer.cause !== "") {
          this.failures.push({ key, cause: answer.cause, engineText: answer.engineText });
        }
      }
      this.measuring = "";
      // A Refresh came while the sizes were read.
      if (due && this.$store.tabs.active === TAB) await this.measure();
    },
  });
}

type Listed = {
  list: ObjectKind | null;
  use: UseFilter;
  query: string;
  now: number;
  sizes: Record<string, number>;
  daemons(): DaemonContainers[] | null;
};
type Selecting = { target: ObjectSelection | null; tell(): void };
type Sectioned = { sections(): Section[] };
type Measured = {
  measuring: string;
  failures: SizeFailure[];
  sizes: Record<string, number>;
  replies: Partial<Record<ObjectKind, DaemonContainers[]>>;
  tell(): void;
  measure(): Promise<void>;
};
