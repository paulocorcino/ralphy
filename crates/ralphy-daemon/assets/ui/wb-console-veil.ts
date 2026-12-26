/* ---------------------------------------------------------------------------
   The veil of a console that does not run: its saved screen as text under a
   grey veil, with a hint that says what a click does (ADR-0083 D8, D13, D21). The
   placeholder (`wb-console-placeholder.ts`) puts it up; after a click it
   moves to the new window and stays until that window's `session-open`.
--------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import { timeText } from "./wb-automatic-sleep.ts";
import type { TerminalOpts } from "./wb-console-terminal-types.d.ts";
import type { ConsoleWin } from "./wb-types.d.ts";

export const ENDED_HINT = "Stopped. Click to start.";
export const CONTINUE_HINT = "Sleeping. Click to start.";

export const STARTING_HINT = "Starting…";

export type Veil = { layer: HTMLElement; hint: HTMLElement };

/**
 * The screen saved for the window record `record`, by this daemon or else by
 * the peer `daemon` ("" for none), or `null`.
 */
export async function savedScreen(
  record: string | undefined,
  daemon: string,
): Promise<string | null> {
  if (record === undefined || record === "") return null;
  const query = daemon === "" ? { record } : { record, daemon };
  try {
    const r = await apiFetch("GET /api/sessions/screen?record", { query });
    return r.ok ? await r.text() : null;
  } catch {
    // A screen that cannot be read leaves the plain placeholder.
    return null;
  }
}

/**
 * What a click on the inactive console of `record` does, asked of this
 * daemon or of its peer `daemon` ("" for none); `null` when nobody can say.
 */
export async function mainAction(
  record: string | undefined,
  daemon: string,
): Promise<MainActionReply | null> {
  if (record === undefined || record === "") return null;
  const query = daemon === "" ? { record } : { record, daemon };
  try {
    const r = await apiFetch("GET /api/sessions/action?record", { query });
    return r.ok ? await r.json() : null;
  } catch {
    // The hint of Start then says nothing of the conversation.
    return null;
  }
}

/** The veil: the screen in a `<pre>`, the grey layer over it, and the hint.
 * Only a console that starts new is marked `ended`. */
export function buildVeil(document: Document, text: string, main?: MainActionReply | null): Veil {
  const continues = main?.action === "continue";
  const layer = document.createElement("div");
  layer.className = continues ? "console-veil" : "console-veil ended";
  const screen = document.createElement("pre");
  screen.className = "console-veil-screen";
  screen.textContent = text;
  const hint = document.createElement("span");
  hint.className = "console-veil-hint";
  hint.textContent = continues ? sleepingHint(main.idle_minutes) : ENDED_HINT;
  layer.append(screen);
  if (continues) layer.append(moon(document));
  layer.append(hint);
  return { layer, hint };
}

function sleepingHint(idleMinutes: number | undefined): string {
  if (idleMinutes === undefined) return CONTINUE_HINT;
  return `Sleeping after ${timeText(idleMinutes)} idle. Click to start.`;
}

/** The moon over a sleeping console, above its hint. */
function moon(document: Document): HTMLElement {
  const glyph = document.createElement("i");
  glyph.className = "bi bi-moon console-veil-moon";
  glyph.ariaHidden = "true";
  return glyph;
}

/** The hint of a console whose start was asked: shown until its session opens. */
export function showStarting(veil: Veil) {
  veil.layer.classList.add("starting");
  veil.hint.textContent = STARTING_HINT;
}

type OnSession = NonNullable<TerminalOpts["onSession"]>;
type OnEnded = NonNullable<TerminalOpts["onEnded"]>;

/** The launch request that takes `veil` down at its `session-open`, or at its
 * end when no session opened (the terminal under it says why), and the step
 * that puts `veil` on the window the launch built. */
export function veilUntilOpen(req: TerminalOpts, veil: Veil) {
  let over = false;
  const unveil = () => {
    over = true;
    veil.layer.remove();
  };
  const onSession: OnSession = (...args) => {
    unveil();
    req.onSession?.(...args);
  };
  const onEnded: OnEnded = (...args) => {
    unveil();
    req.onEnded?.(...args);
  };
  return {
    req: { ...req, onSession, onEnded },
    place(win: ConsoleWin) {
      if (over || win.classList.contains("placeholder")) return;
      win.querySelector(".session-body")?.append(veil.layer);
    },
  };
}
