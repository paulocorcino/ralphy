/* ---------------------------------------------------------------------------
   The Consoles view of the Projects sidebar: the consoles of the open
   project, above Files (docs/design-system/consoles-view.md).

   `wbConsolesView` holds the desk list, read at start and on
   `workbench:consoles-changed`, and the fold, which the browser keeps in the
   per-client view (`wb-client-view.ts`). The rows join the desk list to the
   session rows of the store `projects` (`wb-consoles-view-rows.ts`).

   `main.ts` registers it as `wbConsolesView`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { WBView } from "./wb-client-view.ts";
import { showConsoleWindow } from "./wb-console-place.ts";
import { markOf, paintMark } from "./wb-consoles-view-mark.ts";
import { consoleRows } from "./wb-consoles-view-rows.ts";
import type { DeskWindow } from "./wb-consoles-view-rows.ts";

export function wbConsolesView() {
  // It reads no `shell()` member.
  return component([], {
    windows: [] as DeskWindow[],
    folded: WBView.read()?.consolesFolded === true,
    selected: null as string | null,

    init() {
      this.reread();
      document.addEventListener("workbench:consoles-changed", () => {
        this.reread();
      });
    },

    reread() {
      this.windows = WBConsole.list();
    },

    rows() {
      const projects = this.$store.projects;
      const rows = consoleRows({
        windows: this.windows,
        sessions: projects.liveSessions,
        openRef: projects.openSlug,
      });
      return rows.map((row) => {
        const win = this.windows.find((w) => w.id === row.id);
        return { ...row, mark: markOf(projects.roster, win?.agent, win?.kind === "console") };
      });
    },

    paintMark,

    expanded() {
      return !this.folded;
    },

    headText() {
      return `CONSOLES ${this.rows().length}`;
    },

    emptyShown() {
      return this.rows().length === 0;
    },

    emptyText() {
      return "No consoles in this project yet. + opens one.";
    },

    select(row: { id: string }) {
      this.selected = row.id;
    },

    isSelected(row: { id: string }) {
      return this.selected === row.id;
    },

    rowClass(row: { id: string; cls: string }) {
      return this.isSelected(row) ? `${row.cls} selected` : row.cls;
    },

    // Shows the console on the canvas and gives its terminal the focus.
    reveal(row: { id: string }) {
      this.select(row);
      showConsoleWindow(
        this.$store.tabs,
        () => {
          void this.$nextTick(() => {
            WBConsole.reveal(row.id)?._term?.term.focus();
          });
        },
        row.id,
      );
    },

    revealSelected() {
      const row = this.rows().find((r) => this.isSelected(r));
      if (row) this.reveal(row);
    },

    toggle() {
      this.folded = !this.folded;
      WBView.patch({ consolesFolded: this.folded });
    },
  });
}
