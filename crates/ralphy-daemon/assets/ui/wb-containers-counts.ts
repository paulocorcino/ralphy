/* The numbers of images, volumes and networks in the header of the Containers tab
   (ADR-0105 D9, D21): when they are read, and which number of an engine is the newest.
   No Alpine: `wbContainers` shows what it is told. */
import { apiFetch } from "./wb-api.ts";
import type {
  DaemonContainers,
  EngineAnswer,
  ListCounts,
  ObjectKind,
} from "./wb-containers-wire.d.ts";

/** The least time between the starts of two reads. */
const EVERY_MS = 5000;
const KINDS: ObjectKind[] = ["images", "volumes", "networks"];

/** The numbers of each engine, by `numberKey`. */
export type Numbers = Record<string, ListCounts>;

export const numberKey = (daemon: string | null, engine: EngineAnswer) =>
  `${daemon ?? ""}/${engine.id ?? engine.kind}`;

const enginesOf = (daemons: DaemonContainers[]) =>
  daemons.flatMap(({ daemon, engines }) =>
    engines.map((engine) => ({ key: numberKey(daemon, engine), engine })),
  );

function numbersOf(of: (kind: ObjectKind) => number | undefined): ListCounts {
  const numbers: ListCounts = {};
  for (const kind of KINDS) {
    const number = of(kind);
    if (number !== undefined) numbers[kind] = number;
  }
  return numbers;
}

/** The numbers of a read of the counts; a list in `newer` keeps the number it gave. */
function counted(held: Numbers, daemons: DaemonContainers[], newer: Set<ObjectKind>): Numbers {
  return Object.fromEntries(
    enginesOf(daemons).map(({ key, engine }) => {
      const of = (kind: ObjectKind) =>
        newer.has(kind) ? held[key]?.[kind] : engine.counts?.[kind];
      return [key, numbersOf(of)] as const;
    }),
  );
}

// An engine that gave no list, or is too old to give it, has no number of it.
const lengthOf = (engine: EngineAnswer, list: ObjectKind) => {
  const items = engine.state === "ready" ? engine[list] : undefined;
  return items === undefined ? undefined : items.length + engine.more;
};

/** The numbers after a read of the list `list`, whose own numbers are the newest. */
function withList(held: Numbers, list: ObjectKind, daemons: DaemonContainers[]): Numbers {
  const read = enginesOf(daemons).map(({ key, engine }) => {
    const of = (kind: ObjectKind) => (kind === list ? lengthOf(engine, list) : held[key]?.[kind]);
    return [key, numbersOf(of)] as const;
  });
  return { ...held, ...Object.fromEntries(read) };
}

/** Without the engines that a read of the containers lost. */
function withoutLost(held: Numbers, daemons: DaemonContainers[]): Numbers {
  const ready = enginesOf(daemons).filter(({ engine }) => engine.state === "ready");
  const kept = ready.flatMap(({ key }) => {
    const numbers = held[key];
    return numbers === undefined ? [] : [[key, numbers] as const];
  });
  return Object.fromEntries(kept);
}

async function readCounts(): Promise<DaemonContainers[] | null> {
  try {
    const res = await apiFetch("GET /api/containers?kind", { query: { kind: "counts" } });
    return res.ok ? (await res.json()).daemons : null;
  } catch {
    // The old numbers stay, and the next change reads them again.
    return null;
  }
}

/** One read of the counts at a time, at most one every `EVERY_MS`, and only while `hold`. */
export function countsReader() {
  let tell: ((numbers: Numbers) => void) | null = null;
  let numbers: Numbers = {};
  // The lists that were read since the read of the counts began.
  let newer = new Set<ObjectKind>();
  let wanted = false;
  let reading = false;
  let pause: ReturnType<typeof setTimeout> | undefined;
  // Counts the drops: a reply of before one is left out.
  let drops = 0;
  const give = (next: Numbers) => {
    numbers = next;
    tell?.(next);
  };
  const due = () => tell !== null && wanted && !reading && pause === undefined;
  const run = async (): Promise<void> => {
    if (!due()) return;
    wanted = false;
    reading = true;
    newer = new Set();
    pause = setTimeout(() => {
      pause = undefined;
      void run();
    }, EVERY_MS);
    const held = drops;
    const daemons = await readCounts();
    reading = false;
    if (daemons !== null && held === drops) give(counted(numbers, daemons, newer));
    void run();
  };
  return {
    hold(told: (numbers: Numbers) => void) {
      tell = told;
    },
    drop() {
      tell = null;
      wanted = false;
      drops += 1;
      clearTimeout(pause);
      pause = undefined;
    },
    /** Read the counts now, or when the last read and its pause are over. */
    ask() {
      wanted = tell !== null;
      void run();
    },
    listRead(list: ObjectKind, daemons: DaemonContainers[]) {
      newer.add(list);
      give(withList(numbers, list, daemons));
    },
    containersRead(daemons: DaemonContainers[]) {
      give(withoutLost(numbers, daemons));
    },
  };
}
