/* ---------------------------------------------------------------------------
   The gestures of a row of the Consoles view that need no component state:
   whether a window is in view, whether a click is a tap, and the one flash of
   a window's border (docs/design-system/consoles-view.md, Gestures).
   --------------------------------------------------------------------------- */
import type { ConsoleWin } from "./wb-types.d.ts";

type Box = { left: number; top: number; right: number; bottom: number };

const FLASH = "console-flash";

// Whether the window's box meets the viewport's box.
export function inView(win: Box, viewport: Box) {
  return (
    win.left < viewport.right &&
    win.right > viewport.left &&
    win.top < viewport.bottom &&
    win.bottom > viewport.top
  );
}

// A click from a finger. The pointer type is on the click of a browser that
// sends a pointer event for it.
export function isTap(event: { pointerType?: string } | undefined) {
  return event?.pointerType === "touch";
}

// The window of the desk record `id` when it is on the stage and in view of
// the workspace; null when the Consoles tab is not shown, the window is in its
// own tab, is gone, or is out of view.
export function windowInView(activeTab: string, id: string) {
  if (activeTab !== "consoles") return null;
  const viewport = document.querySelector("#workspace");
  const win = [...document.querySelectorAll<ConsoleWin>("#stage > .session-window")].find(
    (w) => w._deskId === id,
  );
  if (!viewport || !win || win.classList.contains("in-tab")) return null;
  return inView(win.getBoundingClientRect(), viewport.getBoundingClientRect()) ? win : null;
}

// Runs the flash once; a click while it runs starts it again.
export function flash(win: HTMLElement) {
  win.classList.remove(FLASH);
  win.getBoundingClientRect();
  win.classList.add(FLASH);
  win.addEventListener(
    "animationend",
    () => {
      win.classList.remove(FLASH);
    },
    { once: true },
  );
}
