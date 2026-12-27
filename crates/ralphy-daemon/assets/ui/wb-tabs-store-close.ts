/* ---------------------------------------------------------------------------
   The close of a canvas tab, for the Alpine store `tabs` (`closeTab` of
   wb-tabs-store.ts): the tab leaves the strip, its pane and its pin go with
   it, and its neighbour is shown when it was the active one.

   It takes the store as `store`, and calls only its own methods, so the store
   stays the one writer of its tabs.
   --------------------------------------------------------------------------- */
import { WBSplit } from "./wb-split.ts";
import type { CanvasTab, Slot } from "./wb-shell-types.d.ts";

/** What the close reads, writes or calls on the store `tabs`. */
type CloseTabs = {
  tabs: CanvasTab[];
  active: string;
  slot: Slot;
  lastLeft: string | null;
  placeConsoleTabs(): void;
  activate(id: string): void;
  syncViewer(): void;
  persistView(): void;
};

export function closeTab(store: CloseTabs, id: string) {
  const idx = store.tabs.findIndex((t) => t.id === id);
  const tab = store.tabs[idx];
  if (!tab || !tab.closable) return; // Consoles never closes
  // A closed tab takes its pin with it (a mirror follows the active tab).
  store.slot = WBSplit.afterClose(store.slot, id);
  if (store.lastLeft === id) store.lastLeft = null;
  WBViewer.close(id);
  store.tabs.splice(idx, 1);
  tab.end?.();
  // The consoles go back to the stage and keep running.
  if (tab.kind === "console") store.placeConsoleTabs();
  if (store.active === id) {
    // fall back to the neighbour, else the Consoles tab
    const next = store.tabs[idx] ?? store.tabs[idx - 1] ?? store.tabs[0];
    if (next) store.activate(next.id);
  } else {
    // A background close can still be the slot's pane: repaint.
    void window.Alpine.nextTick(() => {
      store.syncViewer();
    });
  }
  store.persistView();
}
