/* The lines of a log that the page keeps, and which of them report an error.
   Pure: no Alpine and no page. */
import type { LogLine } from "./wb-containers-wire.d.ts";

export const KEPT_LINES = 5000;

/** A line that the page holds: `n` counts the lines, from the first one on. */
export type KeptLine = LogLine & { n: number; failed: boolean };

const ERROR_WORDS = /error|fatal|panic|exception/iu;

/** Whether the line is from stderr or holds a word of an error. */
export function reportsError({ stream, text }: LogLine): boolean {
  return stream === "stderr" || ERROR_WORDS.test(text);
}

/** The last `most` lines. */
export function logRing(most = KEPT_LINES) {
  let lines: KeptLine[] = [];
  let next = 0;
  return {
    add(batch: LogLine[]) {
      for (const line of batch) {
        lines.push({ ...line, n: next, failed: reportsError(line) });
        next += 1;
      }
      if (lines.length > most) lines.splice(0, lines.length - most);
    },
    clear() {
      lines = [];
    },
    lines: (): readonly KeptLine[] => lines,
  };
}
