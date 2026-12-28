/** The shared delete action of the file tree's menu and keys. */
import { IS_MAC } from "./wb-commands.ts";
import { underProtectedDir } from "./wb-file-paths.ts";
import { count } from "./wb-number.ts";
import type { MenuItem } from "./wb-shell-types.d.ts";

type Rows = {
  relPath(node: WunderbaumNode | null): string;
  nodeDetail(node: WunderbaumNode): WorkbenchNodeDetail;
};

function deleteTargets(node: WunderbaumNode): WunderbaumNode[] {
  const selected = node.tree?.getSelectedNodes(true) ?? [];
  return selected.length > 0 && node.isSelected() ? selected : [node];
}

function protectedTarget(rows: Rows, node: WunderbaumNode): boolean {
  const rel = rows.relPath(node);
  // Check each segment so the notes carve-out does not allow tree deletion.
  return !rel || rel.split("/").some((part) => underProtectedDir(part));
}

function deleteNodes(rows: Rows, node: WunderbaumNode): boolean {
  const targets = deleteTargets(node);
  if (targets.some((target) => protectedTarget(rows, target))) return false;
  const entries = targets.map((target) => {
    const { path, title, isFolder } = rows.nodeDetail(target);
    return { path, title, isFolder };
  });
  window.WB.emit("delete", { project: rows.nodeDetail(node).project, entries });
  return true;
}

export function deleteRow(rows: Rows, node: WunderbaumNode): MenuItem {
  const targets = deleteTargets(node);
  return {
    label: targets.length > 1 ? `Delete ${count(targets.length)} items` : "Delete",
    icon: "bi-trash",
    danger: true,
    run: () => {
      deleteNodes(rows, node);
    },
  };
}

function deleteChord(event: KeyboardEvent): boolean {
  if (event.altKey || event.ctrlKey || event.shiftKey) return false;
  return event.metaKey ? IS_MAC && event.key === "Backspace" : event.key === "Delete";
}

export function deleteKey(rows: Rows, e: WunderbaumKeyEvent): false | undefined {
  if (!e.node || !deleteChord(e.event)) return undefined;
  const target = e.event.target;
  if (target && target instanceof Element && target.closest("input, textarea, [contenteditable]")) {
    return undefined;
  }
  return deleteNodes(rows, e.node) ? false : undefined;
}
