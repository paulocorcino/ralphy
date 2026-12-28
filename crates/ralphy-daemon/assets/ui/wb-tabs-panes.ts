/* ---------------------------------------------------------------------------
   Which pane the viewer shows, for the Alpine store `tabs` (`syncViewer` of
   wb-tabs-store.ts): the tab on the left, the one in the slot beside it, and
   the tabs that have no pane and take the whole canvas.

   It takes the store as `store` and writes only `lastLeft`, so the store
   stays the one writer of its tabs.
   --------------------------------------------------------------------------- */
import { WBSplit } from "./wb-split.ts";
import { isConsoleTabId } from "./wb-console-tabs.ts";
import { RESOURCES_TAB } from "./wb-machine-store.ts";
import type { CanvasTab, Slot } from "./wb-shell-types.d.ts";

/** The tabs with no viewer pane: the slot waits in state while one is up. */
const PANELESS_TABS = ["consoles", "spend", "containers"];

/** What the pane decision reads on the store `tabs`. */
type PaneTabs = {
  active: string;
  slot: Slot;
  tabs: CanvasTab[];
  lastLeft: string | null;
  splitRatio: number | null;
};

/** Whether the tab `id` shows no viewer pane: a Resources tab takes the whole canvas. */
export function isPaneless(id: string): boolean {
  return PANELESS_TABS.includes(id) || isConsoleTabId(id) || id.startsWith(RESOURCES_TAB);
}

// The ONE place that tells the viewer which pane is on screen — and which
// sits beside it: an async opener calling it late can only converge.
// Paneless tabs map to `null`.
export function syncViewer(store: PaneTabs) {
  const r = WBSplit.resolve({
    active: store.active,
    slot: store.slot,
    tabs: store.tabs,
    lastLeft: store.lastLeft,
    width: WBViewer.width(),
    paneless: isPaneless(store.active),
  });
  // Remembered where the decision is made, not in `activate`: `openTab`
  // and `openDiff` put a tab on the left without going through it.
  if (r.left !== null && r.left !== "" && r.left !== store.slot?.id) store.lastLeft = r.left;
  WBViewer.setActive(
    r.left,
    r.right === null
      ? null
      : { id: r.right, mirror: r.mirror, focus: r.focus === "right", ratio: store.splitRatio },
  );
}
