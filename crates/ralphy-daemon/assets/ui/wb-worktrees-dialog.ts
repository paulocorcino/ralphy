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
import type { Listing, Project, Tree } from "./wb-project.ts";
import { sendWindow } from "./wb-events.ts";

/** Which trees the modal shows. */
export type TreeTab = "ralphy" | "other" | "all";

/** One row of the modal. */
export type TreeRow = {
  path: string;
  /** The last folder of the path. */
  name: string;
  /** The folder that holds it, its origin and its branch, joined by " · ". */
  where: string;
  kind: string;
  origin: string;
  state: string;
  /** The word of the badge, or "" for no badge. */
  badge: string;
  /** The class of the badge: `badge` and its tone. */
  badgeClass: string;
  icon: string;
  /** Ralphy made the tree: an Agent worktree or a Checkout. */
  ralphy: boolean;
  /** The tree has a Remove button: only an Agent worktree has one. */
  removable: boolean;
  /** The button is there and turned off. */
  removeOff: boolean;
  removeTitle: string;
  /** What a removal would lose, or "" when it loses nothing. */
  loss: string;
  /** A tree of the operator: it has a checkbox, and goes only when clean. */
  pickable: boolean;
};

const KIND_WORDS: Record<Tree["kind"], string> = {
  primary: "Primary",
  checkout: "Worktree",
  "agent-worktree": "Agent worktree",
  operator: "Not made by an agent in Ralphy",
};

const STATE_WORDS: Record<Tree["state"], string> = {
  finished: "Finished",
  "pending-changes": "Uncommitted changes",
  "unique-commits": "Commits no branch holds",
  "locked-live": "Locked by a running process",
  "origin-live": "Its console or run is still working",
  "not-agent": "—",
};

// The badge of an Agent worktree, by state: its word and its tone.
const STATE_BADGES: Record<Tree["state"], [string, string]> = {
  finished: ["Finished", "tone-gold"],
  "pending-changes": ["Uncommitted changes", "tone-warn"],
  "unique-commits": ["Commits not in a branch", "tone-warn"],
  "locked-live": ["Locked", "tone-live"],
  "origin-live": ["Working", "tone-live"],
  "not-agent": ["", ""],
};

const KIND_ICONS: Record<Tree["kind"], string> = {
  primary: "house",
  checkout: "folder-git-2",
  "agent-worktree": "bot",
  operator: "folder",
};

// Why Remove is turned off, by state; a state not here leaves it on.
const OFF_REASONS: Partial<Record<Tree["state"], string>> = {
  "origin-live": "The console or run that made this worktree is still working.",
  "locked-live": "A running process holds the lock of this worktree.",
};

// What a removal loses, by state (the confirm says it).
const LOSSES: Partial<Record<Tree["state"], string>> = {
  "pending-changes": "Its uncommitted changes will be lost.",
  "unique-commits": "Its commits that no branch holds will be lost.",
};

const EMPTY_WORDS: Record<TreeTab, string> = {
  ralphy:
    "No agent worktrees. Ralphy lists one here when an agent in a console or " +
    "a run makes a worktree.",
  other: "No other worktrees.",
  all: "No worktrees.",
};

// `console:7` by `claude` reads "Console 7 · claude".
function originWord(o: Tree["origins"][number]) {
  const [what, id] = o.origin.split(/:(.*)/su);
  const word = what === "run" ? "Run" : "Console";
  return `${word} ${id ?? ""} · ${o.vendor}`;
}

// The folder that holds `path`, relative to the primary when it is inside it.
function folderOf(path: string, primary: string) {
  const parent = path.slice(0, Math.max(path.lastIndexOf("/"), 0));
  const inside = parent.startsWith(`${primary}/`);
  return inside ? parent.slice(primary.length + 1) : parent;
}

function badgeOf(t: Tree): [string, string] {
  if (t.kind === "primary") return ["Main", "tone-info"];
  if (t.kind === "checkout") return ["Checkout", ""];
  return STATE_BADGES[t.state];
}

function treeRow(t: Tree, primary: string): TreeRow {
  const off = OFF_REASONS[t.state];
  const origin = t.origins.length > 0 ? t.origins.map(originWord).join(", ") : "";
  const folder = t.kind === "primary" ? "Main checkout" : folderOf(t.path, primary);
  const [badge, tone] = badgeOf(t);
  return {
    path: t.path,
    name: t.kind === "primary" ? t.path : t.path.slice(t.path.lastIndexOf("/") + 1),
    where: [folder, origin, t.branch].filter((s) => s !== "").join(" · "),
    kind: KIND_WORDS[t.kind],
    origin: origin === "" ? "—" : origin,
    state: STATE_WORDS[t.state],
    badge,
    badgeClass: `badge ${tone}`,
    icon: KIND_ICONS[t.kind],
    ralphy: t.kind === "agent-worktree" || t.kind === "checkout",
    removable: t.kind === "agent-worktree",
    removeOff: off !== undefined,
    removeTitle: off ?? "Remove this worktree",
    loss: LOSSES[t.state] ?? "",
    pickable: t.kind === "operator",
  };
}

// A row of the old list, shown when the CLI could not list every tree.
function plainRow(t: Pick<Tree, "path" | "kind" | "branch">, primary: string): TreeRow {
  return {
    ...treeRow({ ...t, origins: [], state: "not-agent", outside_root: false }, primary),
    removable: false,
    removeOff: true,
    removeTitle: "",
    pickable: false,
  };
}

function rowsOf(listing: Listing | null) {
  if (!listing) return [];
  const primary = listing.primary;
  if (listing.trees) return listing.trees.map((t) => treeRow(t, primary));
  return [
    plainRow({ path: primary, kind: "primary", branch: "" }, primary),
    ...listing.worktrees.map((w) => plainRow({ ...w, kind: "checkout" }, primary)),
  ];
}

function inTab(row: TreeRow, tab: TreeTab) {
  switch (tab) {
    case "ralphy":
      return row.ralphy;
    case "other":
      return !row.ralphy;
    case "all":
      return true;
    default:
      return tab satisfies never;
  }
}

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
