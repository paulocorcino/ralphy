/* ---------------------------------------------------------------------------
   The rows of the Worktrees modal (ADR-0100 D12): each tree of a
   `worktree.list` listing turned into the words, badge and buttons of its
   row, and the tab each row shows in. `wb-worktrees-dialog.ts` reads them.
   --------------------------------------------------------------------------- */
import { ageText } from "./wb-attention.ts";
import type { Listing, Tree } from "./wb-project.ts";
import { exactTime } from "./wb-time.ts";

/** Which trees the modal shows. */
export type TreeTab = "ralphy" | "other" | "all";

/** One row of the modal. */
export type TreeRow = {
  path: string;
  /** The last folder of the path. */
  name: string;
  /** The folder that holds it, its first origins, its branch and its age, joined by " · ". */
  where: string;
  /** `where` with every origin. */
  whereAll: string;
  /** How many origins `where` leaves out. */
  more: number;
  /** The folder that holds it, as git spells it: what "Select folder" picks. */
  folder: string;
  /** The subject of its last commit, or "". */
  head: string;
  /** The hash and the date of its last commit, or "". */
  headTitle: string;
  /** The tree is not under the folder of the project. */
  outside: boolean;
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
  /** The tree has a Remove button: an Agent worktree or a tree of the operator. */
  removable: boolean;
  /** The tree has a button that copies its path. */
  copyable: boolean;
  /** Ralphy did not make the tree, so a removal always asks first. */
  operator: boolean;
  /** The button is there and turned off. */
  removeOff: boolean;
  removeTitle: string;
  /** What a removal would lose, or "" when it loses nothing. */
  loss: string;
  /** A tree of the operator: it has a checkbox. */
  pickable: boolean;
};

const KIND_WORDS: Record<Tree["kind"], string> = {
  primary: "Primary",
  checkout: "Worktree",
  "agent-worktree": "Agent worktree",
  operator: "Not made by an agent in Ralphy",
};

export const STATE_WORDS: Record<Tree["state"], string> = {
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
  "pending-changes": ["Changes", "tone-warn"],
  "unique-commits": ["Commits only here", "tone-warn"],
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

export const EMPTY_WORDS: Record<TreeTab, string> = {
  ralphy:
    "No agent worktrees. Ralphy lists one here when an agent in a console or " +
    "a run makes a worktree.",
  other: "No other worktrees.",
  all: "No worktrees.",
};

// How many origins a row shows before "Show more".
const ORIGINS_SHOWN = 3;

// `console:7` by `claude` reads "Console 7 · claude".
function originWord(o: Tree["origins"][number]) {
  const [what, id] = o.origin.split(/:(.*)/su);
  const word = what === "run" ? "Run" : "Console";
  return `${word} ${id ?? ""} · ${o.vendor}`;
}

// The folder that holds `path`: relative to the primary when it is inside it,
// else its last two folders after "…/".
function folderOf(path: string, primary: string) {
  const parent = path.slice(0, Math.max(path.lastIndexOf("/"), 0));
  if (parent.startsWith(`${primary}/`)) return parent.slice(primary.length + 1);
  const parts = parent.split("/");
  return parts.length > 3 ? `…/${parts.slice(-2).join("/")}` : parent;
}

// The tree's branch, or the commit a detached tree is at.
function branchWord(t: Tree) {
  if (t.branch !== "" || !t.head) return t.branch;
  return t.head.hash;
}

// How old the last commit is: "7d ago", "now", or "" with no commit.
function ageWord(head: Tree["head"], now: number) {
  if (!head) return "";
  const age = ageText(head.date, now);
  return age === "Now" || age === "" ? "now" : `${age} ago`;
}

// The subject of the last commit, and its hash and date for the tooltip.
function headFields(head: Tree["head"]) {
  if (!head) return { head: "", headTitle: "" };
  return {
    head: head.subject,
    headTitle: `Last commit ${head.hash}, ${exactTime(head.date) || head.date}`,
  };
}

function badgeOf(t: Tree): [string, string] {
  if (t.kind === "primary") return ["Main", "tone-info"];
  if (t.kind === "checkout") return ["Checkout", ""];
  return STATE_BADGES[t.state];
}

// The fields of a row that follow from what Ralphy is to the tree.
function kindFields(t: Tree) {
  return {
    kind: KIND_WORDS[t.kind],
    icon: KIND_ICONS[t.kind],
    ralphy: t.kind === "agent-worktree" || t.kind === "checkout",
    removable: t.kind === "agent-worktree" || t.kind === "operator",
    copyable: t.kind !== "agent-worktree",
    operator: t.kind === "operator",
    pickable: t.kind === "operator",
  };
}

// The `where` line: the folder, the origins, the branch and the age.
function whereLine(t: Tree, primary: string, origins: string, now: number) {
  const folder = t.kind === "primary" ? "Main checkout" : folderOf(t.path, primary);
  return [folder, origins, branchWord(t), ageWord(t.head, now)].filter((s) => s !== "").join(" · ");
}

// The first origins, and how many more there are: "…, and 24 more".
function shortOrigins(words: string[]) {
  const more = Math.max(words.length - ORIGINS_SHOWN, 0);
  const shown = words.slice(0, ORIGINS_SHOWN).join(", ");
  return { shown: more > 0 ? `${shown}, and ${more} more` : shown, more };
}

function treeRow(t: Tree, primary: string, now = Date.now()): TreeRow {
  const off = OFF_REASONS[t.state];
  const words = t.origins.map(originWord);
  const origin = words.join(", ");
  const short = shortOrigins(words);
  const [badge, tone] = badgeOf(t);
  return {
    path: t.path,
    name: t.kind === "primary" ? t.path : t.path.slice(t.path.lastIndexOf("/") + 1),
    where: whereLine(t, primary, short.shown, now),
    whereAll: whereLine(t, primary, origin, now),
    more: short.more,
    folder: t.path.slice(0, Math.max(t.path.lastIndexOf("/"), 0)),
    ...headFields(t.head),
    outside: t.outside_root,
    ...kindFields(t),
    origin: origin === "" ? "—" : origin,
    state: STATE_WORDS[t.state],
    badge,
    badgeClass: `badge ${tone}`,
    removeOff: off !== undefined,
    removeTitle: off ?? "Remove this worktree",
    loss: LOSSES[t.state] ?? "",
  };
}

// A row of the old list, shown when the CLI could not list every tree.
function plainRow(t: Pick<Tree, "path" | "kind" | "branch">, primary: string): TreeRow {
  return {
    ...treeRow({ ...t, origins: [], state: "not-agent", outside_root: false, head: null }, primary),
    removable: false,
    copyable: true,
    operator: false,
    removeOff: true,
    removeTitle: "",
    pickable: false,
  };
}

export function rowsOf(listing: Listing | null) {
  if (!listing) return [];
  const primary = listing.primary;
  if (listing.trees) return listing.trees.map((t) => treeRow(t, primary));
  return [
    plainRow({ path: primary, kind: "primary", branch: "" }, primary),
    ...listing.worktrees.map((w) => plainRow({ ...w, kind: "checkout" }, primary)),
  ];
}

export function inTab(row: TreeRow, tab: TreeTab) {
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
