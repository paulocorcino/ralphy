/* ---------------------------------------------------------------------------
   The Containers tab: the container engines of this machine and of its peers
   with their containers, or why a host or an engine cannot be read (ADR-0105 D9, D13, D14;
   ADR-0073 D2).

   `wbContainers` is on the `.containers-tab` element. It reads the route when
   its tab comes to the front, never before: a read makes the daemon call every
   engine. While the tab is in front it holds the `containers` channel, which
   says when to read again and gives the load of each container. The load of a
   host is the machine's, from the store `machine`. It tells the rail button and
   hears the switch through `workbench:containers-state`.
   `wb-containers-view.ts` builds the list.

   Its header says which list shows: the containers, or the images, volumes or
   networks, which `wb-containers-objects.ts` draws.

   It also holds the selected container. The detail pane beside it
   (`wb-containers-detail.ts`) is another component, which hears of the
   selection, of each read of the list and of the channel as events.

   `main.ts` registers it as `wbContainers` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { countsReader } from "./wb-containers-counts.ts";
import { heardAt, noEngineAnywhere, RUNS } from "./wb-containers-hosts.ts";
import type { Heard } from "./wb-containers-hosts.ts";
import type { UseFilter } from "./wb-containers-objects-groups.ts";
import { segmentsOf, useSegments } from "./wb-containers-objects-view.ts";
import type { ListName, Tally } from "./wb-containers-objects-view.ts";
import { readsInTurn } from "./wb-containers-reads.ts";
import { containerTicks } from "./wb-containers-ticks.ts";
import { loadHistory } from "./wb-containers-sparks.ts";
import { allOff, counts, hostLoadText, hostsView } from "./wb-containers-view.ts";
import type { EngineView, Filter, GroupView, HostView, RowView } from "./wb-containers-view.ts";
import type {
  ContainersLoad,
  DaemonContainers,
  ListCounts,
  ObjectKind,
} from "./wb-containers-wire.d.ts";
import { sendWindow } from "./wb-events.ts";
import type { Group } from "./wb-fleet.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";
import type { ProjectsStore } from "./wb-projects-store.ts";

const TAB = "containers";
const UNREAD = "Could not read the containers.";
const everyContainer = (): Filter => "all";
const everyUse = (): UseFilter => "all";
const containersList = (): ListName => "containers";
/** How long a hidden page keeps its channel: a short look at another app ends nothing. */
const HIDDEN_CLOSE_MS = 30000;
/** How often the age of a list is written again. */
const AGE_MS = 30000;

/** The container that the detail pane shows, with the names of where it is. */
export type Selection = {
  /** `null` for this daemon when it has no identity. */
  daemon: string | null;
  engine: string;
  id: string;
  name: string;
  host: string;
  engineName: string;
};

/** The name of a host as the sidebar writes it, with that of its daemon when it has one. */
export function hostName(projects: ProjectsStore, group: Group, daemonName: string): string {
  const label = projects.groupHostPrefix(group) + projects.groupLabel(group);
  return [label, daemonName].filter(Boolean).join(" ");
}

/** The host and the engine, as the removal dialog names them. */
function placeIn(projects: ProjectsStore, { group, daemonName }: HostView, e: EngineView): string {
  const host = group === null ? "" : hostName(projects, group, daemonName);
  return [host, `${e.name} ${e.system}`].filter(Boolean).join(" · ");
}

export function wbContainers(history = loadHistory()) {
  let channel: { close: () => void } | null = null;
  let hidden: ReturnType<typeof setTimeout> | undefined;
  let clock: number | undefined;
  // One question asks for a new search of the engines when one of the joined ones did.
  const reads = readsInTurn<boolean>((held, next) => held || next);
  const counted = countsReader();
  // With the channel: a pane that started after `hold` did not hear of it.
  const tellSelected = (selected: Selection | null) => {
    const facts = { selected, holding: channel !== null };
    sendWindow(window, "workbench:containers-select", facts);
  };
  return component([], {
    /** The rows of the last reply, or null before the first one. */
    daemons: null as DaemonContainers[] | null,
    error: "",
    loading: false,
    /** Whether a read that the user asked for is not done. */
    refreshing: false,
    /** Whether the channel is open. */
    live: false,
    selected: null as Selection | null,
    /** The last load frame of each daemon. */
    loads: emptyRecord<ContainersLoad>(),
    /** Counts the load frames: the rows draw their lines again after each. */
    beat: 0,
    /** When each host last gave its list. */
    heard: emptyRecord<number>(),
    /** The time of the last read or tick, from which the ages are counted. */
    now: 0,
    /** Whether the tab was on screen at the last look. */
    here: false,
    filter: everyContainer(),
    query: "",
    /** Which list shows. */
    list: containersList(),
    /** Which objects show: all, those in use, or those that nothing uses. */
    use: everyUse(),
    /** The numbers of the list that shows, which its component tells. */
    tally: null as Tally | null,
    /** The numbers of images, volumes and networks of each engine. */
    numbers: emptyRecord<ListCounts>(),
    /** The engines and groups that are folded, by key. */
    folded: emptyRecord<boolean>(),
    /** The engines whose versions show, by key. */
    told: emptyRecord<boolean>(),

    // Run by `x-effect`: read each time the tab comes to the front.
    follow() {
      const here = this.$store.tabs.active === TAB;
      if (here === this.here) return;
      this.here = here;
      if (!here) {
        this.drop();
        return;
      }
      this.$store.machine.watch();
      this.show();
    },
    // A hidden page reads nothing: `pageChanged` calls this when it shows.
    show() {
      if (channel !== null || document.visibilityState === "hidden") return;
      this.hold();
      void this.load();
    },
    hold() {
      sendWindow(window, "workbench:containers-holding", { on: true });
      clock = window.setInterval(() => {
        this.now = Date.now();
      }, AGE_MS);
      counted.hold((numbers) => {
        this.numbers = numbers;
      });
      channel = window.WBDaemon.subscribeContainers({
        onDirty: () => {
          void this.load();
        },
        onLoad: (frame) => {
          this.sample(frame);
        },
        // No frame tells what changed before the channel was open.
        onOpen: () => {
          this.live = true;
          void this.load();
        },
        onClosed: () => {
          this.lost();
        },
      });
    },
    sample(frame: ContainersLoad) {
      history.take(frame);
      this.loads = { ...this.loads, [frame.daemon ?? "local"]: frame };
      this.beat += 1;
      sendWindow(window, "workbench:containers-load", { ring: history.ring });
    },
    drawSpark(holder: HTMLElement, row: RowView) {
      if (this.beat > 0 && row.line !== null) history.draw(holder, row.line);
    },
    lost() {
      this.live = false;
      this.loads = emptyRecord<ContainersLoad>();
    },
    drop() {
      clearTimeout(hidden);
      window.clearInterval(clock);
      channel?.close();
      channel = null;
      counted.drop();
      sendWindow(window, "workbench:containers-holding", { on: false });
      this.lost();
    },
    pageChanged() {
      clearTimeout(hidden);
      if (!this.here) return;
      if (document.visibilityState === "hidden") {
        hidden = setTimeout(() => {
          this.drop();
        }, HIDDEN_CLOSE_MS);
      } else {
        this.show();
      }
    },
    // Reads never overlap: a call during a read makes one more after it.
    // `fresh` asks the daemon to search for engines again.
    load(fresh = false): Promise<void> {
      return reads.ask(fresh, (asked) => this.readList(asked));
    },
    async readList(fresh: boolean) {
      this.loading = true;
      this.error = "";
      try {
        const query: Record<string, number> = fresh ? { fresh: 1 } : {};
        const res = await apiFetch("GET /api/containers", { query });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const { daemons } = await res.json();
        this.daemons = daemons;
        this.now = Date.now();
        this.heard = heardAt(this.heard, daemons, this.now);
        history.listed(daemons);
        // The rail and the setting speak of the switch of this daemon, the first row.
        sendWindow(window, "workbench:containers-state", { on: daemons[0]?.state !== "off" });
        // The pane reads its container again with each new list.
        sendWindow(window, "workbench:containers-listed", { daemons, fresh });
        // After the containers show: the counts must not hold them back.
        counted.containersRead(daemons);
        if (!allOff(daemons)) counted.ask();
      } catch {
        this.error = UNREAD;
      }
      this.loading = reads.waits();
      if (fresh) this.refreshing = false;
    },
    // The Refresh button: the only read that does not take the daemon's kept search.
    refresh() {
      this.refreshing = true;
      return this.load(true);
    },
    // The switch changed while the tab is on screen: read again.
    take({ on }: { on: boolean }) {
      const off = this.daemons?.[0]?.state === "off";
      if (this.here && this.daemons !== null && on === off) void this.load();
    },
    off() {
      return this.daemons !== null && allOff(this.daemons);
    },
    listShown() {
      return this.daemons !== null && !allOff(this.daemons);
    },
    containersShown() {
      return this.list === "containers" && this.listShown();
    },
    segments() {
      return segmentsOf(this.daemons ?? [], this.numbers);
    },
    listRead({ list, daemons }: { list: ObjectKind; daemons: DaemonContainers[] }) {
      counted.listRead(list, daemons);
    },
    // An operation of this page can change what the engines hold.
    operated() {
      counted.ask();
    },
    showList(list: ListName) {
      if (list === this.list) return;
      this.list = list;
      this.use = "all";
      this.query = "";
      this.deselect();
      this.tellList();
    },
    tellList() {
      const { list, use, query } = this;
      sendWindow(window, "workbench:containers-list", { list, use, query });
    },
    counted(tally: Tally) {
      this.tally = tally;
    },
    usesShown() {
      return this.listShown() && this.list !== "containers";
    },
    useParts() {
      return useSegments(this.tally, this.list);
    },
    setUse(use: UseFilter) {
      this.use = use;
      this.tellList();
    },
    searchHint() {
      return this.list === "containers"
        ? "Filter containers by name, image, port or project"
        : `Filter ${this.list} by name`;
    },
    note() {
      if (this.error !== "") return this.error;
      if (this.daemons === null) return this.loading ? "Reading the containers…" : "";
      const none = noEngineAnywhere(this.daemons) && !allOff(this.daemons);
      return none ? "No container engine was found." : "";
    },
    hosts(this: AlpineMagics & Listed) {
      const groups = this.$store.projects.fleetGroups();
      const facts = { groups, loads: this.loads, heard: this.heard, now: this.now };
      return hostsView(this.daemons ?? [], this.filter, this.query, facts);
    },
    // Run by `x-effect`: after each read, and after a change of the filter or of the search.
    offerTicks(
      this: AlpineMagics & Listed & { hosts(): HostView[]; opened(key: string): boolean },
    ) {
      if (this.list !== "containers") return;
      const placeOf = (h: HostView, e: EngineView) => placeIn(this.$store.projects, h, e);
      const isOpen = (key: string) => this.opened(key);
      this.$store.containerTicks.offer(containerTicks(this.hosts(), { isOpen, placeOf }));
    },
    hostLoad(this: AlpineMagics, { group, silent }: HostView) {
      return hostLoadText(silent || group === null ? null : this.$store.machine.entryOf(group));
    },
    hostTitle(this: AlpineMagics, { group }: HostView) {
      return group === null ? "" : this.$store.machine.summaryTitle(group);
    },
    liveShown() {
      return this.live && this.listShown();
    },
    liveText() {
      const hosts = this.daemons?.length ?? 0;
      return `Live · ${hosts} ${hosts === 1 ? "host" : "hosts"}`;
    },
    runningLabel() {
      return `Running ${counts(this.daemons ?? []).running}`;
    },
    allLabel() {
      return `All ${counts(this.daemons ?? []).all}`;
    },
    setFilter(filter: Filter) {
      this.filter = filter;
    },
    // A text filter opens every group, so that no match is hidden.
    opened(key: string) {
      return this.query.trim() !== "" || this.folded[key] !== true;
    },
    toggle(key: string) {
      this.folded[key] = this.folded[key] !== true;
    },
    versionsShown({ key, versions }: EngineView) {
      return versions !== "" && this.told[key] === true;
    },
    toggleVersions({ key }: EngineView) {
      this.told[key] = this.told[key] !== true;
    },
    foldIcon(key: string) {
      return this.query.trim() !== "" || this.folded[key] !== true
        ? "bi-chevron-down"
        : "bi-chevron-right";
    },
    select(this: AlpineMagics & Selecting, h: HostView, e: EngineView, c: RowView) {
      if (e.id === null) return;
      const { projects } = this.$store;
      const group = h.group;
      this.selected = {
        daemon: h.key === "local" ? null : h.key,
        engine: e.id,
        id: c.key,
        name: c.name,
        host: group === null ? "" : hostName(projects, group, h.daemonName),
        engineName: `${e.name} ${e.system}`,
      };
      tellSelected(this.selected);
    },
    removeTitle: ({ removing }: EngineView) => (removing ? RUNS : "Remove project…"),
    /** Remove on the row of a compose project: the whole project is its target. */
    askRemove(this: AlpineMagics & { $el: HTMLElement }, h: HostView, e: EngineView, g: GroupView) {
      if (e.id === null || e.removing) return;
      const target = {
        kind: "project" as const,
        daemon: h.key === "local" ? null : h.key,
        engine: e.id,
        id: g.name,
        name: g.name,
        place: placeIn(this.$store.projects, h, e),
      };
      // Not every browser gives a button the focus at a click, and the dialog gives it back.
      this.$el.focus();
      sendWindow(window, "workbench:containers-remove", { target });
    },
    deselect() {
      this.selected = null;
      tellSelected(null);
    },
    rowClass(h: HostView, e: EngineView, c: RowView) {
      const at = this.selected;
      const same = at?.id === c.key && at.engine === e.id && (at.daemon ?? "local") === h.key;
      return [same ? "selected" : "", c.going ? "going" : ""].filter(Boolean).join(" ");
    },
    more: drawMoreDetail,
    openSetting() {
      sendWindow(window, "workbench:menus-close");
      sendWindow(window, "workbench:settings-section", { section: TAB });
      sendWindow(window, "workbench:settings-open");
    },
  });
}

type Selecting = { selected: Selection | null };

type Listed = {
  list: ListName;
  daemons: DaemonContainers[] | null;
  filter: Filter;
  query: string;
  loads: Record<string, ContainersLoad>;
  heard: Heard;
  now: number;
};
