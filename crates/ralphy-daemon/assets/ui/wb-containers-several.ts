/* ---------------------------------------------------------------------------
   The bar of the Containers tab for the ticked rows (ADR-0105 D10, D16; ADR-0073 D2). It takes
   the place of the filters while a row is ticked.

   `wbContainersSeveral` is on `.containers-picked`. Start, Stop and Restart are one verb for
   each container, and this page sends them. A removal of several is one removal of the
   daemon: the bar opens its dialog (`wb-containers-removal.ts`) and ticks again what was kept.

   `main.ts` registers it as `wbContainersSeveral` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { operate, WORDS } from "./wb-containers-actions.ts";
import type { Operation } from "./wb-containers-actions.ts";
import { engineIn, engineKey, tickKey } from "./wb-containers-hosts.ts";
import type { TickKind } from "./wb-containers-hosts.ts";
import { some } from "./wb-containers-removal-view.ts";
import type { EngineRemoved } from "./wb-containers-removal-wire.d.ts";
import type { Begun } from "./wb-containers-removing.ts";
import { countText, refusalIn, removalOfTicks } from "./wb-containers-ticks.ts";
import type { Tickable } from "./wb-containers-ticks.ts";
import type { DaemonContainers } from "./wb-containers-wire.d.ts";
import { canFocus } from "./wb-dom-need.ts";
import { sendWindow } from "./wb-events.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";

/** How many containers one operation works on at the same time. */
const LANES = 4;
const ORDER: Operation[] = ["start", "stop", "restart"];

type Running = { operation: Operation; all: number; ended: number };
type Failure = { key: string; text: string; engineText: string };
const LEFT_OUT = { cause: "Left out: its tick or its state changed.", engineText: "" };

/** A removal of ticked rows, until its end. `keys`: the tick of each object, by its ID. */
type Waiting = Omit<Begun, "ids"> & { keys: Map<string, string> };

const KINDS: Record<TickKind, string> = {
  containers: "container",
  volumes: "volume",
  networks: "network",
};

/** The ticks of what `removed` kept, or none when the operator stopped the removal. */
function keptOf({ kept }: EngineRemoved, { kind, keys }: Waiting): string[] {
  if (kept.some(({ why }) => why === "cancelled")) return [];
  const own = kept.filter((item) => item.kind === KINDS[kind]);
  return own.flatMap(({ id }) => keys.get(id) ?? []);
}

export function wbContainersSeveral() {
  const waiting = new Map<string, Waiting>();
  return component([], {
    running: null as Running | null,
    failures: [] as Failure[],
    more: drawMoreDetail,

    count(this: AlpineMagics) {
      return countText(this.$store.containerTicks.ticked());
    },
    actions(this: AlpineMagics) {
      const ticked = this.$store.containerTicks.ticked();
      return ORDER.flatMap((operation) => {
        const { length } = ticked.filter(({ offers }) => offers.includes(operation));
        const { label, icon } = WORDS[operation];
        return length === 0 ? [] : [{ operation, icon, label: `${label} ${length}` }];
      });
    },
    isBusy() {
      return this.running !== null;
    },
    removeLabel(this: AlpineMagics) {
      return `Remove ${this.$store.containerTicks.keys.length}…`;
    },
    removeTitle(this: AlpineMagics) {
      return refusalIn(this.$store.containerTicks.ticked());
    },
    removeOff(this: AlpineMagics & { isBusy(): boolean; removeTitle(): string }) {
      return this.isBusy() || this.removeTitle() !== "";
    },
    remove(this: AlpineMagics & { removeOff(): boolean }, button: { focus(): void }) {
      const target = removalOfTicks(this.$store.containerTicks.ticked());
      if (target === null || this.removeOff()) return;
      // Not every browser gives a button the focus at a click, and the dialog gives it back.
      button.focus();
      sendWindow(window, "workbench:containers-remove", { target });
    },
    clear(this: AlpineMagics) {
      this.$store.containerTicks.clear();
      // The button that had the focus goes with the bar.
      void this.$nextTick(() => {
        const list = document.querySelector(".containers-lists .seg-btn.on");
        if (canFocus(list)) list.focus();
      });
    },
    progress() {
      if (this.running === null) return "";
      const { operation, all, ended } = this.running;
      return `${WORDS[operation].doing.slice(0, -1)} ${ended} of ${all}… Keep this page open.`;
    },
    closeFailures() {
      this.failures = [];
    },
    async act(this: AlpineMagics & Acting, operation: Operation) {
      if (this.running !== null) return;
      const ticked = this.$store.containerTicks.ticked();
      const own = ticked.filter(({ offers }) => offers.includes(operation));
      if (own.length === 0 || !(await this.agreed(operation, own))) return;
      this.failures = [];
      this.running = { operation, all: own.length, ended: 0 };
      const queue = [...own];
      const lane = async (): Promise<void> => {
        const next = queue.shift();
        if (next === undefined) return;
        await this.one(operation, next);
        await lane();
      };
      await Promise.all(Array.from({ length: LANES }, () => lane()));
      this.running = null;
      sendWindow(window, "workbench:containers-operated");
    },
    /** A start harms nothing, and one container is what the pane does with no question. */
    agreed(this: AlpineMagics, operation: Operation, own: Tickable[]): Promise<boolean> {
      if (operation === "start" || own.length === 1) return Promise.resolve(true);
      const { label } = WORDS[operation];
      const places = [...new Set(own.map(({ place }) => place))];
      return this.$store.modals.askConfirm({
        title: `${label} ${own.length} containers?`,
        message: `${some(own.map(({ name }) => name))}. Where: ${some(places)}.`,
        confirmLabel: `${label} ${own.length}`,
      });
    },
    /** What was not done keeps its tick, for another try. */
    async one(this: AlpineMagics & Acting, operation: Operation, own: Tickable) {
      const { key, name, daemon, engine, id } = own;
      const now = this.$store.containerTicks.ticked().find((one) => one.key === key);
      // The list or the operator changed after the question: this one is not meant any more.
      const isMeant = now?.offers.includes(operation) === true;
      const failure = isMeant ? await operate({ daemon, engine, id }, operation) : LEFT_OUT;
      if (this.running !== null) this.running.ended += 1;
      if (failure === null) {
        this.$store.containerTicks.drop([key]);
        return;
      }
      const { cause, engineText } = failure;
      this.failures = [...this.failures, { key, text: `${name}: ${cause}`, engineText }];
    },
    /** The daemon began a removal: the ticks of its rows go. */
    begun(this: AlpineMagics, { daemon, engine, number, kind, ids }: Begun) {
      const ticks = this.$store.containerTicks;
      const keys = new Map(
        ids
          .map((id): [string, string] => [id, tickKey(kind, daemon ?? "local", engine, id)])
          .filter(([, key]) => ticks.isOn(key)),
      );
      if (keys.size === 0) return;
      waiting.set(engineKey({ daemon, engine }), { daemon, engine, number, kind, keys });
      ticks.drop([...keys.values()]);
    },
    listed(this: AlpineMagics, { daemons }: { daemons: DaemonContainers[] }) {
      for (const [key, one] of waiting) {
        const removed = engineIn(daemons, one)?.removed;
        if (removed?.number !== one.number) continue;
        waiting.delete(key);
        const kept = keptOf(removed, one);
        // The bar takes the place of the search: not while the operator writes there.
        const isSearching = document.activeElement?.matches(".containers-search") === true;
        if (kept.length > 0 && !isSearching) this.$store.containerTicks.again(kept);
      }
    },
  });
}

type Acting = {
  running: Running | null;
  failures: Failure[];
  agreed(operation: Operation, own: Tickable[]): Promise<boolean>;
  one(operation: Operation, own: Tickable): Promise<void>;
};
