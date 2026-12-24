/* ---------------------------------------------------------------------------
   The Consoles view of the Projects sidebar: the consoles of the open
   project, above Files (docs/design-system/consoles-view.md).

   `wbConsolesView` holds the desk list, read at start and on
   `workbench:consoles-changed`, and the fold, which the browser keeps in the
   per-client view (`wb-client-view.ts`). The rows join the desk list to the
   session rows of the store `projects` (`wb-consoles-view-rows.ts`).

   One clock runs while a row needs it and the sidebar is open and the tab is
   visible: every 90 ms for a working row, every second for the times, and
   never faster than a second under reduced motion.

   `main.ts` registers it as `wbConsolesView`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { WBView } from "./wb-client-view.ts";
import { showConsoleWindow } from "./wb-console-place.ts";
import { markOf, paintMark } from "./wb-consoles-view-mark.ts";
import { WBConsoleName } from "./wb-console-name.ts";
import {
  flash,
  focusConsole,
  hiddenByMaximized,
  isTap,
  windowInView,
} from "./wb-consoles-view-gestures.ts";
import { rowMenu } from "./wb-consoles-view-menu.ts";
import { consoleRows } from "./wb-consoles-view-rows.ts";
import type { DeskWindow } from "./wb-consoles-view-rows.ts";
import {
  AGE_MS,
  SPIN_MS,
  agentOf,
  clockPeriod,
  fainter,
  limitShown,
  rowLook,
  spinnerFrame,
  stopTitle,
} from "./wb-consoles-view-state.ts";
import type { RowLook, RowStop } from "./wb-consoles-view-state.ts";
import { ageText } from "./wb-attention.ts";

function reducedMotion() {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function wbConsolesView() {
  // It reads and closes the sidebar of `shell()`.
  return component(["sideOpen"], {
    windows: [] as DeskWindow[],
    folded: WBView.read()?.consolesFolded === true,
    selected: null as string | null,
    tick: 0,
    now: Date.now(),
    // The tab is visible: a hidden tab runs no clock.
    visible: document.visibilityState !== "hidden",
    // `prefers-reduced-motion`, read once per beat, not once per row.
    reduced: false,
    _timer: 0,
    _period: 0,

    init() {
      this.reread();
      document.addEventListener("workbench:consoles-changed", () => {
        this.reread();
      });
      document.addEventListener("workbench:consoles-unfold", () => {
        this.unfold();
      });
      document.addEventListener("workbench:console-menu", (e) => {
        this.contextMenu(e.detail, e.detail);
      });
      document.addEventListener("visibilitychange", () => {
        this.visible = document.visibilityState !== "hidden";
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
        const { state, since, tasks, stop } = agentOf(projects.liveSessions, row.id);
        const plain = win?.kind === "console";
        const look = fainter(rowLook(state, plain, win?.running === true), tasks.faint);
        const mark = markOf(projects.roster, win?.agent, plain);
        const waiting = look.dot.split(" ").includes("waiting");
        return { ...row, mark, look, waiting, tasks, stop, since: state === null ? "" : since };
      });
    },

    frame() {
      return spinnerFrame(this.reduced ? 0 : this.tick);
    },

    ageOf(row: { since: string }) {
      return ageText(row.since, this.now);
    },

    // The clock of a usage limit stands in the place of the dot.
    limitShown(row: { stop: RowStop; exited: boolean }) {
      return !row.exited && limitShown(row.stop, this.now);
    },

    dotShown(row: { stop: RowStop; exited: boolean; look: RowLook }) {
      return row.look.dotShown && !this.limitShown(row);
    },

    stopTitle(row: { stop: RowStop }) {
      return stopTitle(row.stop, this.now);
    },

    // Starts, retimes or stops the one clock; the markup runs it as an effect.
    // The clock runs only with the sidebar open and the tab visible.
    syncClock() {
      const rows = this.sideOpen && this.visible && this.expanded() ? this.rows() : [];
      this.reduced = reducedMotion();
      const period = clockPeriod(rows, this.reduced);
      if (period === this._period) return;
      window.clearInterval(this._timer);
      // A clock that starts again shows the ages of now, not of when it stopped.
      if (this._period === 0) this.now = Date.now();
      this._period = period;
      if (period === 0) return;
      this._timer = window.setInterval(() => {
        this.beat();
      }, period);
    },

    beat() {
      this.reduced = reducedMotion();
      if (this._period === SPIN_MS) this.tick += 1;
      const at = Date.now();
      if (at - this.now >= AGE_MS) this.now = at;
    },

    paintMark,

    expanded() {
      return !this.folded;
    },

    headText() {
      return `CONSOLES ${this.rows().length}`;
    },

    waitingCount() {
      return this.rows().filter((row) => row.waiting).length;
    },

    hasWaiting() {
      return this.waitingCount() > 0;
    },

    waitingText() {
      return this.hasWaiting() ? `· ${this.waitingCount()} waiting` : "";
    },

    // Goes to the first waiting row after the selected one, in list order, wrapping.
    nextWaiting() {
      const rows = this.rows();
      const at = rows.findIndex((row) => this.isSelected(row));
      const waiting = rows.filter((row, i) => row.waiting && i > at);
      const next = waiting[0] ?? rows.find((row) => row.waiting);
      if (!next) return;
      this.reveal(next);
      void this.$nextTick(() =>
        document
          .querySelector(`.console-row[data-console="${next.id}"]`)
          ?.scrollIntoView({ block: "nearest" }),
      );
    },

    emptyShown() {
      return this.rows().length === 0;
    },

    emptyText() {
      return "No consoles. Press + to open one.";
    },

    select(row: { id: string }) {
      this.selected = row.id;
    },

    // A click selects the row and flashes its window when it is in view; the
    // canvas does not move. A tap closes the sidebar and shows the console.
    click(row: { id: string }, ev?: { pointerType?: string }) {
      if (isTap(ev)) {
        this.sideOpen = false;
        this.reveal(row);
        return;
      }
      this.select(row);
      const win = windowInView(this.$store.tabs.active, row.id);
      if (win) flash(win);
    },

    contextMenu(row: { id: string }, ev: { clientX: number; clientY: number }) {
      this.select(row);
      this.$store.tabs.renderMenu(
        ev.clientX,
        ev.clientY,
        rowMenu(row, {
          canvasHidden: hiddenByMaximized(this.$store.tabs.active, row.id),
          onCanvas: () => {
            this.reveal(row);
          },
          inTab: () => {
            this.openInTab(row.id);
          },
          repaint: () => {
            this.contextMenu(row, ev);
          },
        }),
      );
    },

    isSelected(row: { id: string }) {
      return this.selected === row.id;
    },

    rowClass(row: { id: string; cls: string; look: { cls: string } }) {
      const cls = `${row.cls} ${row.look.cls}`.trim();
      return this.isSelected(row) ? `${cls} selected` : cls;
    },

    // Shows the console on the canvas and gives its terminal the focus. Under a
    // maximized console the canvas is hidden, so the console gets its own tab.
    reveal(row: { id: string }) {
      this.select(row);
      if (hiddenByMaximized(this.$store.tabs.active, row.id)) {
        this.openInTab(row.id);
        return;
      }
      showConsoleWindow(
        this.$store.tabs,
        () => {
          void this.$nextTick(() => {
            WBConsole.reveal(row.id, true)?._term?.term.focus();
          });
        },
        row.id,
      );
    },

    openInTab(id: string) {
      const win = this.windows.find((w) => w.id === id);
      this.$store.tabs.openConsoleTab(
        id,
        WBConsoleName.consoleLabel(win?.name ?? "", win?.agent ?? null),
      );
      void this.$nextTick(() => {
        focusConsole(id);
      });
    },

    revealSelected() {
      const row = this.rows().find((r) => this.isSelected(r));
      if (row) this.reveal(row);
    },

    unfold() {
      if (!this.folded) return;
      this.folded = false;
      WBView.patch({ consolesFolded: false });
    },

    toggle() {
      this.folded = !this.folded;
      WBView.patch({ consolesFolded: this.folded });
    },
  });
}
