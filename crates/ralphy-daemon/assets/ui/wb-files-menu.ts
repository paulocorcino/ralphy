/* ---------------------------------------------------------------------------
   The context menu of the file tree: the rows it offers for one row of the
   tree, or for its empty space, which is the project root.

   It takes the tree's own acts (open, copy, move, create, delete), so
   `wb-files.ts` stays the one place that does each of them, and this module
   only decides which rows a node gets. Delete covers the selected rows
   (Ctrl+click) when the clicked row is one of them.
   --------------------------------------------------------------------------- */
import { VAULT_FILE, underProtectedDir } from "./wb-file-paths.ts";
import { deleteRow } from "./wb-files-delete.ts";
import { propertiesItem } from "./wb-files-properties.ts";
import { pickFiles } from "./wb-files-upload.ts";
import type { MenuItem } from "./wb-shell-types.d.ts";

/** The acts of the tree the menu rows run. */
type MenuTree = {
  isFolder(node: WunderbaumNode | null | undefined): boolean;
  relPath(node: WunderbaumNode | null): string;
  openFile(node: WunderbaumNode): void;
  copyPath(node: WunderbaumNode, full?: boolean): void;
  duplicateNode(node: WunderbaumNode): Promise<void>;
  moveNode(node: WunderbaumNode): void;
  emitCreate(node: WunderbaumNode | null, kind: "file" | "folder"): void;
  nodeDetail(node: WunderbaumNode): WorkbenchNodeDetail;
} & Parameters<typeof pickFiles>[0];

/** The rows for `node`. `node` is null for empty tree space, which addresses
 * the repo root: the create items apply, the per-node items drop out. */
export function treeMenu(tree: MenuTree, node: WunderbaumNode | null): MenuItem[] {
  return [
    ...(node ? nodeRows(tree, node) : []),
    propertiesItem(tree, node),
    { sep: true as const },
    // Creating targets the folder itself, or the folder CONTAINING the
    // clicked file.
    {
      label: "New file…",
      icon: "bi-file-earmark-plus",
      run: () => {
        tree.emitCreate(node, "file");
      },
    },
    {
      label: "New folder…",
      icon: "bi-folder-plus",
      run: () => {
        tree.emitCreate(node, "folder");
      },
    },
    uploadRow(tree, node),
    node && vaultRow(tree, node),
    node && { sep: true as const },
    node && deleteRow(tree, node),
  ].filter(Boolean);
}

/** "Upload…" on a folder or on the project root, never inside `.git` or
 * `.ralphy`, where the daemon refuses every write. */
function uploadRow(tree: MenuTree, node: WunderbaumNode | null): MenuItem | false {
  if (node && !tree.isFolder(node)) return false;
  if (underProtectedDir(tree.relPath(node))) return false;
  return {
    label: "Upload…",
    icon: "bi-cloud-upload",
    run: () => {
      pickFiles(tree, node);
    },
  };
}

/** "Add to vault" on a file, never inside `.git` or `.ralphy`. A refusal of
 * the daemon (no vault, a vault that is closed) is the flash line. */
function vaultRow(tree: MenuTree, node: WunderbaumNode): MenuItem | false {
  const rel = tree.relPath(node);
  if (tree.isFolder(node) || underProtectedDir(rel) || rel === VAULT_FILE) return false;
  return {
    label: "Add to vault",
    icon: "bi-safe",
    run: () => {
      void addToVault(tree, node);
    },
  };
}

async function addToVault(tree: MenuTree, node: WunderbaumNode) {
  const vault = tree.$store.vault;
  if (!(await vault.add(tree.relPath(node)))) tree.$store.modals.flash(vault.error);
}

/** The rows that act on one row of the tree, above Properties. */
function nodeRows(tree: MenuTree, node: WunderbaumNode): MenuItem[] {
  const isFolder = tree.isFolder(node);
  // The daemon refuses to rename, copy or move the vault file: a second
  // vault, or none at the root, is a vault the checkout no longer finds.
  if (tree.relPath(node) === VAULT_FILE) return [openRow(tree, node), ...copyRows(tree, node)];
  return [
    !isFolder && openRow(tree, node),
    {
      label: "Rename…",
      icon: "bi-pencil",
      run: () => {
        node.startEditTitle();
      },
    },
    ...copyRows(tree, node),
    !isFolder && { label: "Duplicate", icon: "bi-files", run: () => tree.duplicateNode(node) },
    // Folders too. Dropped for a node inside `.git`/`.ralphy`, whose every
    // move the daemon refuses on the SOURCE.
    !underProtectedDir(tree.relPath(node)) && {
      label: "Move to…",
      icon: "bi-arrow-right-square",
      run: () => {
        tree.moveNode(node);
      },
    },
  ].filter(Boolean);
}

function openRow(tree: MenuTree, node: WunderbaumNode): MenuItem {
  return {
    label: "Open",
    icon: "bi-box-arrow-up-right",
    run: () => {
      tree.openFile(node);
    },
  };
}

// FLAT rows, not a submenu, for a two-item choice made constantly.
function copyRows(tree: MenuTree, node: WunderbaumNode): MenuItem[] {
  return [
    {
      label: "Copy full path",
      icon: "bi-clipboard",
      run: () => {
        tree.copyPath(node, true);
      },
    },
    {
      label: "Copy relative path",
      icon: "bi-clipboard",
      run: () => {
        tree.copyPath(node, false);
      },
    },
  ];
}
