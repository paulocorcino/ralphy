/* ---------------------------------------------------------------------------
   The order of the Switch branch list (#1495): the current branch, the
   default branch, then the others newest commit first; the branches already
   merged into the default branch go in a group of their own. The daemon's
   `branch.list` gives the order, the dates and the merged set.
   --------------------------------------------------------------------------- */
import { ageText } from "./wb-attention.ts";

/** The `branches` field of a `branch.list` reply; an older peer sends the first three only. */
export type BranchListing = {
  current?: string;
  branches?: string[];
  worktrees?: Record<string, string>;
  default?: string | null;
  dates?: Record<string, string>;
  merged?: string[];
};

/** The names in `names` that hold `filter`, case-insensitive. */
export function matching(names: readonly string[], filter: string): string[] {
  const q = filter.trim().toLowerCase();
  return q ? names.filter((b) => b.toLowerCase().includes(q)) : [...names];
}

/**
 * The branches not merged, as rows: `current`, then `main` (the default
 * branch), then the others in the order of `names`. A peer on an older build
 * sends no dates (`dated` false): its names come by name, as before.
 */
export function openOrder(
  names: readonly string[],
  current: string,
  main: string,
  dated: boolean,
): string[] {
  const first = [current, main].filter(
    (b, i) => b !== "" && names.includes(b) && (i === 0 || b !== current),
  );
  const rest = names.filter((b) => !first.includes(b));
  return dated ? [...first, ...rest] : [...first, ...rest.toSorted((a, b) => a.localeCompare(b))];
}

/** How old the last commit of a branch is: "3d", "now", or "" with no date. */
export function commitAge(date: string | undefined, now: number): string {
  const age = date === undefined ? "" : ageText(date, now);
  return age === "Now" ? "now" : age;
}
