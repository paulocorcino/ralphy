/* ---------------------------------------------------------------------------
   The context menu of a row of the Consoles view: four actions the console
   already has (docs/design-system/consoles-view.md, Gestures). Restart and
   close press the window's own buttons, so each asks its own question first.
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

export function rowMenu(row: { id: string }, show: () => void): MenuItem[] {
  return [
    { label: "Show in the canvas", icon: "bi-crosshair", run: show },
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
        press(row.id, ".session-restart");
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
