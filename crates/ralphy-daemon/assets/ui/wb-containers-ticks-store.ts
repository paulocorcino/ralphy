/* ---------------------------------------------------------------------------
   Which rows of the Containers tab are ticked: the Alpine store `containerTicks`
   (ADR-0073 D6, ADR-0105 D16).

   The list that shows tells its rows with `offer`. A row that it does not show any more
   loses its tick, so nothing is done to a row that the operator cannot find. The bar
   (`wb-containers-several.ts`) acts on the ticked rows.

   `main.ts` registers it as `containerTicks`.
   --------------------------------------------------------------------------- */
import { between, FULL, MOST_TICKS } from "./wb-containers-ticks.ts";
import type { Tickable } from "./wb-containers-ticks.ts";

/** How long `again` waits for the rows of a removal to be back in the list. */
const AGAIN_MS = 15_000;

type Click = { shiftKey: boolean; currentTarget: EventTarget | null };
type Box = { checked: boolean; indeterminate: boolean };

const isSame = (a: string[], b: string[]) => a.length === b.length && a.every((k, n) => k === b[n]);

export function containerTicksStore() {
  return {
    /** The rows that can be ticked, in the order of the list. */
    shown: [] as Tickable[],
    keys: [] as string[],
    /** The row that was clicked last: a click with Shift ticks from there. */
    last: "",
    /** The rows to tick when the list has them again, until the time `until`. */
    wanted: [] as string[],
    until: 0,

    offer(shown: Tickable[]) {
      this.shown = shown;
      const here = new Set(shown.map(({ key }) => key));
      const wanted = Date.now() < this.until ? this.wanted : [];
      const back = wanted.filter((key) => here.has(key));
      const keys = [...new Set([...this.keys.filter((key) => here.has(key)), ...back])];
      this.wanted = wanted.filter((key) => !here.has(key));
      if (!isSame(keys, this.keys)) this.keys = keys.slice(0, MOST_TICKS);
    },
    /** Tick what a removal kept, as soon as the list has it again. */
    again(keys: string[]) {
      this.wanted = [...this.wanted, ...keys];
      this.until = Date.now() + AGAIN_MS;
      this.offer(this.shown);
    },
    ticked(): Tickable[] {
      return this.shown.filter(({ key }) => this.keys.includes(key));
    },
    isTicking() {
      return this.keys.length > 0;
    },
    none() {
      return this.keys.length === 0;
    },
    mode() {
      return this.isTicking() ? "ticking" : "";
    },
    isOn(key: string) {
      return this.keys.includes(key);
    },
    isFull() {
      return this.keys.length >= MOST_TICKS;
    },
    /** At the limit only a ticked row can be clicked. */
    isOff(key: string) {
      return this.isFull() && !this.isOn(key);
    },
    label: (name: string) => `Select ${name}`,
    title(key: string) {
      return this.isOff(key) ? FULL : "";
    },
    set(keys: string[], isOn: boolean) {
      const others = this.keys.filter((key) => !keys.includes(key));
      const before = isOn ? this.keys : others;
      const more = isOn ? keys.filter((key) => !this.isOn(key)) : [];
      this.keys = [...before, ...more].slice(0, MOST_TICKS);
    },
    press(key: string, event: Click) {
      const isOn = !this.isOn(key);
      const range = event.shiftKey ? between(this.shown, this.last, key) : [key];
      this.set(range, isOn);
      this.last = key;
    },
    ofGroup(keys: string[]): "none" | "some" | "all" {
      const count = keys.filter((key) => this.isOn(key)).length;
      if (count === 0) return "none";
      return count === keys.length ? "all" : "some";
    },
    isGroupOff(keys: string[]) {
      return this.isFull() && this.ofGroup(keys) === "none";
    },
    groupTitle(keys: string[]) {
      return this.isGroupOff(keys) ? FULL : "";
    },
    /** At the limit a group that is partly ticked can only lose its ticks. */
    pressGroup(keys: string[], box: Box) {
      this.set(keys, this.ofGroup(keys) !== "all" && !this.isFull());
      this.last = "";
      this.drawGroup(box, keys);
    },
    /** No attribute gives a checkbox its third state, and a click changes the first two. */
    drawGroup(box: Box, keys: string[]) {
      const state = this.ofGroup(keys);
      box.checked = state === "all";
      box.indeterminate = state === "some";
    },
    drop(keys: string[]) {
      this.set(keys, false);
    },
    clear() {
      this.keys = [];
      this.last = "";
      this.wanted = [];
    },
  };
}

export type ContainerTicksStore = ReturnType<typeof containerTicksStore>;
