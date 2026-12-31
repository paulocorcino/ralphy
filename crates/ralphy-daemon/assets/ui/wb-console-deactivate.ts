/* ---------------------------------------------------------------------------
   Deactivate (ADR-0083 amendment 2026-12-20, D1): the menu item of a console,
   its question and its request. The session row says whether the console
   offers it and what it may lose; an Always on console shows it disabled.
   The operator reads Sleep, not Deactivate (#1490): a shorter, common word.
   --------------------------------------------------------------------------- */
import { WBSessionRoute } from "./wb-session-route.ts";
import { whileEnding } from "./wb-console-close.ts";
import { WBWindowState } from "./wb-window-state.ts";
import type { ConfirmOptions } from "./wb-console-title.ts";
import type { MenuItem } from "./wb-shell-types.d.ts";
import type { ConsoleWin } from "./wb-types.d.ts";

export const SLEEP_HINT =
  "Ends its processes and keeps the conversation. Text you did not send is lost.";

const BLOCKED: Record<DeactivateBlocked, string> = {
  cannot_continue: "This agent cannot continue its conversation later.",
  starting: "The console is still starting.",
};

const LOSSES: Record<AskFirst, string> = {
  conversation_ends: "This conversation cannot continue: it ends.",
  working: "The agent is working. Its current turn stops.",
  waiting: "The agent waits for your answer.",
  work_processes: "Its work processes end.",
  scheduled_tasks: "Its scheduled tasks do not run while it sleeps.",
  unknown_state: "The state of the agent is not known.",
};

/** What the session that serves the window record `record` offers. */
export function offerOf(
  sessions: readonly HostedSession[],
  record: string | undefined,
): Deactivation | undefined {
  return sessions.find((s) => s.record === record)?.deactivation;
}

function asks(offer: Deactivation) {
  return offer.offer === "ready" && (offer.ask ?? []).length > 0;
}

// Why the console cannot sleep now, or "" when it can. `held` is the page's
// own reason, which comes first.
function refusal(offer: Deactivation | undefined, held: string) {
  if (held !== "") return held;
  if (offer === undefined) return "This console cannot sleep.";
  return offer.offer === "blocked" ? BLOCKED[offer.why] : "";
}

/** The Sleep item of an agent console, disabled with its reason when the
 * console cannot sleep: `held`, or what its `offer` says. */
export function deactivateItem(
  offer: Deactivation | undefined,
  held: string,
  run: () => void,
): MenuItem & { sep?: false } {
  const why = refusal(offer, held);
  return {
    label: why === "" && offer !== undefined && asks(offer) ? "Sleep…" : "Sleep",
    icon: "bi-moon",
    run,
    disabled: why !== "",
    title: why === "" ? SLEEP_HINT : why,
  };
}

/** The question of a deactivation that may lose what `ask` names. */
export function question(ask: readonly AskFirst[]): ConfirmOptions {
  const lost = [...ask.map((a) => LOSSES[a]), "Text you did not send is lost."];
  return {
    title: "Put this console to sleep?",
    message: lost.join(" "),
    confirmLabel: "Sleep",
    danger: true,
  };
}

export type DeactivateDeps = {
  askConfirm: (opts: ConfirmOptions) => Promise<unknown>;
  /** Put the window at rest: its console no longer runs. */
  rest: () => void;
};

// Ask the daemon of `win` to deactivate its session `id`. A refusal says why
// in the console and answers `false`.
async function deactivateOnDaemon(win: ConsoleWin, id: number): Promise<boolean> {
  const daemon = WBWindowState.daemonOf(win);
  try {
    const url = WBSessionRoute.deactivateUrl(id, win._deskRepo, daemon);
    const response = await fetch(url, { method: "POST" });
    if (response.ok) return true;
    win._term?.term.write(`\r\n[deactivate failed — ${await response.text()}]\r\n`);
  } catch {
    win._term?.term.write("\r\n[deactivate failed — connection unavailable]\r\n");
  }
  return false;
}

/** Deactivate the console of `win` when `offer` allows it: ask first when it
 * may lose something, ask its daemon, then put the window at rest. */
export async function deactivateWin(
  win: ConsoleWin,
  offer: Deactivation | undefined,
  deps: DeactivateDeps,
): Promise<void> {
  if (offer?.offer !== "ready") return;
  if (asks(offer) && (await deps.askConfirm(question(offer.ask ?? []))) !== true) return;
  const id = WBWindowState.sessionIdOf(win);
  if (id == null) return;
  if (await whileEnding(win, () => deactivateOnDaemon(win, id))) deps.rest();
}
