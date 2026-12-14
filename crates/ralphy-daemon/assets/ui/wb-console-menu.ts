/* ---------------------------------------------------------------------------
   The Consoles menu: the Alpine component `wbConsoleMenu`, behind the `+` of
   the Consoles view's head (`wb-consoles-view.part.html`). It holds the
   New-console menu with its Run field, and the Alt+Shift+<digit> and
   Alt+Shift+R keys.

   It reaches `shell()` only through the names in its `uses` (ADR-0073 D4).
   One dropdown at a time: its trigger sends `workbench:menus-close`, and it
   hears the same event and closes its menu.

   `main.ts` registers it (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { WBAgents } from "./wb-agents.ts";
import type { MenuRow } from "./wb-agents.ts";
import { markOf, paintMark } from "./wb-consoles-view-mark.ts";
import { WBFleet } from "./wb-fleet.ts";
import { WBProject } from "./wb-project.ts";
import { sendDocument, sendWindow } from "./wb-events.ts";
import { bindCommand } from "./wb-commands.ts";
import { quotaView, readQuota, startQuotaPoll } from "./wb-quota.ts";
import type { QuotaAgent, QuotaReply, QuotaView } from "./wb-quota.ts";

type QuotaRow = MenuRow & { quota: Pick<QuotaView, "has" | "details"> };

/** Open a console of `agent` in the open project, on the Consoles tab. */
export function launchAgentConsole(ade: AlpineMagics["$store"], agent: string) {
  // The accelerator path calls this directly: refuse with no repo here too.
  if ((ade.projects.openSlug ?? "") === "") return;
  if (ade.tabs.active !== "consoles") ade.tabs.activate("consoles");
  // Always the primary: only the console's own title switcher moves it
  // (ADR-0063, amendment 2026-09-16 b).
  WBConsole.open({ repo: ade.projects.openSlug, agent, checkout: null });
}

export function wbConsoleMenu() {
  // Every `shell()` member this component's code or markup reads or calls.
  return component(["sideOpen", "sideView", "showSideView"], {
    agentMenu: false,
    // The console row's "Run…" field: one command line for ONE new console.
    // Never stored — the next console from the row or Alt+Shift+0 is a plain
    // shell again.
    consoleRunOpen: false,
    consoleRunText: "",
    // The last quota reply and the project it is for; the row whose details are open.
    quotaShown: { repo: "", enabled: true, agents: [] as QuotaAgent[] },
    quotaOpen: "",
    // The "New console" menu (wb-agents.ts): the roster, plus a
    // plain console pinned LAST. Each row carries an
    // Alt+Shift+<digit> accelerator, matched by physical key (e.code) so it
    // fires regardless of layout. Console is Alt+Shift+0; Alt+Shift+R opens the
    // menu with the console row's command field focused.
    // Each row carries its adapter's mark, as a row of the Consoles view does.
    // A row that offers "Try anyway" shows no digit: the digit does not open it.
    consoleItems() {
      const roster = this.$store.projects.roster;
      const openSlug = this.$store.projects.openSlug;
      const shown = this.quotaShown.repo === openSlug;
      const agents = shown ? this.quotaShown.agents : [];
      const enabled = shown ? this.quotaShown.enabled : true;
      const now = Date.now();
      return WBAgents.menuRows({ roster, openSlug }).map((it) => ({
        ...it,
        mark: markOf(roster, it.kind, it.plain),
        digitShown: !it.tryAnyway,
        quota: quotaView(
          !it.plain && roster.some((r) => r.id === it.kind && r.quota === true),
          agents.find((a) => a.agent === it.kind),
          now,
          enabled,
        ),
      }));
    },
    showQuota(repo: string, reply: QuotaReply) {
      this.quotaShown = { repo, enabled: reply.enabled, agents: reply.agents };
    },
    // The ring and the `›` open the details and never a console (ADR-0098 D20).
    toggleQuotaDetails(it: QuotaRow, event?: MouseEvent) {
      this.quotaOpen = this.quotaOpen === it.kind ? "" : it.kind;
      // A pointer click leaves no focus outline; Enter or Space (detail 0) keeps it.
      if (event !== undefined && event.detail > 0 && event.currentTarget instanceof HTMLElement) {
        event.currentTarget.blur();
      }
    },
    quotaDetailsShown(it: QuotaRow) {
      return it.quota.has && it.quota.details.length > 0 && this.quotaOpen === it.kind;
    },
    paintMark,
    isMac: /Mac|iPhone|iPad/u.test(navigator.platform || navigator.userAgent || ""),
    // The accelerator pattern, stated ONCE in the menu head (the Fence menu's
    // rule): each row carries only its digit.
    consoleShortcutHint() {
      return this.isMac ? "⌥⇧<n>" : "Alt+Shift+<n>";
    },
    // The menu head names the repo by its bare name — the owner and the
    // environment are the sidebar's to say, and neither changes which agent to
    // pick. The full ref rides the head's title.
    consoleMenuRepoName() {
      if ((this.$store.projects.openSlug ?? "") === "") return "";
      const row = this.$store.projects.projects.find(
        (p) => this.$store.projects.repoRef(p) === this.$store.projects.openSlug,
      );
      const name = row
        ? WBProject.projectName(row)
        : WBFleet.refSlug(this.$store.projects.openSlug);
      const last = name.split("/").pop() ?? "";
      return last === "" ? name : last;
    },
    consoleMenuTitle() {
      const slug = this.$store.projects.openSlug;
      return slug === null || slug === "" ? "" : this.$store.projects.projectTitle(slug);
    },
    consoleMenuHead() {
      const slug = this.$store.projects.openSlug;
      return slug === null || slug === "" ? "Home (no project open)" : this.consoleMenuRepoName();
    },
    // Every row is a launch (the menu is "New console"); `opts.tryAnyway` is
    // the unavailable row's escape hatch.
    openConsoleItem(item: MenuRow & { command?: string }, opts: { tryAnyway?: boolean } = {}) {
      if (!WBAgents.consoleIntent(item, opts)) return;
      if (item.plain) this.newPlainConsole(item.command);
      else this.newConsole(item.kind);
      this.agentMenu = false;
    },

    newConsole(agent: string) {
      launchAgentConsole(this.$store, agent);
    },
    // a bare shell in the repo dir (no agent) — the daemon's per-repo console;
    // with `command`, the shell runs it instead of a prompt and the session
    // ends with it (the console row's "Run…" field)
    newPlainConsole(command: string | null | undefined) {
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      WBConsole.open({
        repo: this.$store.projects.openSlug,
        plain: true,
        command: command === null || command === undefined || command === "" ? undefined : command,
      });
    },
    openConsoleRun() {
      this.consoleRunOpen = true;
      void this.$nextTick(() => this.$refs["consoleRun"]?.focus());
    },
    // Cancel keeps the menu open: Esc undoes only the field.
    closeConsoleRun() {
      this.consoleRunOpen = false;
      this.consoleRunText = "";
    },
    // A blank line is not a launch: the field stays open for the typing.
    // The run field sits outside the loop, so exactly one element owns the `consoleRun` ref.
    runConsoleCommand() {
      const command = WBAgents.runCommand(this.consoleRunText);
      if (command === null) return;
      this.newPlainConsole(command);
      this.closeAgentMenu();
    },
    // Alt+Shift+R: the menu, open (never toggled shut), with the field focused.
    openConsoleRunMenu() {
      this.showProjectsView();
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      this.closeMenus();
      this.agentMenu = true;
      this.openConsoleRun();
    },

    // The menu lives in the Projects view: open that view and unfold the
    // Consoles list before a key opens the menu.
    showProjectsView() {
      if (!this.sideOpen || this.sideView !== "projects") this.showSideView("projects");
      sendDocument(document, "workbench:consoles-unfold");
    },
    // From another view a digit shows the choice and launches nothing.
    openMenuFromAnotherView() {
      this.showProjectsView();
      this.closeMenus();
      this.agentMenu = true;
    },
    inProjectsView() {
      return this.sideOpen && this.sideView === "projects";
    },

    closeMenus() {
      sendWindow(window, "workbench:menus-close");
    },
    closeAgentMenu() {
      this.agentMenu = false;
      this.quotaOpen = "";
      this.closeConsoleRun();
    },
    toggleAgentMenu() {
      const was = this.agentMenu;
      this.closeMenus();
      this.agentMenu = !was;
    },

    // The listeners, added once when Alpine builds the menu.
    init() {
      window.addEventListener("workbench:menus-close", () => {
        this.closeAgentMenu();
      });
      startQuotaPoll(window, document, {
        repo: () => this.$store.projects.openSlug,
        read: readQuota,
        show: (repo, reply) => {
          this.showQuota(repo, reply);
        },
      });

      // Alt+Shift+<digit> → the menu row carrying that digit, through the SAME row
      // action as a click. R is no row: it opens the menu on the console row's
      // command field, so the digits stay a sequence of rows. A row that is
      // missing or disabled leaves the key to whoever else wants it.
      const rowOf = (code: string) =>
        this.consoleItems().find((it) => code === "Digit" + it.digit && !it.disabled);
      bindCommand("consoles.row", {
        can: (code) => rowOf(code) !== undefined,
        run: (code) => {
          const row = rowOf(code);
          if (!row) return;
          if (this.inProjectsView()) this.openConsoleItem(row);
          else this.openMenuFromAnotherView();
        },
        label: (code) => `Open a console: ${rowOf(code)?.label ?? ""}`,
      });
      bindCommand("consoles.run", {
        can: () => true,
        run: () => {
          this.openConsoleRunMenu();
        },
      });
    },
  });
}
