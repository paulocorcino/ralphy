/* ---------------------------------------------------------------------------
   The end of a console's session on its daemon, for the window's ×: the
   close route, and the words a failed close writes in the console.
--------------------------------------------------------------------------- */
import { WBSessionRoute } from "./wb-session-route.ts";
import type { ConsoleWin } from "./wb-types.d.ts";

/** End the session `id` of `win` on its daemon. A close that fails says so
 * in the console and answers `false`. */
export async function closeOnDaemon(win: ConsoleWin, id: number): Promise<boolean> {
  const url = WBSessionRoute.closeUrl(id, win._deskRepo, win._term?.daemonId ?? win._deskDaemonId);
  try {
    const response = await fetch(url, { method: "POST" });
    if (WBSessionRoute.closeSucceeded(response.status)) return true;
    win._term?.term.write(`\r\n[close failed — the daemon refused it]\r\n`);
  } catch {
    win._term?.term.write("\r\n[close failed — connection unavailable]\r\n");
  }
  return false;
}
