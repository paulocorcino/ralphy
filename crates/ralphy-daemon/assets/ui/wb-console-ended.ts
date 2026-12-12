/* ---------------------------------------------------------------------------
   What a console says when its end frame names an exit code or a cause.
   --------------------------------------------------------------------------- */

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
