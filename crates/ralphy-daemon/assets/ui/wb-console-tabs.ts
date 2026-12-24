/* ---------------------------------------------------------------------------
   A console in its own tab (ADR-0037 §3d): the tab's id, its shape, and the
   + menu at the end of the tab strip.

   The tab belongs to this device: the store `tabs` keeps it, and the view
   store (`WBView`) holds it as `consoleTabs`. The tab has its own pane: the
   windows of its consoles move there (`WBConsole.placeTabs`,
   wb-console-place.ts) and nothing is written to the desk. The tab holds a
   grid of consoles, as the stage's columns do (ADR-0051 §5); `deskId` is the
   console it opened for.

   `wbConsoleTabMenu` is the + menu. Its rows are the rows of the column list
   (`WBColumns.listFold` over `WBConsole.columnRoster()`), so the + lists the
   same consoles as the column menu of a phone. A console that has a tab is
   a row too: the pick shows its tab. `main.ts` registers it.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { WBColumns } from "./wb-columns.ts";
import { sendWindow } from "./wb-events.ts";
import { insidePage } from "./wb-float.ts";
import type { ColumnGroup, ColumnRow } from "./wb-columns.ts";
import type { CanvasTab } from "./wb-shell-types.d.ts";

const PREFIX = "console:";

export function consoleTabId(deskId: string) {
  return PREFIX + deskId;
}

export function isConsoleTabId(id: string) {
  return id.startsWith(PREFIX);
}

// The id of a new tab for `deskId`. A tab that `deskId` left keeps its id, so
// a second tab for it takes the next free number.
export function freshTabId(deskId: string, taken: (id: string) => boolean) {
  const base = consoleTabId(deskId);
  let id = base;
  for (let n = 2; taken(id); n++) id = `${base}-${n}`;
  return id;
}

export function consoleTab(id: string, deskId: string, title: string, grid: string[][]): CanvasTab {
  return { id, kind: "console", title, icon: "bi bi-terminal", closable: true, deskId, grid };
}

export function wbConsoleTabMenu() {
  return component([], {
    open: false,
    groups: [] as ColumnGroup[],
    menuAt: { top: 0, left: 0 },
    async toggle(rect: DOMRect | undefined) {
      const was = this.open;
      sendWindow(window, "workbench:menus-close");
      if (was) return;
      // No console is the one the list opens from, and no column is open:
      // every live console of the stage is a row.
      this.groups = WBColumns.listFold({
        ...WBConsole.columnRoster(),
        columns: [],
        from: null,
        full: false,
        tabbed: this.$store.tabs.consoleDeskIds(),
      });
      this.menuAt = { top: Math.round((rect?.bottom ?? 0) + 4), left: Math.round(rect?.left ?? 0) };
      this.open = true;
      await this.$nextTick();
      const width = this.$refs["menu"]?.getBoundingClientRect().width ?? 0;
      this.menuAt.left = insidePage(this.menuAt.left, width, window.innerWidth);
    },
    menuStyle() {
      return `top: ${this.menuAt.top}px; left: ${this.menuAt.left}px`;
    },
    groupKey(g: ColumnGroup) {
      return g.fence ? g.fence.id : "-loose";
    },
    rowTitle(r: ColumnRow) {
      return r.enabled ? "" : (r.reason ?? "");
    },
    rowLabel(r: ColumnRow) {
      return WBColumns.rowLabel(r, window.WBConsoleName.consoleLabel);
    },
    // A console with a tab is picked too: its tab comes to the front.
    rowOff(r: ColumnRow) {
      return !r.enabled && !this.$store.tabs.holds(r.id);
    },
    pick(r: ColumnRow) {
      if (this.rowOff(r)) return;
      this.open = false;
      this.$store.tabs.openConsoleTab(r.id, this.rowLabel(r));
    },
    init() {
      window.addEventListener("workbench:menus-close", () => {
        this.open = false;
      });
    },
  });
}
