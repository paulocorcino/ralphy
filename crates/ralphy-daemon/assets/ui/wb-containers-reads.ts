/* Reads that never overlap, for the lists and the pane of the Containers tab. No Alpine and no
   page. */

/** One read at a time: what is asked during a read makes one more read after it. A reply that
 * is slower than the changes is thus shown, and not dropped for the next one. `join` makes one
 * question of two that wait. */
export function readsInTurn<T>(join: (held: T, next: T) => T) {
  let waiting: { asked: T } | null = null;
  let reading: Promise<void> | null = null;
  const drain = async (read: (asked: T) => Promise<void>) => {
    while (waiting !== null) {
      const { asked } = waiting;
      waiting = null;
      await read(asked);
    }
    reading = null;
  };
  return {
    /** Ends when every read that was asked for is done. `read` handles its own errors. */
    ask(asked: T, read: (asked: T) => Promise<void>): Promise<void> {
      waiting = { asked: waiting === null ? asked : join(waiting.asked, asked) };
      reading ??= drain(read);
      return reading;
    },
    /** Whether another read comes after the one that runs. */
    waits: () => waiting !== null,
  };
}

/** The last question counts. */
export const lastAsked = <T>(_held: T, next: T) => next;
