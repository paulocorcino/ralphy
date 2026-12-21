/* ---------------------------------------------------------------------------
   What a console says when its end frame names an exit code or a cause, and
   whether its window becomes an inactive console.
   --------------------------------------------------------------------------- */
import { WBFleet } from "./wb-fleet.ts";
import type { ConsoleWin } from "./wb-types.d.ts";

// The end facts of a `session-end` frame, as the page keeps them.
export type EndedFacts = { exitCode: number | null; cause: string | null };

export function endedFacts(payload: { exit_code?: unknown; cause?: unknown } | undefined) {
  const code = payload?.exit_code;
  return {
    exitCode: typeof code === "number" && Number.isInteger(code) ? code : null,
    cause: typeof payload?.cause === "string" ? payload.cause : null,
  };
}

// The sentence for an end, or null when the frame names no cause.
export function endedText(facts: EndedFacts | null | undefined): string | null {
  if (!facts) return null;
  if (facts.cause === "closed") return "Closed";
  if (facts.cause !== "exited") return null;
  return facts.exitCode === null ? "Ended" : `Ended with exit code ${facts.exitCode}`;
}

/** Whether `win`, whose session ended with `announced`, becomes an inactive
 * console: a recorded agent console of this computer that this page did not
 * end (ADR-0083 amendment 2026-12-20, D21). */
export function restsAtEnd(win: ConsoleWin, announced: string | null): boolean {
  if (announced !== "child-exited" || win._ending) return false;
  return win._deskKind === "agent" && !win._deskUnrecorded && !WBFleet.isPeerRef(win._deskRepo);
}
