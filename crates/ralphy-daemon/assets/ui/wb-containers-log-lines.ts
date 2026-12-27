/* The lines of a log that the page keeps, and which of them report an error.
   Pure: no Alpine and no page. */
import type { LogLine } from "./wb-containers-wire.d.ts";

export const KEPT_LINES = 5000;
/** The UTF-8 bytes of the text of all kept lines. */
const KEPT_BYTES = 8 * 1024 * 1024;

/** A line that the page holds: `n` counts the lines, from the first one on. */
export type KeptLine = LogLine & { n: number; failed: boolean };

const ERROR_WORDS = /error|fatal|panic|exception/iu;

/** Whether the line is from stderr or holds a word of an error. */
export function reportsError({ stream, text }: LogLine): boolean {
  return stream === "stderr" || ERROR_WORDS.test(text);
}

/** The last lines, within the two limits. */
export function logRing() {
  const encoder = new TextEncoder();
  const bytesOf = ({ text }: LogLine) => encoder.encode(text).length;
  let lines: KeptLine[] = [];
  let bytes = 0;
  let next = 0;
  return {
    add(batch: LogLine[]) {
      for (const line of batch) {
        lines.push({ ...line, n: next, failed: reportsError(line) });
        bytes += bytesOf(line);
        next += 1;
      }
      let old = 0;
      for (const line of lines) {
        if (lines.length - old <= KEPT_LINES && bytes <= KEPT_BYTES) break;
        bytes -= bytesOf(line);
        old += 1;
      }
      lines.splice(0, old);
    },
    clear() {
      lines = [];
      bytes = 0;
    },
    lines: (): readonly KeptLine[] => lines,
  };
}
