/* ---------------------------------------------------------------------------
   Settings → Automatic sleep → Idle agents now: the operator reads the list of
   this daemon's idle agent consoles and puts them all to sleep, also while the
   automatic sleep is off (ADR-0083 amendment 2026-12-23 (3)).

   The daemon says which console is idle. The page sends back the ids it
   showed, and the daemon keeps a console that is in use again.

   `main.ts` registers the row as `wbIdleAgents` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { timeText } from "./wb-automatic-sleep.ts";
import type { ConfirmOptions } from "./wb-console-title.ts";

/** The idle consoles, and how many others something keeps awake. */
export type IdleAgents = {
  /** The daemon's time of the list; a console used after it is not ended. */
  listed_at: number;
  idle: { id: number; name: string; idle_minutes: number }[];
  awake: number;
};

const agents = (n: number) => (n === 1 ? "1 agent" : `${n} agents`);

function rowText({ name, idle_minutes: minutes }: IdleAgents["idle"][number]) {
  return minutes < 1 ? `${name} · idle under 1 min` : `${name} · idle ${timeText(minutes)}`;
}

function awakeText(n: number) {
  return `${n} more ${n === 1 ? "stays" : "stay"} awake.`;
}

/** The question of the button: each console by its name, the longest idle first. */
export function idleQuestion(now: Pick<IdleAgents, "idle" | "awake">): ConfirmOptions {
  const rows = now.idle
    .toSorted((a, b) => b.idle_minutes - a.idle_minutes)
    .map((row) => rowText(row));
  if (now.awake > 0) rows.push("", awakeText(now.awake));
  return {
    title: `Put ${agents(now.idle.length)} to sleep?`,
    message: rows.join("\n"),
    confirmLabel: "Sleep",
  };
}

async function readIdle(): Promise<IdleAgents> {
  const res = await apiFetch("GET /api/sessions/idle");
  if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
  return res.json();
}

async function sleepAll({ idle, listed_at }: IdleAgents) {
  const res = await apiFetch("POST /api/sessions/idle/deactivate", {
    body: JSON.stringify({ ids: idle.map((row) => row.id), listed_at }),
    headers: { "content-type": "application/json" },
  });
  if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
  return res.json();
}

function cause(e: unknown) {
  return e instanceof Error ? e.message : String(e);
}

export function idleAgents() {
  return component([], {
    // How many agents are idle, or -1 before the first answer.
    count: -1,
    busy: false,
    note: "",
    init() {
      void this.load();
    },
    /** The result of the last act, or how many agents are idle. */
    line() {
      if (this.note !== "" || this.count < 0) return this.note;
      return `${agents(this.count)} ${this.count === 1 ? "is" : "are"} idle.`;
    },
    async load() {
      try {
        this.count = (await readIdle()).idle.length;
      } catch (e) {
        this.note = `Could not read the idle agents: ${cause(e)}.`;
      }
    },
    async sleep() {
      this.busy = true;
      this.note = "";
      try {
        await this.askAndSleep();
      } catch (e) {
        this.note = `Could not put the idle agents to sleep: ${cause(e)}.`;
      } finally {
        this.busy = false;
      }
    },
    async askAndSleep() {
      const now = await readIdle();
      this.count = now.idle.length;
      if (now.idle.length === 0) {
        this.note = "No agent is idle now.";
        return;
      }
      if (!(await this.$store.modals.askConfirm(idleQuestion(now)))) return;
      const done = await sleepAll(now);
      const slept = `${agents(done.deactivated)} went to sleep.`;
      await this.load();
      // After the new count: what ended is told also when that count fails.
      this.note = done.stayed > 0 ? `${slept} ${awakeText(done.stayed)}` : slept;
    },
  });
}
