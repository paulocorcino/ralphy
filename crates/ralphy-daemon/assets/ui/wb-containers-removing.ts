/* ---------------------------------------------------------------------------
   The removals that the daemons run, under the header of the Containers tab
   (ADR-0105 D16; ADR-0073 D2).

   `wbContainersRemoving` reads them from each list of `wbContainers`. A daemon keeps
   what a removal left until a page closes it or the next one that it runs by itself begins,
   so every page shows the same lines.
   A page tells the end only of a removal that it saw.

   `main.ts` registers it as `wbContainersRemoving` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { engineKey, enginesOf } from "./wb-containers-hosts.ts";
import type { Here, TickKind } from "./wb-containers-hosts.ts";
import { endedText, engineName, leftLines, runningLines } from "./wb-containers-removing-view.ts";
import type { LeftLine, Numbered, RunningLine } from "./wb-containers-removing-view.ts";
import type { DaemonContainers } from "./wb-containers-wire.d.ts";
import { hostName } from "./wb-containers.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";

/** `number` is that of a removal that runs on `engine` of `daemon`, of the objects `ids`. */
export type Begun = {
  daemon: string | null;
  engine: string;
  number: string;
  kind: TickKind;
  ids: string[];
};
/** `listed`: a list had it. Until then an older list can still arrive. */
type Seen = { number: string; listed: boolean; tells: boolean };

const NOT_STOPPED = "Could not stop the removal.";
const NOT_CLOSED = "Could not close the result.";

/** Why `verb` was not done, or "". */
async function asked(
  verb: "engine.removal.cancel" | "engine.removal.close",
  { daemon, engine, number }: Numbered,
  failed: string,
): Promise<string> {
  try {
    const reply = await window.WBDaemon.observe(verb, { daemon, engine, number });
    return WBFail.isError(reply) ? WBFail.failed(reply, failed) : "";
  } catch {
    return failed;
  }
}

function isOver({ number, listed }: Seen, { row: { removing, removed } }: Here): boolean {
  return removing?.number !== number && (listed || removed?.number === number);
}

export function wbContainersRemoving() {
  // The removals that run, by engine.
  const seen = new Map<string, Seen>();
  return component([], {
    daemons: [] as DaemonContainers[],

    begun({ daemon, engine, number }: Pick<Begun, "daemon" | "engine" | "number">) {
      seen.set(engineKey({ daemon, engine }), { number, listed: false, tells: true });
    },
    listed(this: AlpineMagics & Listing, { daemons }: { daemons: DaemonContainers[] }) {
      this.daemons = daemons;
      for (const one of enginesOf(daemons, [])) this.look(one);
    },
    look(this: AlpineMagics, one: Here) {
      const key = engineKey(one);
      const { removing } = one.row;
      const last = seen.get(key);
      if (last !== undefined && isOver(last, one)) {
        seen.delete(key);
        const text = last.tells ? endedText(one.row, last.number) : "";
        if (text !== "") this.$store.modals.toast(text);
        // The numbers of the header and the lists of the objects are read again.
        sendWindow(window, "workbench:containers-operated");
      }
      if (removing === undefined) return;
      // The page that asked for another removal waits for its answer and tells the end.
      const { target } = removing;
      const tells = one.row.removes?.includes(target) === true;
      seen.set(key, { number: removing.number, listed: true, tells });
    },
    here(this: AlpineMagics & Listing) {
      return enginesOf(this.daemons, this.$store.projects.fleetGroups());
    },
    place(this: AlpineMagics & Listing, one: Here) {
      const { group } = one;
      const isOne = this.daemons.length < 2 || group === null;
      const host = isOne ? "" : hostName(this.$store.projects, group, "");
      return [host, engineName(one)].filter(Boolean).join(" · ");
    },
    running(this: AlpineMagics & Listing): RunningLine[] {
      return runningLines(this.here(), (one) => this.place(one));
    },
    left(this: AlpineMagics & Listing): LeftLine[] {
      return leftLines(this.here(), (one) => this.place(one));
    },
    async cancel(this: AlpineMagics, line: RunningLine) {
      const cause = await asked("engine.removal.cancel", line, NOT_STOPPED);
      if (cause !== "") this.$store.modals.toast(cause);
    },
    show(this: AlpineMagics & { $el: HTMLElement }, line: LeftLine) {
      // Not every browser gives a button the focus at a click, and the dialog gives it back.
      this.$el.focus();
      sendWindow(window, "workbench:containers-removal-show", line);
    },
    async close(this: AlpineMagics, line: LeftLine) {
      const cause = await asked("engine.removal.close", line, NOT_CLOSED);
      if (cause !== "") this.$store.modals.toast(cause);
    },
  });
}

type Listing = {
  daemons: DaemonContainers[];
  look(one: Here): void;
  here(): Here[];
  place(one: Here): string;
};
