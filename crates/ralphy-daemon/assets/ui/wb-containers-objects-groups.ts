/* The groups of the Volumes and Networks lists of the Containers tab, and what the filter of
   those lists keeps (ADR-0105 D9). Pure: no Alpine and no page. */
import type { Item, ObjectRow } from "./wb-containers-objects-view.ts";
import type { ObjectKind } from "./wb-containers-wire.d.ts";

const HEX = /^[0-9a-f]{64}$/u;
/** Whether `name` is the one that an engine gives to a volume that has none: 64 hex digits. */
export const isUnnamed = (name: string) => HEX.test(name);

/** `unknown`: nothing uses a network, and its daemon does not say if the engine made it. */
export type Use = "in-use" | "unused" | "built-in" | "unknown";

/** What the filter of the header keeps. */
export type UseFilter = "all" | "in-use" | "unused";

export function useOf(item: Item): Use {
  if (item.kind === "networks" && item.row.built_in === true) return "built-in";
  if (item.row.containers.length > 0) return "in-use";
  return item.kind === "networks" && item.row.built_in === undefined ? "unknown" : "unused";
}

/** `label`: "" for a list with no groups. */
export type RowGroup = {
  key: string;
  label: string;
  icon: string;
  rows: ObjectRow[];
  ticks: string[];
};

type Part = { label: string; has: (row: ObjectRow) => boolean };

const IN_USE: Part = { label: "In use", has: ({ use }) => use === "in-use" };
const PARTS: Record<Exclude<ObjectKind, "images">, { icon: string; parts: Part[] }> = {
  volumes: {
    icon: "bi-hdd",
    parts: [
      IN_USE,
      { label: "Unused, with a name", has: (row) => row.use === "unused" && !isUnnamed(row.id) },
      { label: "Unused, no name", has: (row) => row.use === "unused" && isUnnamed(row.id) },
    ],
  },
  networks: {
    icon: "bi-diagram-3",
    parts: [
      IN_USE,
      { label: "Unused", has: ({ use }) => use === "unused" },
      { label: "Not in use, or made by the engine", has: ({ use }) => use === "unknown" },
      { label: "Made by the engine", has: ({ use }) => use === "built-in" },
    ],
  },
};

/** The oldest first: the sizes come later, and a row must not move under the pointer. */
const byAge = (a: ObjectRow, b: ObjectRow) =>
  (a.created ?? Infinity) - (b.created ?? Infinity) || a.name.localeCompare(b.name);

/** The groups of `rows` that are not empty. */
export function groupsOf(list: ObjectKind, key: string, rows: ObjectRow[]): RowGroup[] {
  if (list === "images") return [{ key: `${key}/images`, label: "", icon: "", rows, ticks: [] }];
  const { icon, parts } = PARTS[list];
  return parts
    .map(({ label, has }) => ({
      key: `${key}/${list}/${label}`,
      label,
      icon,
      rows: rows.filter((row) => has(row)).toSorted(byAge),
    }))
    .filter((group) => group.rows.length > 0)
    .map((group) => ({
      ...group,
      ticks: group.rows.flatMap(({ tick }) => (tick === "" ? [] : [tick])),
    }));
}
