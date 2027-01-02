/* The removal dialog with many objects of one kind: one line for the kind, which opens
   (ADR-0105 D16). Pure: no Alpine and no page. */
import { some } from "./wb-containers-removal-view.ts";
import type { Row, Ticks } from "./wb-containers-removal-view.ts";

/** The most objects of one kind that each have a line from the start. */
const MOST_ROWS = 5;

/** A line of the dialog: an object, or a kind with the lines of its objects in `rows`. */
export type Line = Row & {
  rows: Row[];
  /** Some of its objects are ticked, and some are not. */
  partly: boolean;
  /** "Show all", or "" for an object. */
  fold: string;
};

const lineOf = (row: Row): Line => ({ ...row, rows: [], partly: false, fold: "" });

function kindLine(many: string, rows: Row[], isOpen: boolean): Line {
  const ticked = rows.filter((row) => row.ticked).length;
  const isUnnamed = many === "volumes with no name";
  const note = isUnnamed ? "Their data is lost." : some(rows.map(({ name }) => name));
  return {
    key: `many ${many}`,
    many,
    name: "",
    named: false,
    label: `${rows.length} ${many}`,
    note: isUnnamed && ticked === 0 ? "" : note,
    ticked: ticked === rows.length,
    partly: ticked > 0 && ticked < rows.length,
    locked: rows.every((row) => row.locked),
    classes: "",
    rows,
    fold: isOpen ? "Show less" : "Show all",
  };
}

/** The lines for `rows`. With a kind in one line, what stays comes first. */
export function foldRows(rows: Row[], open: Record<string, boolean>): Line[] {
  const kinds = [...new Set(rows.map((row) => row.many))].filter((many) => many !== "");
  const of = (many: string) => rows.filter((row) => row.many === many);
  const folded = new Set(kinds.filter((many) => of(many).length > MOST_ROWS));
  if (folded.size === 0) return rows.map((row) => lineOf(row));
  const alone = rows.filter((row) => !folded.has(row.many));
  const stays = alone.filter((row) => row.classes === "stays");
  const others = alone.filter((row) => row.classes !== "stays");
  const many = [...folded].flatMap((name) => {
    const line = kindLine(name, of(name), open[`many ${name}`] === true);
    return line.fold === "Show less" ? [line, ...line.rows.map((row) => inKind(row))] : [line];
  });
  return [...stays.map((row) => lineOf(row)), ...many, ...others.map((row) => lineOf(row))];
}

/** The lines of the red box: with two volumes or more that have a name, one box for them all. */
export function boxLines(rows: Row[], open: Record<string, boolean>): Line[] {
  const named = rows.filter((row) => row.named);
  const lines = foldRows(rows, open);
  if (named.length < 2) return lines;
  const all = kindLine("named volumes", named, false);
  return [
    { ...all, label: `Remove all ${named.length} named volumes`, note: "", fold: "" },
    ...lines,
  ];
}

const inKind = (row: Row): Line => ({ ...lineOf(row), classes: `${row.classes} in-kind`.trim() });

/** The ticks after a click on `line`: a kind ticks each object that has a choice. */
export function toggled(line: Line, ticks: Ticks): Ticks {
  const rows = line.rows.length === 0 ? [line] : line.rows.filter((row) => !row.locked);
  return { ...ticks, ...Object.fromEntries(rows.map(({ key }) => [key, !line.ticked])) };
}
