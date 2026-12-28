/* ---------------------------------------------------------------------------
   Settings → Sleep and start: whether this daemon starts again the agent
   consoles that were active when it stopped (ADR-0083 amendment 2026-12-28).

   `main.ts` registers the row as `wbAutomaticStart` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { askSetting, reason } from "./wb-automatic-sleep.ts";

export function automaticStart() {
  return component([], {
    loaded: false,
    on: true,
    busy: false,
    note: "",
    init() {
      void this.load();
    },
    async load() {
      try {
        this.on = (await askSetting("consoles.automatic-start.status", {})).on !== false;
        this.loaded = true;
      } catch (e) {
        this.note = `Could not read the automatic start setting: ${reason(e)}`;
      }
    },
    async turn(box: HTMLInputElement) {
      this.busy = true;
      this.note = "";
      try {
        this.on = (await askSetting("consoles.automatic-start", { on: box.checked })).on !== false;
      } catch (e) {
        this.note = `Could not change the automatic start: ${reason(e)}`;
      } finally {
        box.checked = this.on;
        this.busy = false;
      }
    },
  });
}
