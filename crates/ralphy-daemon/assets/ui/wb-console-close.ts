/* ---------------------------------------------------------------------------
   The end of a console's session on its daemon, asked by this page: the close
   route, the mark a window carries while its end is asked, and the toast of an
   end that failed.
--------------------------------------------------------------------------- */
import { WBSessionRoute } from "./wb-session-route.ts";
import { WBWindowState } from "./wb-window-state.ts";
import type { ConsoleWin } from "./wb-types.d.ts";

export type Toast = (note: { text: string }) => void;

/** Close the session `id` of `win` on its daemon. `false` when the daemon
 * refused or did not answer: the session may still run. */
export async function closeOnDaemon(win: ConsoleWin, id: number): Promise<boolean> {
  const url = WBSessionRoute.closeUrl(id, win._deskRepo, WBWindowState.daemonOf(win));
  try {
    const response = await fetch(url, { method: "POST" });
    return WBSessionRoute.closeSucceeded(response.status);
  } catch {
    return false;
  }
}

/** Ask for the end of `win`'s session with `ask`, which answers whether it
 * ended. The mark stays on success, so the end that follows reads as this
 * page's own (`restsAtEnd`). */
export async function whileEnding(win: ConsoleWin, ask: () => Promise<boolean>): Promise<boolean> {
  win._ending = true;
  const ended = await ask();
  if (!ended) win._ending = false;
  return ended;
}

/** End the session `id` of `win`. A failed end says so in a toast and answers
 * `false`: the caller leaves the window as it is. */
export async function endSession(win: ConsoleWin, id: number, toast: Toast): Promise<boolean> {
  const ended = await whileEnding(win, () => closeOnDaemon(win, id));
  if (!ended) toast({ text: "Could not end the console. Try again." });
  return ended;
}
