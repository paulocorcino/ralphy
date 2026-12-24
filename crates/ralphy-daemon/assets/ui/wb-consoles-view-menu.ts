/* ---------------------------------------------------------------------------
   The context menu of a row of the Consoles view: the ways to show the
   console, and the actions it already has
   (docs/design-system/consoles-view.md, Gestures). New conversation and close
   each ask their own question first: New conversation is the window's
   `_restart`, close its button.
   --------------------------------------------------------------------------- */
import type { ConsoleWin } from "./wb-types.d.ts";
import type { MenuItem } from "./wb-shell-types.d.ts";
import { newLabel } from "./wb-console-session.ts";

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

// The Sleep or Start item of a console. Its switch paints the menu
// again, so Sleep follows Always on while the menu is open.
function sleepOf(id: string, repaint: () => void): MenuItem[] {
  const item = windowOf(id)?._sleepItem?.();
  if (!item || item.sep === true) return [];
  if (!item.toggle) return [item];
  const { set } = item.toggle;
  const toggle = {
    ...item.toggle,
    set: (on: boolean) => {
      set(on);
      repaint();
    },
  };
  return [{ ...item, toggle }];
}

// New conversation, while there is one to leave: else Start does the same.
function newOf(id: string): MenuItem[] {
  const win = windowOf(id);
  const restart = win?._restart;
  if (!restart) return [];
  return [{ label: `${newLabel(win._deskKind)}…`, icon: "bi-arrow-clockwise", run: restart }];
}

export type RowShow = {
  // A maximized console covers the canvas, so a pan would show nothing.
  canvasHidden: boolean;
  onCanvas: () => void;
  inTab: () => void;
  // Paints this menu again, in the same place.
  repaint: () => void;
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
    ...newOf(row.id),
    ...sleepOf(row.id, show.repaint),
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
