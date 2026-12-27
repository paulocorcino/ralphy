/* ---------------------------------------------------------------------------
   Settings → Containers: the switch that turns the containers view of this
   daemon off and on (ADR-0105 D22).

   The daemon keeps the setting. The page reads it with
   `GET /api/containers?local=1&only=state`, which calls no engine, each time
   the section opens, and sends `containers.enable`; what the daemon answers is
   what the switch shows.

   `main.ts` registers it as `wbContainersSetting` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch, commandReply } from "./wb-api.ts";
import { allOff } from "./wb-containers-view.ts";
import { sendWindow } from "./wb-events.ts";

const REFUSED = "Could not change the containers setting.";

export function containersSetting() {
  return component([], {
    loaded: false,
    enabled: true,
    busy: false,
    error: "",
    note: "",
    init() {
      void this.load();
    },
    async load() {
      this.error = "";
      try {
        const query = { local: 1, only: "state" };
        const res = await apiFetch("GET /api/containers?local", { query });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        this.shown(!allOff((await res.json()).daemons));
        this.loaded = true;
      } catch (e) {
        this.loaded = false;
        const why = e instanceof Error ? e.message : String(e);
        this.error = `Could not read the containers setting: ${why}.`;
      }
    },
    // The state the daemon answered; the rail and the tab hear it.
    shown(on: boolean) {
      this.enabled = on;
      sendWindow(window, "workbench:containers-state", { on });
    },
    // One request at a time. A refused change puts the checkbox back.
    async turn(input: EventTarget | null) {
      if (!(input instanceof Object && "checked" in input)) return;
      const on = input.checked === true;
      this.busy = true;
      this.note = "";
      try {
        const res = await apiFetch("POST /api/command", {
          body: JSON.stringify({ id: 1, verb: "containers.enable", payload: { enabled: on } }),
          headers: { "content-type": "application/json" },
          what: "containers.enable",
        });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const reply = await commandReply<"containers.enable">(res);
        if (reply.status === "ok") this.shown(reply.enabled ?? on);
        else this.note = reply.message ?? REFUSED;
      } catch (e) {
        const why = e instanceof Error ? e.message : String(e);
        this.note = `Could not change the containers setting: ${why}.`;
      } finally {
        input.checked = this.enabled;
        this.busy = false;
      }
    },
  });
}
