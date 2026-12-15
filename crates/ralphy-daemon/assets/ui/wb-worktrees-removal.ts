/* ---------------------------------------------------------------------------
   A removal of the ticked worktrees in the Worktrees modal: its progress and
   the texts it shows. The run lives in `wb-worktrees-dialog.ts`, outside the
   modal's own state, so it survives a close of the modal.
   --------------------------------------------------------------------------- */

/** A removal that runs: the paths still to remove, the one now, and the notes. */
export type Removal = {
  total: number;
  done: number;
  failed: number;
  current: string;
  queued: string[];
  notes: string[];
};

/** A removal of `paths`, before its first tree. */
export function startRemoval(paths: string[]): Removal {
  return { total: paths.length, done: 0, failed: 0, current: "", queued: [...paths], notes: [] };
}

/** Marks `path` as the tree being removed now. */
export function removeNext(run: Removal, path: string) {
  run.current = path;
  run.queued = run.queued.filter((p) => p !== path);
}

/** Counts the end of the current tree. `note` is "" when it was removed. */
export function removeDone(run: Removal, note: string) {
  run.done += 1;
  run.current = "";
  if (note === "") return;
  run.failed += 1;
  run.notes.push(note);
}

const folderName = (path: string) =>
  path
    .split(/[\\/]/u)
    .filter((p) => p !== "")
    .at(-1) ?? path;

/** The line over the list while the removal runs. */
export function progressText(run: Removal) {
  const at = Math.min(run.done + 1, run.total);
  const name = run.current === "" ? "" : `: ${folderName(run.current)}…`;
  return `Removing ${at} of ${run.total}${name}`;
}

/** The toast at the end of the removal. */
export function endText(run: Removal) {
  const trees = run.total === 1 ? "worktree" : "worktrees";
  if (run.failed === 0) return `Removed ${run.total} ${trees}.`;
  const were = run.failed === 1 ? "was" : "were";
  const removed = `Removed ${run.total - run.failed} of ${run.total} ${trees}.`;
  return `${removed} ${run.failed} ${were} not removed.`;
}
