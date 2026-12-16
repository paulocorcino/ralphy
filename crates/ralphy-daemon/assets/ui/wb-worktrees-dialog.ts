/* ---------------------------------------------------------------------------
   The project menu and the Worktrees modal (ADR-0100 D12): the Alpine
   component `wbWorktreesDialog`.

   The `⋯` button of a project row (`wb-project-row.part.html`) sends
   `workbench:project-menu`; the menu opens under it. Worktrees shows how many
   Agent worktrees are finished and opens the modal; Remove from Ralphy
   unregisters the project.

   The modal's rows are the `trees` of the `worktree.list` listing the store
   `checkouts` holds; the page computes no state of its own. A segmented
   control shows the trees Ralphy made, the others, or all. Remove and Remove
   finished send the Spawn verb `worktree.gc`, then read the listing again. A
   tree with uncommitted changes or commits no branch holds is removed with
   `discard` only after the operator said yes to a confirm that names what
   would be lost. A tree of the operator always asks first, and its branch
   stays.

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
import {
  endText,
  progressText,
  removeDone,
  removeNext,
  startRemoval,
} from "./wb-worktrees-removal.ts";
import type { Removal } from "./wb-worktrees-removal.ts";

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

// Remove one ticked tree of `ref`: "" when it went, else the sentence of why not.
async function removeOne(ref: string, row: TreeRow) {
  const discard = row.loss !== "";
  const payload = { repo: ref, path: row.path, ...(discard ? { discard } : {}) };
  const { output, failure } = await runGc(payload);
  return failure === "" ? reportNote(output) : failure;
}

// The confirm of one removal: what it loses, and for a tree of the operator,
// that Ralphy did not make it and its branch stays.
function removeMessage(row: TreeRow) {
  if (!row.operator) return `Remove ${row.path}? ${row.loss}`;
  const loss = row.loss === "" ? "It has no changes." : row.loss;
  return `Ralphy did not make ${row.path}. Remove it? ${loss} Its branch stays.`;
}

// The confirm of a removal of the ticked trees: how many lose work.
function removePickedMessage(rows: TreeRow[]) {
  const losing = rows.filter((r) => r.loss !== "").length;
  const loss =
    losing === 0
      ? "None of them has changes."
      : `${losing} of them have uncommitted changes or commits that no branch ` +
        "holds, and these will be lost.";
  return `Remove ${rows.length} worktree(s)? ${loss} Their branches stay.`;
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
  let menuProject: Project | null = null;
  const setExpanded = (on: boolean) => anchor?.setAttribute("aria-expanded", String(on));
  const noRemovals: Record<string, Removal> = {};
  // Every `shell()` member this component's code or markup reads or calls.
  return component(["removeProject"], {
    menu: { open: false, ref: "", name: "", place: { top: "0px", right: "0px" } },
    wt: { open: false, ref: "", name: "", busy: false, error: "", note: "", tab: firstTab() },
    // The paths of the operator's trees the operator ticked.
    picked: [] as string[],
    // The removal of ticked trees that runs, by project ref. Not in `wt`, so a
    // close and an open of the modal keep it.
    removals: noRemovals,
    // The paths of the rows that show every origin.
    expanded: [] as string[],
    // One dropdown at a time: the others close when this one opens. A second
    // click on the same button closes it. The listing is read again, so the
    // count is the one of now.
    openProjectMenu(p: Project, at: HTMLElement) {
      const again = this.menu.open && anchor === at;
      sendWindow(window, "workbench:menus-close");
      if (again) return;
      anchor = at;
      menuProject = p;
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
    removeFromMenu() {
      this.closeMenu();
      if (menuProject !== null) void this.removeProject(menuProject);
    },
    openWorktrees(at: { ref: string; name: string }) {
      const tab = firstTab();
      this.wt = { open: true, ref: at.ref, name: at.name, busy: false, error: "", note: "", tab };
      this.picked = [];
      this.expanded = [];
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
    whereText(row: TreeRow) {
      return this.expanded.includes(row.path) ? row.whereAll : row.where;
    },
    moreLabel(row: TreeRow) {
      return this.expanded.includes(row.path) ? "Show less" : "Show more";
    },
    toggleMore(row: TreeRow) {
      const rest = this.expanded.filter((p) => p !== row.path);
      this.expanded = rest.length < this.expanded.length ? rest : [...rest, row.path];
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
      return this.removeBlocked() || this.finished() === 0;
    },
    running(): Removal | undefined {
      return this.removals[this.wt.ref];
    },
    removeBlocked() {
      return this.wt.busy || this.running() !== undefined;
    },
    rowRemoveOff(row: TreeRow) {
      return row.removeOff || this.removeBlocked();
    },
    progressShown() {
      return this.running() !== undefined;
    },
    progressText() {
      const run = this.running();
      return run ? progressText(run) : "";
    },
    copyPath(row: TreeRow) {
      // A refused write (an unfocused window) loses only this copy.
      navigator.clipboard.writeText(row.path).catch(() => {});
    },
    // A finished agent tree goes at once; a tree that would lose work, and a
    // tree of the operator, ask first.
    async removeTree(row: TreeRow) {
      if (!row.removable || this.rowRemoveOff(row)) return;
      const discard = row.loss !== "";
      if (!discard && !row.operator) {
        await this.gc({ repo: this.wt.ref, path: row.path });
        return;
      }
      const yes = await this.$store.modals.askConfirm({
        title: row.operator ? "Remove worktree" : "Remove agent worktree",
        message: removeMessage(row),
        confirmLabel: "Remove",
        danger: true,
      });
      if (!yes) return;
      await this.gc({ repo: this.wt.ref, path: row.path, ...(discard ? { discard } : {}) });
    },
    pickColumn() {
      return this.rows().some((r) => r.pickable);
    },
    rowClass(row: TreeRow) {
      const run = this.running();
      return {
        "worktrees-picking": this.pickColumn(),
        "is-queued": run?.queued.includes(row.path) ?? false,
        "is-removing": run?.current === row.path,
      };
    },
    isPicked(row: TreeRow) {
      return this.picked.includes(row.path);
    },
    togglePick(row: TreeRow) {
      const rest = this.picked.filter((p) => p !== row.path);
      this.picked = rest.length < this.picked.length ? rest : [...rest, row.path];
    },
    // The folder the "Select folder" list shows; "" is its first option.
    folderPick: "",
    // The folders that hold the operator's trees of the tab, with a count.
    pickFolders() {
      const counts = new Map<string, number>();
      for (const r of this.rows().filter((x) => x.pickable)) {
        counts.set(r.folder, (counts.get(r.folder) ?? 0) + 1);
      }
      return [...counts].map(([folder, n]) => ({ folder, label: `${folder} (${n})` }));
    },
    pickFoldersShown() {
      return this.pickFolders().length > 1;
    },
    // Tick every operator's tree in the chosen folder, then show the prompt again.
    pickFolder() {
      const folder = this.folderPick;
      this.folderPick = "";
      if (folder === "") return;
      const inFolder = this.rows().filter((r) => r.pickable && r.folder === folder);
      const rest = this.picked.filter((p) => !inFolder.some((r) => r.path === p));
      this.picked = [...rest, ...inFolder.map((r) => r.path)];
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
    // One removal per ticked tree, after one confirm that counts what is lost.
    // Branches stay. The project is read once: the modal may open another one
    // while the run goes on.
    async removePicked() {
      const rows = this.pickedShown();
      if (rows.length === 0 || this.removeBlocked()) return;
      const yes = await this.$store.modals.askConfirm({
        title: "Remove worktrees",
        message: removePickedMessage(rows),
        confirmLabel: "Remove",
        danger: true,
      });
      if (!yes) return;
      const ref = this.wt.ref;
      this.picked = [];
      this.wt.error = "";
      this.wt.note = "";
      const fresh = startRemoval(rows.map((r) => r.path));
      this.removals[ref] = fresh;
      // The stored one: Alpine sees a change made through it.
      const run = this.removals[ref] ?? fresh;
      for (const row of rows) {
        removeNext(run, row.path);
        removeDone(run, await removeOne(ref, row));
        await this.$store.checkouts.ensureWorktreeListing(ref, true);
      }
      delete this.removals[ref];
      if (this.wt.ref === ref) this.wt.note = run.notes.join(". ");
      this.$store.modals.toast(endText(run));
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
