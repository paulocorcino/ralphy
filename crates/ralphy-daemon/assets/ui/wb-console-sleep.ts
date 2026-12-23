/* ---------------------------------------------------------------------------
   The Sleep row of an agent console's menu (docs/design-system/console-sleep-row.md):
   Sleep while it runs, Wake when it sleeps, and the Always on switch beside
   them. A free console has no such row. `wireSleep` hangs it on the window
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
export const WAKE_HINT = "Continues the same conversation.";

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
  if (win.classList.contains("placeholder")) return "This console does not run.";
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

function sleepItem(win: ConsoleWin, host: SleepHost): MenuItem | null {
  if (win._deskKind !== "agent") return null;
  const toggle = alwaysOnSwitch(win, host);
  const wake = win._wakeRun?.();
  if (wake) return { label: "Wake", icon: "bi-sun", run: wake, title: WAKE_HINT, toggle };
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
