/* ---------------------------------------------------------------------------
   The Sleep row of a console's menu (docs/design-system/console-sleep-row.md):
   Sleep while an agent runs, Start when a console does not run, and for an
   agent the Always on switch beside them. `wireSleep` hangs it on the window
   (`_sleepItem`), for the menu of the Consoles view.
   --------------------------------------------------------------------------- */
import { WBFleet } from "./wb-fleet.ts";
import { WBWindowState } from "./wb-window-state.ts";
import { deactivateItem, deactivateWin, offerOf } from "./wb-console-deactivate.ts";
import { automaticSleepText } from "./wb-automatic-sleep.ts";
import type { ConfirmOptions } from "./wb-console-title.ts";
import type { MenuItem, MenuSwitch } from "./wb-shell-types.d.ts";
import type { ConsoleWin, DeskRecord, DeskWindowFields } from "./wb-types.d.ts";

export const PEER_HINT = "This console runs on another machine; it starts when you open it.";
export const ALWAYS_ON_HINT = "Keeps this console running. Ralphy starts it again after a restart.";
export const NO_START_HINT = "Open the console to see why.";

export type SleepHost = {
  setWin: (win: ConsoleWin, fields: DeskWindowFields) => void;
  // The desk view, which the desk read and every page's change keep current.
  currentDesk: () => DeskRecord[];
  askConfirm: (opts: ConfirmOptions) => Promise<unknown>;
  // The last `/api/sessions` read.
  liveSessions: () => readonly HostedSession[];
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

function alwaysOnSwitch(win: ConsoleWin, host: SleepHost): MenuSwitch {
  const elsewhere = WBFleet.isPeerRef(win._deskRepo);
  return {
    label: "Always on",
    on: isAlwaysOn(win, host),
    disabled: elsewhere,
    title: elsewhere ? PEER_HINT : ALWAYS_ON_HINT,
    set: (on) => {
      host.setWin(win, { alwaysOn: on });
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
  const plan = host.liveSessions().find((s) => s.record === win._deskId)?.automatic_sleep;
  return { ...sleep, toggle, note: automaticSleepText(plan, Date.now()) };
}

export function wireSleep(win: ConsoleWin, host: SleepHost) {
  win._sleepItem = () => sleepItem(win, host);
}
