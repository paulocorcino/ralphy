/* ---------------------------------------------------------------------------
   The rail button of the Containers tab (ADR-0105 D22; ADR-0073 D2). It asks
   for the tab. It reads the switch once when the page loads, with no engine
   call, and then hears `workbench:containers-state` from the tab and the
   setting.

   `main.ts` registers it as `wbContainersRail` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { allOff } from "./wb-containers-view.ts";
import { sendWindow } from "./wb-events.ts";
import { devWarn } from "./wb-log.ts";

export function containersRail() {
  return component([], {
    off: false,
    /** Whether an event said the state: the reply of the page load is then old. */
    heard: false,
    init() {
      void this.load();
    },
    async load() {
      try {
        const query = { local: 1, only: "state" };
        const res = await apiFetch("GET /api/containers?local", { query });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const { daemons } = await res.json();
        if (!this.heard) this.off = allOff(daemons);
      } catch (e) {
        devWarn("could not read the containers setting", e);
      }
    },
    title() {
      return this.off ? "Containers: turned off in Settings" : "Containers";
    },
    take({ on }: { on: boolean }) {
      this.heard = true;
      this.off = !on;
    },
    open() {
      sendWindow(window, "workbench:tab-open", {
        tab: {
          id: "containers",
          kind: "containers",
          title: "Containers",
          icon: "bi bi-box",
          closable: true,
        },
      });
    },
  });
}
