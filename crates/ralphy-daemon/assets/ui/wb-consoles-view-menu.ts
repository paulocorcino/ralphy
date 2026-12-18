/* ---------------------------------------------------------------------------
   The context menu of a row of the Consoles view: the ways to show the
   console, and three actions it already has
   (docs/design-system/consoles-view.md, Gestures). Restart and close each ask
   their own question first: restart is the window's `_restart`, close its button.
   --------------------------------------------------------------------------- */
import type { ConsoleWin } from "./wb-types.d.ts";
import type { MenuItem } from "./wb-shell-types.d.ts";

function windowOf(id: string) {
  const wins = [...document.querySelectorAll<ConsoleWin>(".session-window")];
  return wins.find((w) => w._deskId === id);
}

function press(id: string, selector: string) {
  windowOf(id)?.querySelector<HTMLElement>(selector)?.click();
}

// The name's own double click opens the edit; a mouse is what it waits for.
function rename(id: string) {
  const win = WBConsole.reveal(id, true);
  const name = win?.querySelector<HTMLElement>(".session-name");
  if (!win || !name) return;
  win._lastPointerType = "mouse";
  name.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true }));
}

export type RowShow = {
  // A maximized console covers the canvas, so a pan would show nothing.
  canvasHidden: boolean;
  onCanvas: () => void;
  inTab: () => void;
};

export function rowMenu(row: { id: string }, show: RowShow): MenuItem[] {
  return [
    {
      label: "Show on canvas",
      icon: "bi-crosshair",
      run: show.onCanvas,
      disabled: show.canvasHidden,
      title: show.canvasHidden ? "A maximized console hides the canvas." : "",
    },
    { label: "Open in tab", icon: "bi-window-plus", run: show.inTab },
    {
      label: "Rename…",
      icon: "bi-pencil",
      run: () => {
        rename(row.id);
      },
    },
    {
      label: "Restart…",
      icon: "bi-arrow-clockwise",
      run: () => {
        windowOf(row.id)?._restart?.();
      },
    },
    {
      label: "Close…",
      icon: "bi-x-lg",
      danger: true,
      run: () => {
        press(row.id, ".session-close");
      },
    },
  ];
}
