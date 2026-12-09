/* ---------------------------------------------------------------------------
   The toolbar of the Consoles tab: the Alpine component `wbConsoleMenus`,
   on the toolbar of the tab bar. It holds the Fence and Note menus and the
   Alt+Shift+F<n> keys. The Consoles menu is `wbConsoleMenu` in
   `wb-console-menu.ts`; the columns inside the tab are `wbColumns` in
   `wb-consoles-tab.ts`.

   It reaches `shell()` only through the names in its `uses` (ADR-0073 D4).
   One dropdown at a time: every menu trigger sends `workbench:menus-close`,
   and `shell()` and the components hear it and close their own menus.

   `main.ts` registers it (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { sendWindow } from "./wb-events.ts";
import { bindCommand } from "./wb-commands.ts";

/** A row of the Note menu (`WBNotes.list`). */
type NoteItem = ReturnType<Window["WBNotes"]["list"]>[number];

export function wbConsoleMenus() {
  // Every `shell()` member this component's code or markup reads or calls.
  return component([], {
    // The fence picker (#343): a SNAPSHOT taken when the menu opens, because
    // the fences live in the DOM.
    fenceMenu: false,
    fenceItems: [] as ReturnType<typeof WBConsole.fenceList>,
    // The note picker (ADR-0064 §§9–10): a SNAPSHOT on open, like the one
    // above — the cards live in the DOM and the desk, not in Alpine state.
    noteMenu: false,
    noteItems: [] as NoteItem[],
    isMac: /Mac|iPhone|iPad/u.test(navigator.platform || navigator.userAgent || ""),
    fenceMenuHead() {
      return this.fenceItems.length > 0 ? "Fences on the stage" : "No fences yet";
    },
    noteMenuHead() {
      return this.noteItems.length > 0 ? "Notes on the stage" : "No notes yet";
    },
    noteTopTitle(n: NoteItem) {
      if (n.away) return "This note is in a detached window";
      return n.onTop ? "Put back" : "Keep on top";
    },
    noteTopIcon(n: NoteItem) {
      return n.onTop ? "bi-pin-fill" : "bi-pin-angle";
    },
    // The fence cap, stated before the click. Read off `fenceItems` (the
    // snapshot `toggleFenceMenu` takes), NOT `WBConsole.atFenceCap()`:
    // MEASURED, the module's fence array is not Alpine state, so a binding on
    // it never re-evaluated. The module stays the AUTHORITY for the gesture
    // (`newFence`), so a stale snapshot can never create a thirteenth fence.
    fenceAtCap() {
      return this.fenceItems.length >= window.WBConsole.FENCE_MAX;
    },
    fenceCapMessage() {
      return `Maximum of ${window.WBConsole.FENCE_MAX} fences. Remove one to add another.`;
    },
    fenceCapReason() {
      return this.fenceAtCap() ? this.fenceCapMessage() : "Draw a named fence on the stage";
    },
    newFence() {
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      // The menu closes BEFORE the fence is drawn, or its list goes stale.
      this.fenceMenu = false;
      // The module decides; `false` is its refusal at the cap, and saying so is
      // this layer's job (`wb-console.ts` reaches no shell).
      if (WBConsole.createFence() === false) this.$store.modals.flash(this.fenceCapMessage());
    },

    // ONE dropdown at a time: each trigger sends `workbench:menus-close`
    // before toggling its own. The shell, this toolbar and the columns list
    // each hear it and close their own menus.
    closeMenus() {
      sendWindow(window, "workbench:menus-close");
    },
    closeOwnMenus() {
      this.fenceMenu = false;
      this.noteMenu = false;
    },
    // The note cap, stated before the click — `fenceAtCap`'s shape, and for
    // the same reason: the module's array is not Alpine state, so a binding on
    // it would never re-evaluate.
    noteAtCap() {
      return this.noteItems.length >= 32;
    },
    noteCapReason() {
      if (this.$store.projects.openSlug === null) {
        return "Open a project first. A note is saved in its checkout.";
      }
      if (this.noteAtCap()) return "Maximum of 32 notes. Close one to add another.";
      return "Write a note on the stage";
    },
    toggleNoteMenu() {
      this.noteItems = window.WBNotes.list();
      const was = this.noteMenu;
      this.closeMenus();
      this.noteMenu = !was;
    },
    // A new note (ADR-0064 §9): no dialog. The card lands in the middle of
    // what the operator is looking at, in the project's selected checkout —
    // where the file will be written is a field in the card's own footer.
    newNote() {
      const slug = this.$store.projects.openSlug;
      if (slug === null || slug === "") return;
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      this.noteMenu = false;
      // AFTER the tab is laid out, as `showConsoleWindow`: a `display:none` tab
      // measures a 0×0 viewport and every card would land at the origin.
      void this.$nextTick(() => {
        const ws = document.querySelector<HTMLElement>("#workspace");
        window.WBNotes.create({
          repo: slug,
          checkout: window.WBConsole.checkoutOf(slug),
          viewport: { width: ws?.clientWidth ?? 0, height: ws?.clientHeight ?? 0 },
          offset: { left: ws?.scrollLeft ?? 0, top: ws?.scrollTop ?? 0 },
        });
      });
    },

    // The note list is the map too (ADR-0064 §10): the row slides the plane to
    // the card.
    jumpNote(id: string) {
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      this.noteMenu = false;
      // As `showConsoleWindow`: a `display:none` tab measures a 0×0 viewport.
      void this.$nextTick(() => {
        window.WBNotes.jump(id);
      });
    },
    // Keep a card on top, or put it back (ADR-0064, 2026-09-26 amendment).
    // The menu closes on the way on top so the card is in view; putting back
    // keeps it open and redraws the rows.
    toggleOnTop(n: NoteItem) {
      if (n.away) return;
      if (n.onTop) {
        window.WBNotes.putBack();
        this.noteItems = window.WBNotes.list();
        return;
      }
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      this.noteMenu = false;
      // As `jumpNote`: a `display:none` tab measures a 0×0 viewport.
      void this.$nextTick(() => {
        window.WBNotes.keepOnTop(n.id);
      });
    },

    // The fence list is the map (#343). Snapshot on open, like the note picker.
    toggleFenceMenu() {
      this.fenceItems = WBConsole.fenceList();
      const was = this.fenceMenu;
      this.closeMenus();
      this.fenceMenu = !was;
    },
    jumpFence(id: string) {
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      this.fenceMenu = false;
      // As `showConsoleWindow`: a `display:none` tab measures 0.
      void this.$nextTick(() => {
        WBConsole.jumpToFence(id);
      });
    },
    // Alt+Shift+F<n> → the n-th fence, up to F12 (the fence cap). MEASURED
    // (Chromium 148): Alt+Shift+F10/F11/F12 all reach the document —
    // `Shift+F10`, F11 and F12 want their exact combo, and Alt takes this out
    // of their way. The ROW carries only its own key; the modifier pair is a
    // legend in the head.
    fenceShortcutLabel(n: number) {
      return `F${n}`;
    },
    fenceShortcutHint() {
      return this.isMac ? "⌥⇧F<n>" : "Alt+Shift+F<n>";
    },

    // Ordinal, not id: the row's position in `fenceList()`, read LIVE (the
    // menu's snapshot may be stale). Null while the consoles tab is hidden.
    fenceAt(n: number) {
      if (this.$store.tabs.active !== "consoles") return null;
      return WBConsole.fenceList()[n - 1] ?? null;
    },
    // Returns whether it landed.
    jumpFenceAt(n: number) {
      const f = this.fenceAt(n);
      if (!f) return false;
      this.fenceMenu = false;
      return WBConsole.jumpToFence(f.id) !== null;
    },

    // The listeners, added once when Alpine builds the toolbar.
    init() {
      window.addEventListener("workbench:menus-close", () => {
        this.closeOwnMenus();
      });

      // Alt+Shift+F<n> → the n-th fence, F1..F12 (the fence cap). None of the
      // reserved neighbours is hit — Alt+F4, Shift+F10, F11, F12 each want their
      // exact combo (MEASURED: with Alt+Shift held, F10–F12 reach the document).
      const fenceOf = (code: string) => this.fenceAt(Number(code.slice(1)));
      bindCommand("fence.go", {
        can: (code) => fenceOf(code) !== null,
        run: (code) => this.jumpFenceAt(Number(code.slice(1))),
        label: (code) => {
          const name = fenceOf(code)?.name ?? "";
          return `Go to the fence ${name === "" ? code.slice(1) : name}`;
        },
      });
    },
  });
}
