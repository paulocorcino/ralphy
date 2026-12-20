/* ---------------------------------------------------------------------------
   The gear menu of a console (docs/design-system/console-gear-menu.md): the
   Restart session item and the Always on switch, under the gear of its
   titlebar. `wireGear` also hangs the restart on the window (`_restart`), for
   the Consoles view.
   --------------------------------------------------------------------------- */
import { WBFleet } from "./wb-fleet.ts";
import type { Group } from "./wb-fleet.ts";
import type { ConsoleWin, DeskRecord, DeskWindowFields } from "./wb-types.d.ts";

export const PEER_HINT = "This console runs on another machine; it starts when you open it.";

// The console runs on another machine: its repo ref names a peer, and it is
// not a free console of a WSL peer, which runs on this computer.
function runsElsewhere(win: ConsoleWin, host: GearHost) {
  if (!WBFleet.isPeerRef(win._deskRepo)) return false;
  const group = host.peerGroups.get(WBFleet.refDaemon(win._deskRepo));
  return win._deskKind === "agent" || group?.nudgeable !== true;
}

export type GearHost = {
  document: Document;
  setWin: (win: ConsoleWin, fields: DeskWindowFields) => void;
  restartWin: (win: ConsoleWin) => Promise<void>;
  // The desk view, which the desk read and every page's change keep current.
  currentDesk: () => DeskRecord[];
  // The fleet's last answer, grouped by peer.
  peerGroups: Map<string, Group>;
};

// Whether the window's record is Always on, read from the desk at each open.
function isAlwaysOn(win: ConsoleWin, host: GearHost) {
  return host.currentDesk().some((r) => r.id === win._deskId && r.alwaysOn === true);
}

function text(document: Document, tag: string, className: string, words: string) {
  const el = document.createElement(tag);
  el.className = className;
  el.textContent = words;
  return el;
}

function restartItem(win: ConsoleWin, host: GearHost, close: () => void) {
  const item = host.document.createElement("button");
  item.className = "menu-item";
  const glyph = host.document.createElement("i");
  glyph.className = "bi bi-arrow-clockwise";
  item.append(glyph, text(host.document, "span", "", "Restart session"));
  item.addEventListener("click", (e: MouseEvent) => {
    e.stopPropagation();
    close();
    void host.restartWin(win);
  });
  return item;
}

function alwaysOnRow(win: ConsoleWin, host: GearHost) {
  const { document } = host;
  const row = document.createElement("label");
  row.className = "menu-item";
  const input = document.createElement("input");
  input.type = "checkbox";
  input.checked = isAlwaysOn(win, host);
  input.disabled = runsElsewhere(win, host);
  input.addEventListener("change", () => {
    host.setWin(win, { alwaysOn: input.checked });
  });
  const track = text(document, "span", "switch-track", "");
  const sw = document.createElement("span");
  sw.className = "switch";
  sw.append(input, track);
  row.append(text(document, "span", "", "Always on"), sw);
  return row;
}

function buildMenu(win: ConsoleWin, host: GearHost, close: () => void) {
  const menu = host.document.createElement("div");
  menu.className = "dropdown console-gear-menu";
  menu.append(restartItem(win, host, close), alwaysOnRow(win, host));
  if (runsElsewhere(win, host)) {
    menu.append(text(host.document, "div", "console-gear-hint", PEER_HINT));
  }
  return menu;
}

export function wireGear(win: ConsoleWin, gearBtn: HTMLButtonElement, host: GearHost) {
  const { document } = host;
  win._restart = () => {
    void host.restartWin(win);
  };
  let open: HTMLElement | null = null;
  const close = () => {
    open?.remove();
    open = null;
    document.removeEventListener("pointerdown", outside, true);
    document.removeEventListener("keydown", escape, true);
  };
  function outside(e: Event) {
    if (e.target instanceof Node && open?.contains(e.target) !== true) close();
  }
  function escape(e: KeyboardEvent) {
    if (e.key === "Escape") close();
  }
  gearBtn.addEventListener("click", (e: MouseEvent) => {
    e.stopPropagation();
    if (open) {
      close();
      return;
    }
    open = buildMenu(win, host, close);
    const box = gearBtn.getBoundingClientRect();
    open.style.top = box.bottom + 4 + "px";
    open.style.left = box.right + "px";
    document.body.append(open);
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", escape, true);
  });
}
