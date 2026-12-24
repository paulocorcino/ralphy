/* ---------------------------------------------------------------------------
   Settings → Automatic sleep: this daemon puts an idle agent console to sleep
   (ADR-0083 amendment 2026-12-23 (2)), and the words the menu and the veil of
   a console use for it.

   The daemon keeps the setting. The page reads it each time the section
   opens, and a control shows what the daemon answered, also after a refusal.

   `main.ts` registers the section as `wbAutomaticSleep` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch, commandReply } from "./wb-api.ts";

const STAYS_AWAKE: Record<IdleBlocker, string> = {
  always_on: "Always on is on",
  conversation_ends: "its conversation cannot continue",
  working: "the agent works",
  waiting: "it waits for your answer",
  unknown_state: "the state of the agent is not known",
  work_processes: "a process of it runs",
  scheduled_tasks: "it has a scheduled task",
  open_request: "it has a notice you did not open",
  unsent_text: "it has text you did not send",
};

/** `minutes` in words: "45 min", "2 h", "2 h 30 min". */
export function timeText(minutes: number): string {
  if (minutes < 120) return `${minutes} min`;
  const rest = minutes % 60;
  const hours = `${Math.floor(minutes / 60)} h`;
  return rest === 0 ? hours : `${hours} ${rest} min`;
}

/** What the daemon does by itself with a console that runs; `now` is in
 * milliseconds. "" when it does nothing. */
export function automaticSleepText(plan: AutomaticSleep | undefined, now: number): string {
  if (plan === undefined) return "";
  if ("held" in plan) return `Stays awake: ${STAYS_AWAKE[plan.held]}`;
  const minutes = Math.max(1, Math.ceil((plan.at - now / 1000) / 60));
  return `Sleeps by itself in ${timeText(minutes)}`;
}

type Change = { on: boolean; minutes?: number };

async function command(
  verb: "consoles.automatic-sleep" | "consoles.automatic-sleep.status",
  payload: Partial<Change>,
) {
  const res = await apiFetch("POST /api/command", {
    body: JSON.stringify({ id: 1, verb, payload }),
    headers: { "content-type": "application/json" },
    what: verb,
  });
  if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
  const reply = await commandReply<typeof verb>(res);
  if (reply.status !== "ok") throw new Error(reply.message ?? "the daemon refused it");
  return { on: reply.on === true, minutes: reply.minutes ?? 60 };
}

// The cause `e` as the end of a sentence. A daemon message can end with a period.
function reason(e: unknown) {
  const text = e instanceof Error ? e.message : String(e);
  return text.replace(/\.?$/u, ".");
}

export function automaticSleep() {
  return component([], {
    loaded: false,
    on: false,
    minutes: 60,
    busy: false,
    note: "",
    init() {
      void this.load();
    },
    async load() {
      this.note = "";
      try {
        Object.assign(this, await command("consoles.automatic-sleep.status", {}));
        this.loaded = true;
      } catch (e) {
        this.loaded = false;
        this.note = `Could not read the automatic sleep setting: ${reason(e)}`;
      }
    },
    async turn(box: HTMLInputElement) {
      await this.save({ on: box.checked });
      box.checked = this.on;
    },
    async setMinutes(box: HTMLInputElement) {
      await this.save({ on: this.on, minutes: box.valueAsNumber });
      box.value = String(this.minutes);
    },
    async save(change: Change) {
      this.busy = true;
      this.note = "";
      try {
        Object.assign(this, await command("consoles.automatic-sleep", change));
      } catch (e) {
        this.note = `Could not change the automatic sleep: ${reason(e)}`;
      } finally {
        this.busy = false;
      }
    },
  });
}
