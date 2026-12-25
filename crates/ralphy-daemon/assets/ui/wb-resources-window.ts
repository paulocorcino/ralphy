/* ---------------------------------------------------------------------------
   The windows of detached Resources tabs (ADR-0107 D14): Detach moves the tab
   of a machine to a popup window, and closing the window brings it back.

   The view of the tab is in the URL of its window, both ways: Detach writes
   it, the window rewrites it on each choice (`rememberView`), and the opener
   reads the last one while the window is open. So a reload of the window
   keeps the view and brings no tab back.
   --------------------------------------------------------------------------- */
import type { ItemKey, RangeKey } from "./wb-resources-performance.ts";

/** The sub-tabs of a Resources tab. */
export type SubTab = "performance" | "top" | "ports";

/** What the operator chose in the tab of one machine. */
export type MachineView = { sub: SubTab; item: ItemKey; range: RangeKey; eachCore: boolean };

/** The view of a tab nobody changed yet. */
export const FIRST_VIEW: MachineView = {
  sub: "performance",
  item: "cpu",
  range: "60s",
  eachCore: false,
};

// The window's route is `resources` (`Shell` in `assets/shell.rs`).
const ROUTE = "resources";
const FEATURES = "popup,width=1100,height=720";
/** How often an open window is looked at, as for a detached file (`wb-wire.ts`). */
const LOOK_MS = 500;

const isSubTab = (v: string | null): v is SubTab =>
  v === "performance" || v === "top" || v === "ports";
const isRange = (v: string | null): v is RangeKey =>
  v === "60s" || v === "5m" || v === "1h" || v === "24h";
const isItem = (v: string | null): v is ItemKey =>
  v === "cpu" || v === "memory" || /^(?:disk|net):.|^gpu:\d+$/u.test(v ?? "");

/** The URL of the window of machine `key` that shows `view`. */
export function windowUrl(key: string, view: MachineView): string {
  const query = new URLSearchParams({ daemon: key, sub: view.sub, item: view.item });
  query.set("range", view.range);
  if (view.eachCore) query.set("cores", "each");
  return `${ROUTE}?${query.toString()}`;
}

/** The daemon key of the machine a window at `search` shows. */
export function windowMachine(search: string): string {
  const key = new URLSearchParams(search).get("daemon") ?? "";
  return key === "" ? "local" : key;
}

/** The view a window at `search` shows; a part it does not name is the first one. */
export function windowView(search: string): MachineView {
  const query = new URLSearchParams(search);
  const [sub, item, range] = [query.get("sub"), query.get("item"), query.get("range")];
  return {
    sub: isSubTab(sub) ? sub : FIRST_VIEW.sub,
    item: isItem(item) ? item : FIRST_VIEW.item,
    range: isRange(range) ? range : FIRST_VIEW.range,
    eachCore: query.get("cores") === "each",
  };
}

/** In the window: its URL names the view it shows now. */
export function rememberView(page: Window, key: string, view: MachineView) {
  page.history.replaceState(null, "", windowUrl(key, view));
}

/** One open window, the view it showed last, and what brings its tab back. */
type Open = { win: Window; view: MachineView; home: (view: MachineView) => void };

// The view `win` shows now; null while it loads, or when it left for another page.
function shownBy(win: Window): MachineView | null {
  try {
    const search = win.location.search;
    return new URLSearchParams(search).has("daemon") ? windowView(search) : null;
  } catch {
    // Another origin: its address cannot be read, so the last view stays.
    return null;
  }
}

/** The windows `page` opened, one per machine. */
export function resourcesWindows(page: Window) {
  const open = new Map<string, Open>();
  let timer: number | null = null;

  // Brings the tab of a closed window back, and keeps the view of an open one.
  function look(key: string, one: Open) {
    if (!one.win.closed) {
      one.view = shownBy(one.win) ?? one.view;
      return;
    }
    open.delete(key);
    one.home(one.view);
  }

  function lookAtAll() {
    for (const [key, one] of open) look(key, one);
    if (open.size > 0 || timer === null) return;
    page.clearInterval(timer);
    timer = null;
  }

  return {
    /** Opens the window of machine `key`; false when the browser refused it. */
    detach(key: string, view: MachineView, home: Open["home"]): boolean {
      const win = page.open(windowUrl(key, view), "_blank", FEATURES);
      if (win === null) return false;
      open.set(key, { win, view, home });
      timer ??= page.setInterval(lookAtAll, LOOK_MS);
      return true;
    },
    /** Brings the window of machine `key` to the front; false when it has none. */
    raise(key: string): boolean {
      const one = open.get(key);
      if (one === undefined) return false;
      look(key, one);
      if (!open.has(key)) return false;
      one.win.focus();
      return true;
    },
  };
}
