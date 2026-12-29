/* ---------------------------------------------------------------------------
   The Logs tab of the detail pane (ADR-0105 D13; ADR-0073 D2).

   `wbContainersLogs` holds one channel at the `logs` level while its tab shows,
   and no channel otherwise. The lines are not reactive: each change bumps
   `version`, and `paint` adds the new ones to the box as text nodes.

   `main.ts` registers it as `wbContainersLogs` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { gatherLines } from "./wb-containers-log-earlier.ts";
import { FIRST_LINES, KEPT_LINES, linesAfter, logRing } from "./wb-containers-log-lines.ts";
import type { KeptLine } from "./wb-containers-log-lines.ts";
import { logSearch, markMatches, showLine } from "./wb-containers-log-search.ts";
import type { DrawnLine } from "./wb-containers-log-search.ts";
import type { LogEndReason } from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import type { LogTarget } from "./wb-daemon-subscriptions.ts";
import { sendWindow } from "./wb-events.ts";
import { count } from "./wb-number.ts";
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

function lineNode(document: Document, line: KeptLine): DrawnLine {
  const node = document.createElement("div");
  node.className = line.failed ? "containers-log-line failed" : "containers-log-line";
  const text = document.createElement("span");
  text.textContent = line.text;
  if (line.at === undefined) {
    node.append(text);
    return { n: line.n, node, text };
  }
  const time = document.createElement("span");
  time.className = "containers-log-time";
  time.textContent = exactTime(line.at);
  node.append(time, text);
  return { n: line.n, node, text };
}

/** The lines of `lines` that come after the line `last`: `n` has no holes. */
function newerThan(lines: readonly KeptLine[], last: number) {
  const end = lines.at(-1)?.n ?? last;
  return lines.slice(Math.max(0, lines.length - (end - last)));
}

/** Draws the lines into a box, adding only the ones that it has not drawn, and gives
    all the lines of the box. */
function painter() {
  let box: HTMLElement | null = null;
  let filtered = false;
  let drawn: DrawnLine[] = [];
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
    const added = lineNode(into.ownerDocument, line);
    into.append(added.node);
    drawn.push(added);
  };
  return (into: HTMLElement, lines: readonly KeptLine[], errorsOnly: boolean) => {
    if (into !== box || errorsOnly !== filtered) reset(into, errorsOnly);
    trim(lines);
    for (const line of newerThan(lines, last)) {
      if (!errorsOnly || line.failed) append(into, line);
    }
    last = lines.at(-1)?.n ?? last;
    return drawn;
  };
}

/** Sets whether a long line goes on in the next row. A change gives the first line in view,
    whose place it moves. */
function setWrap(box: HTMLElement, drawn: readonly DrawnLine[], wraps: boolean) {
  if (box.classList.contains("wrap") === wraps) return null;
  const first = drawn.find(({ node }) => node.offsetTop >= box.scrollTop);
  box.classList.toggle("wrap", wraps);
  return first?.node ?? null;
}

/** What the detail pane says to follow. After a log that ended, `running` is
    from a read that was made later. */
export type Tail = { target: Selection | null; running: boolean };

const sameLog = (a: Selection | null, b: Selection | null) =>
  a?.daemon === b?.daemon && a?.engine === b?.engine && a?.id === b?.id;

export function wbContainersLogs() {
  const ring = logRing();
  const draw = painter();
  const search = logSearch();
  // The lines of a log that is read again from an earlier line.
  let earlier: ReturnType<typeof gatherLines> | null = null;
  // What the next paint does to the scroll position.
  let scroll: "keep" | "match" | null = null;
  let channel: { close: () => void } | null = null;
  let target: Selection | null = null;
  let revision = 0;
  // Whether the last follow stopped because the container did.
  let stopped = false;
  let wasRunning = false;
  // When the page last followed the log again by itself, and the wait for the next time.
  let againAt = Number.NEGATIVE_INFINITY;
  let wait: ReturnType<typeof setTimeout> | undefined;
  // The last line that came while the log was at its end, or null before the first one.
  let seen: number | null = null;
  let drawing = false;
  return component([], {
    timestamps: false,
    wraps: false,
    errorsOnly: false,
    following: true,
    /** Why no more lines come, or "". */
    ended: "",
    count: 0,
    /** How many lines came since the reader left the end. */
    news: 0,
    version: 0,
    /** Whether the page asked for the earlier lines, and whether they still come. */
    hasEarlier: false,
    loading: false,
    query: "",
    found: 0,
    place: 0,

    tail({ target: wanted, running }: Tail) {
      const started = running && !wasRunning;
      wasRunning = running;
      if (!sameLog(wanted, target)) {
        target = wanted;
        this.hasEarlier = false;
        this.query = "";
        search.seek("", []);
        this.restart();
      } else if (started && stopped) {
        this.again();
      }
    },
    /** Follow the log from its last lines, at its end. */
    restart() {
      this.following = true;
      this.wipe();
      this.follow(this.hasEarlier ? KEPT_LINES : FIRST_LINES);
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
      this.follow(FIRST_LINES);
    },
    /** What the daemon is asked, for a log that starts with `tail` lines. */
    asked({ daemon, engine, id }: Selection, tail: number): LogTarget {
      return {
        ...(daemon === null ? {} : { daemon }),
        engine,
        id,
        timestamps: this.timestamps,
        ...(tail === FIRST_LINES ? {} : { tail }),
      };
    },
    follow(tail: number) {
      this.dropEarlier();
      clearTimeout(wait);
      channel?.close();
      channel = null;
      stopped = false;
      this.ended = "";
      if (target === null) return;
      let isFirst = true;
      let after = linesAfter(ring.lines());
      channel = window.WBDaemon.subscribeContainerLogs(this.asked(target, tail), {
        // The daemon sends the last lines again on each open.
        onOpen: () => {
          if (!isFirst) {
            this.dropEarlier();
            this.hasEarlier = tail === KEPT_LINES;
            this.wipe();
            after = linesAfter([]);
          }
          isFirst = false;
        },
        onLines: (lines) => {
          if (earlier !== null) {
            earlier.add(lines);
            return;
          }
          ring.add(after(lines));
          this.changedSoon();
        },
        onEnd: (end) => {
          earlier?.finish();
          this.ended = ENDS[end];
          if (end !== "ended") return;
          stopped = true;
          wasRunning = false;
          sendWindow(window, "workbench:containers-log-ended");
        },
        onFailed: () => {
          this.dropEarlier();
          this.ended = UNREAD;
        },
      });
    },
    canLoadEarlier() {
      return !this.hasEarlier && this.count >= FIRST_LINES && this.count < KEPT_LINES;
    },
    /** Read the log again from an earlier line. The lines on the page stay until all have come,
        and the reader stays at the same line. */
    loadEarlier() {
      this.follow(KEPT_LINES);
      this.loading = true;
      earlier = gatherLines(KEPT_LINES, (lines) => {
        earlier = null;
        this.loading = false;
        this.hasEarlier = true;
        scroll = "keep";
        ring.clear();
        seen = null;
        ring.add(lines);
        this.changed();
      });
    },
    dropEarlier() {
      earlier?.drop();
      earlier = null;
      this.loading = false;
    },
    wipe() {
      ring.clear();
      seen = null;
      this.changed();
    },
    /** Draws once a frame, however many batches come: a hidden page draws nothing. */
    changedSoon() {
      if (drawing) return;
      drawing = true;
      window.requestAnimationFrame(() => {
        drawing = false;
        this.changed();
      });
    },
    changed() {
      this.count = ring.lines().length;
      this.countNews();
      search.look(this.shown());
      this.redraw();
    },
    redraw() {
      revision += 1;
      this.version = revision;
      this.found = search.found();
      this.place = search.place();
    },
    shown() {
      return this.errorsOnly ? ring.lines().filter((line) => line.failed) : ring.lines();
    },
    countNews() {
      if (this.following || seen === null) seen = ring.lines().at(-1)?.n ?? null;
      const from = seen ?? 0;
      this.news = this.following ? 0 : this.shown().filter(({ n }) => n > from).length;
    },
    // A box that gets lower or narrower would leave its end.
    watchSize(box: HTMLElement) {
      new ResizeObserver(() => {
        if (this.following) box.scrollTop = box.scrollHeight;
      }).observe(box);
    },
    // Run by `x-effect` on the box of the lines.
    paint(box: HTMLElement) {
      // Read so that the effect runs again for new lines.
      if (this.version < 0) return;
      const fromEnd = box.scrollHeight - box.scrollTop;
      const drawn = draw(box, ring.lines(), this.errorsOnly);
      const first = setWrap(box, drawn, this.wraps);
      markMatches(drawn, this.query, search.current());
      if (this.following) box.scrollTop = box.scrollHeight;
      else if (scroll === "keep") box.scrollTop = box.scrollHeight - fromEnd;
      else if (scroll === "match") this.showMatch(box, drawn);
      else if (first !== null) box.scrollTop = first.offsetTop;
      scroll = null;
    },
    showMatch(box: HTMLElement, drawn: readonly DrawnLine[]) {
      const line = drawn.find(({ n }) => n === search.current());
      if (line !== undefined) showLine(box, line, this.query);
    },
    scrolled(box: HTMLElement) {
      this.setFollowing(box.scrollHeight - box.scrollTop - box.clientHeight <= AT_END);
    },
    setFollowing(following: boolean) {
      if (following === this.following) return;
      this.following = following;
      this.countNews();
    },
    toggleFollow() {
      this.setFollowing(!this.following);
    },
    toggleWrap() {
      this.wraps = !this.wraps;
    },
    // Only the engine knows the times, so the log is read again.
    toggleTimes() {
      this.timestamps = !this.timestamps;
      this.restart();
    },
    setErrorsOnly(errorsOnly: boolean) {
      this.errorsOnly = errorsOnly;
      this.countNews();
      search.look(this.shown());
      this.redraw();
    },
    setQuery(query: string) {
      this.query = query;
      search.seek(query, this.shown());
      this.goToMatch();
    },
    step(by: 1 | -1) {
      search.step(by);
      this.goToMatch();
    },
    stepFrom(enter: KeyboardEvent) {
      this.step(enter.shiftKey ? -1 : 1);
    },
    goToMatch() {
      if (search.current() !== null) {
        this.following = false;
        scroll = "match";
      }
      this.redraw();
    },
    foundText() {
      if (this.query === "") return "";
      if (this.found === 0) return "No match";
      return this.place === 0
        ? `${count(this.found)} found`
        : `${count(this.place)} of ${count(this.found)}`;
    },
    earlierText() {
      return this.loading ? "Loading…" : "Load earlier lines";
    },
    newsText() {
      return this.news === 1 ? "1 new line" : `${count(this.news)} new lines`;
    },
    countText() {
      return this.count === 1 ? "1 line" : `${count(this.count)} lines`;
    },
  });
}
