/* ---------------------------------------------------------------------------
   The rail button of the Containers tab (ADR-0105 D22; ADR-0073 D2). It asks
   for the tab, and learns from `workbench:containers-state`, which the tab and
   the switch send, that the view is off. It reads nothing itself.

   `main.ts` registers it as `wbContainersRail` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { sendWindow } from "./wb-events.ts";

export function containersRail() {
  return component([], {
    off: false,
    title() {
      return this.off ? "Containers: turned off in Settings" : "Containers";
    },
    take({ on }: { on: boolean }) {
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
