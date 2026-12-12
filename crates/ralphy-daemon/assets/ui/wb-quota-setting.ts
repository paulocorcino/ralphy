/* ---------------------------------------------------------------------------
   Settings → Daemon: the switch that turns the plan quota of this daemon off
   and on (ADR-0098 D21).

   The daemon keeps the setting. The page reads it from `GET /api/quota?local=1`
   each time the section opens and sends `quota.enable`; what the daemon
   answers is what the switch shows.

   `main.ts` registers it as `wbQuotaSetting` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch, commandReply } from "./wb-api.ts";

const ON_TEXT = "This daemon reads the plan quota of its agents and the console menu shows it.";
const OFF_TEXT = "This daemon reads no plan quota and the console menu shows no ring.";

export function quotaSetting() {
  return component([], {
    loaded: false,
    enabled: true,
    busy: false,
    error: "",
    note: "",
    init() {
      void this.load();
    },
    stateLine() {
      return this.enabled ? ON_TEXT : OFF_TEXT;
    },
    buttonLabel() {
      return this.enabled ? "Turn off" : "Turn on";
    },
    async load() {
      this.error = "";
      try {
        const res = await apiFetch("GET /api/quota?local", { query: { local: 1 } });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        this.enabled = (await res.json()).enabled;
        this.loaded = true;
      } catch (e) {
        this.loaded = false;
        const why = e instanceof Error ? e.message : String(e);
        this.error = `Could not read the plan quota setting: ${why}.`;
      }
    },
    toggle() {
      return this.turn(!this.enabled);
    },
    // One request at a time; the daemon's answer replaces the shown state.
    async turn(on: boolean) {
      this.busy = true;
      this.note = "";
      try {
        const res = await apiFetch("POST /api/command", {
          body: JSON.stringify({ id: 1, verb: "quota.enable", payload: { enabled: on } }),
          headers: { "content-type": "application/json" },
          what: "quota.enable",
        });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const reply = await commandReply<"quota.enable">(res);
        if (reply.status !== "ok") {
          this.note = reply.message ?? "Could not change the plan quota setting.";
          return;
        }
        this.enabled = reply.enabled ?? on;
      } catch (e) {
        const why = e instanceof Error ? e.message : String(e);
        this.note = `Could not change the plan quota setting: ${why}.`;
      } finally {
        this.busy = false;
      }
    },
  });
}
