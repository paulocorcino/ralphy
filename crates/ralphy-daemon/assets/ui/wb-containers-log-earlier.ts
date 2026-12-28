/* The lines of a log that is read again from an earlier line. They come in many
   frames, and no frame says that the old lines are over: they are complete when
   there are enough, when none came for a while, or after a time limit. */
import type { LogLine } from "./wb-containers-wire.d.ts";

/** The daemon sends the lines it has at least every 100 ms. */
const QUIET_MS = 400;
const MOST_MS = 3000;

/** Gathers up to `most` lines, then gives them all to `done`, once. */
export function gatherLines(most: number, done: (lines: LogLine[]) => void) {
  const lines: LogLine[] = [];
  let quiet: ReturnType<typeof setTimeout> | undefined;
  let limit: ReturnType<typeof setTimeout> | undefined;
  let over = false;
  const drop = () => {
    over = true;
    clearTimeout(quiet);
    clearTimeout(limit);
  };
  const finish = () => {
    if (over) return;
    drop();
    done(lines);
  };
  return {
    add(batch: LogLine[]) {
      lines.push(...batch);
      if (lines.length >= most) {
        finish();
        return;
      }
      clearTimeout(quiet);
      quiet = setTimeout(finish, QUIET_MS);
      limit ??= setTimeout(finish, MOST_MS);
    },
    finish,
    drop,
  };
}
