/* ---------------------------------------------------------------------------
   The Containers tab: the container engines of this machine with their
   containers, or why an engine cannot be read (ADR-0105 D9; ADR-0073 D2).

   `wbContainers` is on the `.containers-tab` element. It reads the route when
   its tab comes to the front, never before: a read makes the daemon call every
   engine. It tells the rail button and hears the switch through
   `workbench:containers-state`. `wb-containers-view.ts` builds the list.

   `main.ts` registers it as `wbContainers` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { allOff, counts, hostsView } from "./wb-containers-view.ts";
import type { Filter } from "./wb-containers-view.ts";
import type { DaemonContainers } from "./wb-containers-wire.d.ts";
import { sendWindow } from "./wb-events.ts";

const TAB = "containers";
const UNREAD = "Could not read the containers.";
const everyContainer = (): Filter => "all";

export function wbContainers() {
  return component([], {
    /** The rows of the last reply, or null before the first one. */
    daemons: null as DaemonContainers[] | null,
    error: "",
    loading: false,
    /** The number of the last read: an older reply is dropped. */
    read: 0,
    /** Whether the tab was on screen at the last look. */
    here: false,
    filter: everyContainer(),
    query: "",
    /** The engines and groups that are folded, by key. */
    folded: emptyRecord<boolean>(),

    // Run by `x-effect`: read each time the tab comes to the front.
    follow(this: AlpineMagics & { here: boolean; load: () => Promise<void> }) {
      const here = this.$store.tabs.active === TAB;
      if (here === this.here) return;
      this.here = here;
      if (here) void this.load();
    },
    // `fresh` asks the daemon to search for engines again.
    async load(fresh = false) {
      this.read += 1;
      const read = this.read;
      this.loading = true;
      this.error = "";
      try {
        const query: Record<string, number> = fresh ? { local: 1, fresh: 1 } : { local: 1 };
        const res = await apiFetch("GET /api/containers?local", { query });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const { daemons } = await res.json();
        if (read !== this.read) return;
        this.daemons = daemons;
        this.loading = false;
        sendWindow(window, "workbench:containers-state", { on: !allOff(daemons) });
      } catch {
        if (read !== this.read) return;
        this.error = UNREAD;
        this.loading = false;
      }
    },
    // The Refresh button: the only read that does not take the daemon's kept search.
    refresh() {
      return this.load(true);
    },
    // The switch changed while the tab is on screen: read again.
    take({ on }: { on: boolean }) {
      if (this.here && this.daemons !== null && on === allOff(this.daemons)) void this.load();
    },
    off() {
      return this.daemons !== null && allOff(this.daemons);
    },
    listShown() {
      return this.daemons !== null && !allOff(this.daemons);
    },
    note() {
      if (this.error !== "") return this.error;
      if (this.daemons === null) return this.loading ? "Reading the containers…" : "";
      const none = this.daemons.every((row) => row.engines.length === 0);
      return none && !allOff(this.daemons) ? "No container engine was found." : "";
    },
    hosts(this: AlpineMagics & { daemons: DaemonContainers[] | null } & Shown) {
      const groups = this.$store.projects.fleetGroups();
      return hostsView(this.daemons ?? [], this.filter, this.query, groups);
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
    foldIcon(key: string) {
      return this.query.trim() !== "" || this.folded[key] !== true
        ? "bi-chevron-down"
        : "bi-chevron-right";
    },
    openSetting() {
      sendWindow(window, "workbench:menus-close");
      sendWindow(window, "workbench:settings-section", { section: TAB });
      sendWindow(window, "workbench:settings-open");
    },
  });
}

type Shown = { filter: Filter; query: string };
