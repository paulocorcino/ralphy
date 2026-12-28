/* The search in the lines of a log that the page has: which lines match, the one
   the reader is at, and the marks on the page. */
import type { KeptLine } from "./wb-containers-log-lines.ts";
import { escapeRegExp } from "./wb-regexp.ts";

/** The name of the marked words in `16-containers-detail.css`. */
const WORDS = "containers-log-match";

export function logSearch() {
  let pattern: RegExp | null = null;
  let matches: number[] = [];
  let current: number | null = null;
  // Finds the matches again: the lines changed.
  const look = (lines: readonly KeptLine[]) => {
    const wanted = pattern;
    matches = wanted === null ? [] : lines.filter((l) => wanted.test(l.text)).map((l) => l.n);
    if (current !== null && !matches.includes(current)) current = null;
  };
  return {
    look,
    /** Search for `query`, and go to its first line. */
    seek(query: string, lines: readonly KeptLine[]) {
      pattern = query === "" ? null : new RegExp(escapeRegExp(query), "iu");
      look(lines);
      current = matches[0] ?? null;
    },
    /** Go to the next match, or to the one before; past an end it goes on at the other. */
    step(by: 1 | -1) {
      const from = by === 1 ? -1 : 0;
      const at = current === null ? from : matches.indexOf(current);
      current = matches.at((at + by) % Math.max(1, matches.length)) ?? null;
    },
    found: () => matches.length,
    /** The place of the current match, from 1; 0 for none. */
    place: () => (current === null ? 0 : matches.indexOf(current) + 1),
    current: () => current,
  };
}

/** A line on the page, with the element of its text. */
export type DrawnLine = { n: number; node: HTMLElement; text: HTMLElement };

function wordsIn(lines: readonly DrawnLine[], query: string): Range[] {
  const pattern = new RegExp(escapeRegExp(query), "giu");
  return lines.flatMap(({ text }) => {
    const words = text.firstChild;
    if (words === null) return [];
    return [...text.textContent.matchAll(pattern)].map((match) => {
      const range = text.ownerDocument.createRange();
      range.setStart(words, match.index);
      range.setEnd(words, match.index + match[0].length);
      return range;
    });
  });
}

/** Scrolls `box` to `line`, and sideways when its first word of `query` is not in view. */
export function showLine(box: HTMLElement, line: DrawnLine, query: string) {
  box.scrollTop = line.node.offsetTop - box.clientHeight / 2;
  const word = wordsIn([line], query)[0]?.getBoundingClientRect();
  if (word === undefined) return;
  const { left, right } = box.getBoundingClientRect();
  if (word.left < left || word.right > right) {
    box.scrollLeft += word.left - left - box.clientWidth / 2;
  }
}

/** Marks the current line and the words of `query`. A browser with no highlight
    registry marks only the line. */
export function markMatches(lines: readonly DrawnLine[], query: string, current: number | null) {
  for (const { n, node } of lines) node.classList.toggle("current", n === current);
  if (typeof CSS === "undefined" || !("highlights" in CSS)) return;
  if (query === "") CSS.highlights.delete(WORDS);
  else CSS.highlights.set(WORDS, new Highlight(...wordsIn(lines, query)));
}
