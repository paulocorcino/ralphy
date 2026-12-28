/* ---------------------------------------------------------------------------
   The Logs tab of the detail pane (ADR-0105 D13; ADR-0073 D2).

   `wbContainersLogs` holds one channel at the `logs` level while its tab shows,
   and no channel otherwise. The lines are not reactive: each change bumps
   `version`, and `paint` adds the new ones to the box as text nodes.

   `main.ts` registers it as `wbContainersLogs` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { linesAfter, logRing } from "./wb-containers-log-lines.ts";
import type { KeptLine } from "./wb-containers-log-lines.ts";
import type { LogEndReason } from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import { sendWindow } from "./wb-events.ts";
import { exactTime } from "./wb-time.ts";

const ENDS: Record<LogEndReason, string> = {
  ended: "The container does not run: this is all its log.",
  "no-container": "This container was removed.",
  "no-engine": "This engine is no longer here.",
  "engine-lost": "The engine stopped answering.",
  off: "The containers view is off.",
};
const UNREAD = "Could not read the log.";
/** The distance from the end, in pixels, that still counts as the end. */
const AT_END = 4;
/** The shortest time between two follows that the page starts by itself: a container
    can restart, or an engine can end a follow, again and again. */
const AGAIN_MS = 2000;

function lineNode(document: Document, line: KeptLine) {
  const node = document.createElement("div");
  node.className = line.failed ? "containers-log-line failed" : "containers-log-line";
  const text = document.createElement("span");
  text.textContent = line.text;
  if (line.at === undefined) {
    node.append(text);
    return node;
  }
  const time = document.createElement("span");
  time.className = "containers-log-time";
  time.textContent = exactTime(line.at);
  node.append(time, text);
  return node;
}

type Drawn = { n: number; node: HTMLElement };

/** The lines of `lines` that come after the line `last`: `n` has no holes. */
function newerThan(lines: readonly KeptLine[], last: number) {
  const end = lines.at(-1)?.n ?? last;
  return lines.slice(Math.max(0, lines.length - (end - last)));
}

/** Draws the lines into a box, adding only the ones that it has not drawn. */
function painter() {
  let box: HTMLElement | null = null;
  let filtered = false;
  let drawn: Drawn[] = [];
  let last = -1;
  const reset = (into: HTMLElement, errorsOnly: boolean) => {
    box = into;
    filtered = errorsOnly;
    drawn = [];
    last = -1;
    into.replaceChildren();
  };
  // Takes out the lines that the page keeps no longer.
  const trim = (lines: readonly KeptLine[]) => {
    const first = lines[0]?.n ?? Number.POSITIVE_INFINITY;
    while (drawn[0] && drawn[0].n < first) drawn.shift()?.node.remove();
  };
  const append = (into: HTMLElement, line: KeptLine) => {
    const node = lineNode(into.ownerDocument, line);
    into.append(node);
    drawn.push({ n: line.n, node });
  };
  return (into: HTMLElement, lines: readonly KeptLine[], errorsOnly: boolean) => {
    if (into !== box || errorsOnly !== filtered) reset(into, errorsOnly);
    trim(lines);
    for (const line of newerThan(lines, last)) {
      if (!errorsOnly || line.failed) append(into, line);
    }
    last = lines.at(-1)?.n ?? last;
  };
}

/** What the detail pane says to follow. After a log that ended, `running` is
    from a read that was made later. */
export type Tail = { target: Selection | null; running: boolean };

const sameLog = (a: Selection | null, b: Selection | null) =>
  a?.daemon === b?.daemon && a?.engine === b?.engine && a?.id === b?.id;

export function wbContainersLogs() {
  const ring = logRing();
  const draw = painter();
  let channel: { close: () => void } | null = null;
  let target: Selection | null = null;
  let revision = 0;
  // Whether the last follow stopped because the container did.
  let stopped = false;
  let wasRunning = false;
  // When the page last followed the log again by itself, and the wait for the next time.
  let againAt = Number.NEGATIVE_INFINITY;
  let wait: ReturnType<typeof setTimeout> | undefined;
  return component([], {
    timestamps: false,
    errorsOnly: false,
    following: true,
    /** Why no more lines come, or "". */
    ended: "",
    count: 0,
    version: 0,

    tail({ target: wanted, running }: Tail) {
      const started = running && !wasRunning;
      wasRunning = running;
      if (!sameLog(wanted, target)) {
        target = wanted;
        this.restart();
      } else if (started && stopped) {
        this.again();
      }
    },
    /** Follow the log from its last lines, at its end. */
    restart() {
      this.following = true;
      this.wipe();
      this.follow();
    },
    /** Follow the log of a container that runs again. The lines on the page stay, so a reader
        who scrolled up is not moved. */
    again() {
      clearTimeout(wait);
      const left = againAt + AGAIN_MS - performance.now();
      if (left > 0) {
        wait = setTimeout(() => {
          this.again();
        }, left);
        return;
      }
      againAt = performance.now();
      this.follow();
    },
    follow() {
      clearTimeout(wait);
      channel?.close();
      channel = null;
      stopped = false;
      this.ended = "";
      if (target === null) return;
      let isFirst = true;
      let after = linesAfter(ring.lines());
      const { daemon, engine, id } = target;
      channel = window.WBDaemon.subscribeContainerLogs(
        { ...(daemon === null ? {} : { daemon }), engine, id, timestamps: this.timestamps },
        {
          // The daemon sends the last lines again on each open.
          onOpen: () => {
            if (!isFirst) {
              this.wipe();
              after = linesAfter([]);
            }
            isFirst = false;
          },
          onLines: (lines) => {
            ring.add(after(lines));
            this.changed();
          },
          onEnd: (end) => {
            this.ended = ENDS[end];
            if (end !== "ended") return;
            stopped = true;
            wasRunning = false;
            sendWindow(window, "workbench:containers-log-ended");
          },
          onFailed: () => {
            this.ended = UNREAD;
          },
        },
      );
    },
    wipe() {
      ring.clear();
      this.changed();
    },
    changed() {
      revision += 1;
      this.version = revision;
      this.count = ring.lines().length;
    },
    // Run by `x-effect` on the box of the lines.
    paint(box: HTMLElement) {
      // Read so that the effect runs again for new lines.
      if (this.version < 0) return;
      draw(box, ring.lines(), this.errorsOnly);
      if (this.following) box.scrollTop = box.scrollHeight;
    },
    scrolled(box: HTMLElement) {
      this.following = box.scrollHeight - box.scrollTop - box.clientHeight <= AT_END;
    },
    toggleFollow() {
      this.following = !this.following;
    },
    // Only the engine knows the times, so the log is read again.
    toggleTimes() {
      this.timestamps = !this.timestamps;
      this.restart();
    },
    setErrorsOnly(errorsOnly: boolean) {
      this.errorsOnly = errorsOnly;
    },
    countText() {
      return this.count === 1 ? "1 line" : `${this.count} lines`;
    },
  });
}
