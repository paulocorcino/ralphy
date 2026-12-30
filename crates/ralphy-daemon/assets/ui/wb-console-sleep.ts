/* ---------------------------------------------------------------------------
   The Sleep row of a console's menu (docs/design-system/console-sleep-row.md):
   Sleep while an agent runs, Start when a console does not run, and for an
   agent the Always on switch beside them. `wireSleep` hangs it on the window
   (`_sleepItem`), for the menu of the Consoles view.
   --------------------------------------------------------------------------- */
import { type Group, WBFleet } from "./wb-fleet.ts";
import { WBWindowState } from "./wb-window-state.ts";
import { deactivateItem, deactivateWin, offerOf } from "./wb-console-deactivate.ts";
import type { ConfirmOptions } from "./wb-console-title.ts";
import type { MenuItem, MenuSwitch } from "./wb-shell-types.d.ts";
import type { ConsoleWin, DeskRecord, DeskWindowFields } from "./wb-types.d.ts";

export const OLD_PEER_HINT = "Update Ralphy on that computer first.";
export const AWAY_HINT = "That computer does not answer.";
export const ALWAYS_ON_HINT = "Keeps this console running. Ralphy starts it again after a restart.";
export const NO_START_HINT = "Open the console to see why.";

export type SleepHost = {
  setWin: (win: ConsoleWin, fields: DeskWindowFields) => void;
  // The desk view, which the desk read and every page's change keep current.
  currentDesk: () => DeskRecord[];
  askConfirm: (opts: ConfirmOptions) => Promise<unknown>;
  // The last `/api/sessions` read.
  liveSessions: () => readonly HostedSession[];
  // The other computers of the fleet, by daemon id.
  peerGroups: ReadonlyMap<string, Group>;
};

// Whether the window's record is Always on, read from the desk at each open.
function isAlwaysOn(win: ConsoleWin, host: SleepHost) {
  return host.currentDesk().some((r) => r.id === win._deskId && r.alwaysOn === true);
}

// Why this window must not stop its console, or "".
function held(win: ConsoleWin, host: SleepHost) {
  if (isAlwaysOn(win, host)) return "Turn Always on off first.";
  return WBWindowState.watchingOf(win) ? "Another window uses this console." : "";
}

// Why Always on cannot be turned on for this console, or "".
function noAlwaysOn(win: ConsoleWin, host: SleepHost) {
  if (!WBFleet.isPeerRef(win._deskRepo)) return "";
  const group = host.peerGroups.get(WBFleet.refDaemon(win._deskRepo));
  if (group?.keepsAlwaysOn === true) return "";
  const old = group?.state === "reachable" && group.keepsAlwaysOn === false;
  return old ? OLD_PEER_HINT : AWAY_HINT;
}

function alwaysOnSwitch(win: ConsoleWin, host: SleepHost): MenuSwitch {
  const on = isAlwaysOn(win, host);
  const why = noAlwaysOn(win, host);
  return {
    label: "Always on",
    on,
    // A switch that is on can always be turned off.
    disabled: why !== "" && !on,
    title: why || ALWAYS_ON_HINT,
    set: (alwaysOn) => {
      host.setWin(win, { alwaysOn });
    },
  };
}

// Start does what a click in the console does; it is off while that click
// would not start it (its computer is away, its worktree is gone).
function startItem(win: ConsoleWin): MenuItem & { sep?: false } {
  const item = { label: "Start", icon: "bi-play-fill" };
  const start = win._startRun?.();
  if (start) return { ...item, ...start, disabled: false };
  return { ...item, run: () => {}, title: NO_START_HINT, disabled: true };
}

function sleepItem(win: ConsoleWin, host: SleepHost): MenuItem | null {
  const stopped = win.classList.contains("placeholder");
  if (win._deskKind !== "agent") return stopped ? startItem(win) : null;
  const toggle = alwaysOnSwitch(win, host);
  if (stopped) return { ...startItem(win), toggle };
  const offer = () => offerOf(host.liveSessions(), win._deskId);
  const sleep = deactivateItem(offer(), held(win, host), () => {
    void deactivateWin(win, offer(), { askConfirm: host.askConfirm, rest: () => win._rest?.() });
  });
  return { ...sleep, toggle };
}

export function wireSleep(win: ConsoleWin, host: SleepHost) {
  win._sleepItem = () => sleepItem(win, host);
}
