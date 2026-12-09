/* ---------------------------------------------------------------------------
   The mark of a console row: the logo or monogram the roster serves for the
   row's adapter, or `bi-terminal` for a plain console and for an adapter the
   roster has no mark for. The ADE keeps no list of adapters.
   --------------------------------------------------------------------------- */
import type { RosterRow } from "./wb-agents.ts";
import { setSanitizedSvg } from "./wb-html.ts";

/** What a row shows. `cls` is a class of `.console-row-mark`. */
export type RowMark = {
  isIcon: boolean;
  isPainted: boolean;
  cls: string;
  svg: string;
  monogram: string;
};

const ICON: RowMark = { isIcon: true, isPainted: false, cls: "", svg: "", monogram: "" };

export function markOf(
  roster: readonly RosterRow[] | null | undefined,
  agent: string | undefined,
  plain: boolean,
): RowMark {
  const mark = plain ? undefined : roster?.find((r) => r.id === agent)?.mark;
  if (mark === undefined) return ICON;
  if ("svg" in mark) return { ...ICON, isIcon: false, isPainted: true, cls: "logo", svg: mark.svg };
  return { ...ICON, isIcon: false, isPainted: true, cls: "monogram", monogram: mark.monogram };
}

/** Paints the mark of `row` into `el`; the served SVG is cleaned first. */
export function paintMark(el: Element, row: { mark: RowMark }): void {
  const { svg, monogram } = row.mark;
  if (svg === "") {
    el.textContent = monogram;
    return;
  }
  setSanitizedSvg(el, DOMPurify.sanitize(svg, { USE_PROFILES: { svg: true } }));
}
