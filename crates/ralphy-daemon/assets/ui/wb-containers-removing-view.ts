/* What the Containers tab writes of the removals that the daemons run, and of what they left
   (ADR-0105 D16). Pure: no Alpine and no page. */
import { engineKey } from "./wb-containers-hosts.ts";
import type { Here } from "./wb-containers-hosts.ts";
import { outcomeOf } from "./wb-containers-removal-view.ts";
import type {
  EngineRemoved,
  EngineRemoving,
  NamedItem,
  RemovalItem,
  RemovalReply,
  RemovedKind,
} from "./wb-containers-removal-wire.d.ts";
import { KINDS } from "./wb-containers-view.ts";
import type { EngineAnswer } from "./wb-containers-wire.d.ts";

/** One removal of an engine, as its verbs name it. */
export type Numbered = { key: string; daemon: string | null; engine: string; number: string };
export type RunningLine = Numbered & { text: string; stop: string; cancelled: boolean };
export type LeftLine = Numbered & {
  place: string;
  text: string;
  items: RemovalItem[];
  reply: RemovalReply;
};

const containersIn = (items: NamedItem[]) => items.filter((item) => item.kind === "container");

const counted = (count: number, one: string) => `${count} ${count === 1 ? one : `${one}s`}`;

/** The ID of a volume is its name. */
const nameOf = ({ kind, id, name }: NamedItem) =>
  name ?? (kind === "volume" ? id : id.slice(0, 12));

/** What a removal is of: the name of one container, or how many there are. */
function subject(target: RemovedKind, items: NamedItem[], project?: string): string {
  if (target === "image") return "an image";
  if (target === "project") return `project ${project ?? ""}`.trim();
  const [first, ...others] = containersIn(items);
  if (first === undefined) return counted(items.length, "object");
  return others.length === 0 ? nameOf(first) : counted(others.length + 1, "container");
}

function leftText({ items, left }: EngineRemoving): string {
  if (items.length < 2 || left.length === 0) return "";
  const containers = containersIn(left).length;
  return containers > 0
    ? ` · ${containers} left`
    : ` · ${counted(left.length, "other object")} left`;
}

export function runningLines(engines: Here[], place: (one: Here) => string): RunningLine[] {
  return engines.flatMap((one) => {
    const { removing } = one.row;
    if (removing === undefined) return [];
    const { number, target, items, name, cancelled } = removing;
    const text = `Removing ${subject(target, items, name)}${leftText(removing)}`;
    return [
      {
        key: engineKey(one),
        daemon: one.daemon,
        engine: one.engine,
        number,
        text: [place(one), text].filter(Boolean).join(" · "),
        stop: cancelled ? "Stopping…" : "Stop removing",
        cancelled,
      },
    ];
  });
}

/** An item that ended, as the dialog names one of a plan. */
function planned(item: NamedItem): RemovalItem {
  const { kind, id } = item;
  const tags = kind === "image" && item.name !== undefined ? { tags: [item.name] } : {};
  return { kind, id, name: nameOf(item), offered: true, selected: true, ...tags };
}

const replyOf = ({
  number: _,
  target: __,
  items: ___,
  ...report
}: EngineRemoved): RemovalReply => ({
  status: "ok",
  ...report,
});

/** The results that left something. */
export function leftLines(engines: Here[], place: (one: Here) => string): LeftLine[] {
  return engines.flatMap((one) => {
    const { removed } = one.row;
    if (removed === undefined) return [];
    const [items, reply] = [removed.items.map((item) => planned(item)), replyOf(removed)];
    const outcome = outcomeOf(items, reply);
    if (outcome === null) return [];
    const where = place(one);
    return [
      {
        key: engineKey(one),
        daemon: one.daemon,
        engine: one.engine,
        number: removed.number,
        place: where,
        text: [where, outcome.counts].filter(Boolean).join(" · "),
        items,
        reply,
      },
    ];
  });
}

/** The toast for a removal of containers that this page saw, or "": what is left has its line. */
export function endedText(row: EngineAnswer, number: string): string {
  const removed = row.removed?.number === number ? row.removed : undefined;
  if (removed === undefined) return "A removal ended. Its result is not here any more.";
  const isAllGone =
    outcomeOf(
      removed.items.map((item) => planned(item)),
      replyOf(removed),
    ) === null;
  return isAllGone ? `Removed ${subject(removed.target, removed.items)}.` : "";
}

/** The engine in the words of its rows. */
export const engineName = ({ row }: Here) => `${KINDS[row.kind].name} ${KINDS[row.kind].system}`;
