/* ---------------------------------------------------------------------------
   The project menu and the Worktrees modal (ADR-0100 D12): the Alpine
   component `wbWorktreesDialog`.

   The `⋯` button of a project row (`wb-project-row.part.html`) sends
   `workbench:project-menu`; the menu opens under it. Its one item, Worktrees,
   shows how many Agent worktrees are finished and opens the modal.

   The modal's rows are the `trees` of the `worktree.list` listing the store
   `checkouts` holds; the page computes no state of its own. A segmented
   control shows the trees Ralphy made, the others, or all. Remove and Remove
   finished send the Spawn verb `worktree.gc`, then read the listing again. A
   tree with uncommitted changes or commits no branch holds is removed with
   `discard` only after the operator said yes to a confirm that names what
   would be lost.

   It reaches `shell()` only through the names in its `uses` (ADR-0073 D4).
   `main.ts` registers it (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { isRecord } from "./wb-api.ts";
import { WBFail } from "./wb-fail.ts";
import { WBProject } from "./wb-project.ts";
import type { Project } from "./wb-project.ts";
import { EMPTY_WORDS, STATE_WORDS, inTab, rowsOf } from "./wb-worktrees-rows.ts";
import type { TreeRow, TreeTab } from "./wb-worktrees-rows.ts";
import { sendWindow } from "./wb-events.ts";

const text = (v: unknown) => (typeof v === "string" ? v : "");
const records = (v: unknown) =>
  Array.isArray(v) ? v.filter((x): x is Record<string, unknown> => isRecord(x)) : [];
const stateWord = (v: unknown) =>
  Object.entries(STATE_WORDS).find(([state]) => state === v)?.[1] ?? text(v);

// The sentence about the trees a `worktree.gc` run left, or "". The output is
// the CLI's one JSON line (`CollectReport`); other text says nothing.
function reportNote(output: string) {
  let report: unknown;
  try {
    report = JSON.parse(output);
  } catch {
    return "";
  }
  if (!isRecord(report)) return "";
  const kept = records(report["kept"]).map(
    (k) => `Kept ${text(k["path"])}: ${stateWord(k["reason"])}`,
  );
  const refused = records(report["refused"]).map(
    (r) => `Could not remove ${text(r["path"])}: ${text(r["error"])}`,
  );
  return [...kept, ...refused].join(". ");
}

// The failure an ended `worktree.gc` says, or "" when it succeeded.
function endFailure(st: Extract<SpawnStatus, { status: "exited" | "error" }>) {
  if (st.status === "error") return WBFail.failed(st, "The daemon did not start the command.");
  return st.code === 0 ? "" : `The command ended with code ${st.code}.`;
}

// Run one `worktree.gc` to its end: its output, or the sentence of its failure.
function runGc(payload: Record<string, string | boolean>) {
  return new Promise<{ output: string; failure: string }>((resolve) => {
    let output = "";
    window.WBDaemon.spawn("worktree.gc", payload, (st) => {
      if (st.status === "output") output += st.chunk;
      else if (st.status !== "spawned") resolve({ output, failure: endFailure(st) });
    });
  });
}

// Where the menu hangs: under the `⋯` button, its right edge on the button's.
// The tab the modal opens on, typed as any tab so a later switch type-checks.
function firstTab(): TreeTab {
  return "ralphy";
}

function placeUnder(anchor: HTMLElement) {
  const r = anchor.getBoundingClientRect();
  return { top: `${r.bottom + 4}px`, right: `${window.innerWidth - r.right}px` };
}

export function wbWorktreesDialog() {
  // The `⋯` button the menu hangs from. Not in the returned object: Alpine
  // would wrap the element.
  let anchor: HTMLElement | null = null;
  const setExpanded = (on: boolean) => anchor?.setAttribute("aria-expanded", String(on));
  // Every `shell()` member this component's code or markup reads or calls.
  return component([], {
    menu: { open: false, ref: "", name: "", place: { top: "0px", right: "0px" } },
    wt: { open: false, ref: "", name: "", busy: false, error: "", note: "", tab: firstTab() },
    // The paths of the operator's trees the operator ticked.
    picked: [] as string[],
    // One dropdown at a time: the others close when this one opens. A second
    // click on the same button closes it. The listing is read again, so the
    // count is the one of now.
    openProjectMenu(p: Project, at: HTMLElement) {
      const again = this.menu.open && anchor === at;
      sendWindow(window, "workbench:menus-close");
      if (again) return;
      anchor = at;
      setExpanded(true);
      const ref = this.$store.projects.repoRef(p);
      this.menu = { open: true, ref, name: WBProject.projectName(p), place: placeUnder(at) };
      void this.$store.checkouts.ensureWorktreeListing(ref, true);
    },
    closeMenu() {
      setExpanded(false);
      this.menu.open = false;
    },
    menuPlace() {
      return this.menu.place;
    },
    menuFinished() {
      return WBProject.finishedCount(this.$store.checkouts.listingOf(this.menu.ref));
    },
    menuFinishedShown() {
      return this.menuFinished() > 0;
    },
    openFromMenu() {
      this.closeMenu();
      this.openWorktrees({ ref: this.menu.ref, name: this.menu.name });
    },
    openWorktrees(at: { ref: string; name: string }) {
      const tab = firstTab();
      this.wt = { open: true, ref: at.ref, name: at.name, busy: false, error: "", note: "", tab };
      this.picked = [];
      void this.$store.checkouts.ensureWorktreeListing(at.ref, true);
    },
    closeWorktrees() {
      this.wt.open = false;
    },
    allRows() {
      return rowsOf(this.$store.checkouts.listingOf(this.wt.ref));
    },
    rows() {
      return this.allRows().filter((r) => inTab(r, this.wt.tab));
    },
    setTab(to: TreeTab) {
      this.wt.tab = to;
    },
    tabOn(t: TreeTab) {
      return this.wt.tab === t;
    },
    tabLabel(t: TreeTab) {
      const all = this.allRows();
      if (t === "all") return "All";
      const n = all.filter((r) => inTab(r, t)).length;
      return `${t === "ralphy" ? "Ralphy" : "Other"} (${n})`;
    },
    otherNoteShown() {
      return this.wt.tab === "other";
    },
    emptyText() {
      if (this.allRows().length === 0) return "Reading the list of working trees…";
      return this.rows().length > 0 ? "" : EMPTY_WORDS[this.wt.tab];
    },
    listNote() {
      const listing = this.$store.checkouts.listingOf(this.wt.ref);
      if (!listing || listing.trees) return "";
      return "Could not list every working tree. Showing the worktrees of the project only.";
    },
    finished() {
      return WBProject.finishedCount(this.$store.checkouts.listingOf(this.wt.ref));
    },
    cleanLabel() {
      return `Remove ${this.finished()} finished`;
    },
    cleanShown() {
      return this.finished() > 0 && this.wt.tab !== "other";
    },
    cleanBlocked() {
      return this.wt.busy || this.finished() === 0;
    },
    copyPath(row: TreeRow) {
      // A refused write (an unfocused window) loses only this copy.
      navigator.clipboard.writeText(row.path).catch(() => {});
    },
    // A finished tree goes at once; a tree that would lose work asks first.
    async removeTree(row: TreeRow) {
      if (!row.removable || row.removeOff || this.wt.busy) return;
      if (row.loss === "") {
        await this.gc({ repo: this.wt.ref, path: row.path });
        return;
      }
      const yes = await this.$store.modals.askConfirm({
        title: "Remove agent worktree",
        message: `Remove ${row.path}? ${row.loss}`,
        confirmLabel: "Remove",
        danger: true,
      });
      if (yes) await this.gc({ repo: this.wt.ref, path: row.path, discard: true });
    },
    pickColumn() {
      return this.rows().some((r) => r.pickable);
    },
    pickClass() {
      return { "worktrees-picking": this.pickColumn() };
    },
    isPicked(row: TreeRow) {
      return this.picked.includes(row.path);
    },
    togglePick(row: TreeRow) {
      const rest = this.picked.filter((p) => p !== row.path);
      this.picked = rest.length < this.picked.length ? rest : [...rest, row.path];
    },
    // The ticked paths that the tab shows.
    pickedShown() {
      return this.rows().filter((r) => r.pickable && this.isPicked(r));
    },
    allPicked() {
      const pickable = this.rows().filter((r) => r.pickable);
      return pickable.length > 0 && pickable.every((r) => this.isPicked(r));
    },
    togglePickAll() {
      const none = this.allPicked();
      this.picked = none
        ? []
        : this.rows()
            .filter((r) => r.pickable)
            .map((r) => r.path);
    },
    removePickedShown() {
      return this.pickedShown().length > 0;
    },
    removePickedLabel() {
      return `Remove ${this.pickedShown().length} selected`;
    },
    // One clean removal per ticked tree; a tree with changes stays, and so do branches.
    async removePicked() {
      const paths = this.pickedShown().map((r) => r.path);
      if (paths.length === 0 || this.wt.busy) return;
      const yes = await this.$store.modals.askConfirm({
        title: "Remove worktrees",
        message:
          `Remove ${paths.length} worktree(s)? A worktree with changes stays. ` +
          "Their branches stay.",
        confirmLabel: "Remove",
        danger: true,
      });
      if (!yes) return;
      const notes: string[] = [];
      for (const path of paths) {
        await this.gc({ repo: this.wt.ref, path });
        notes.push(this.wt.error || this.wt.note);
      }
      this.picked = [];
      this.wt.note = notes.filter((n) => n !== "").join(". ");
      this.wt.error = "";
    },
    async cleanFinished() {
      if (this.cleanBlocked()) return;
      await this.gc({ repo: this.wt.ref });
    },
    async gc(payload: Record<string, string | boolean>) {
      const ref = this.wt.ref;
      this.wt.busy = true;
      this.wt.error = "";
      this.wt.note = "";
      const { output, failure } = await runGc(payload);
      this.wt.busy = false;
      this.wt.error = failure;
      this.wt.note = failure === "" ? reportNote(output) : "";
      await this.$store.checkouts.ensureWorktreeListing(ref, true);
    },
    init() {
      window.addEventListener("workbench:project-menu", (e) => {
        this.openProjectMenu(e.detail.project, e.detail.anchor);
      });
      window.addEventListener("workbench:menus-close", () => {
        this.closeMenu();
      });
    },
  });
}
