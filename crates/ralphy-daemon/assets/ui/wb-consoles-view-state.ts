/* ---------------------------------------------------------------------------
   The look of a Consoles view row (docs/design-system/consoles-view.md, A row):
   the spinner of a working agent, the haloed dot of a waiting one, the hollow
   dot of an agent with no process. Pure: the component owns the clock.
   --------------------------------------------------------------------------- */
import { WBProject } from "./wb-project.ts";
import { resetText } from "./wb-quota.ts";

export const SPINNER_FRAMES = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/** The braille frame of clock beat `tick`. */
export function spinnerFrame(tick: number) {
  return SPINNER_FRAMES[Math.abs(Math.trunc(tick)) % SPINNER_FRAMES.length] ?? "";
}

export type RowLook = {
  /** The spinner shows in place of the dot. */
  spinner: boolean;
  /** The dot shows: no spinner stands in its place. */
  dotShown: boolean;
  /** The classes of the dot, after `dot`. */
  dot: string;
  /** The class the state adds to the row. */
  cls: string;
};

const STILL: RowLook = { spinner: false, dotShown: true, dot: "", cls: "" };
const LOOKS: Record<string, RowLook> = {
  working: { spinner: true, dotShown: false, dot: "live", cls: "" },
  waiting: { ...STILL, dot: "waiting halo", cls: "strong" },
  done: STILL,
  silent: { ...STILL, dot: "silent" },
};

/** The look of a row from its agent state. A plain console never shows a dot:
 * it has no state to tell, and its dimmed row says that it does not run. */
export function rowLook(state: string | null, plain: boolean, running: boolean): RowLook {
  if (plain) return { ...STILL, dotShown: false };
  if (!running) return { ...STILL, dot: "off" };
  return (state === null ? undefined : LOOKS[state]) ?? STILL;
}

/** The agent state, its `since`, its background tasks and its stop of the session bound to desk
 * record `record`. */
export function agentOf(sessions: readonly HostedSession[] | null | undefined, record: string) {
  const block = (sessions ?? []).find((s) => s.record === record)?.agent_state;
  const state = WBProject.agentDotOf(block).state;
  return { state, since: block?.since ?? "", tasks: tasksOf(state, block), stop: stopOf(block) };
}

/** Why the agent of a row stopped before its turn was finished; `kind` is "" when it did not. */
export type RowStop = { kind: "" | "limit" | "error"; resetsAt: string };

function stopOf(block: AgentStateBlock | undefined): RowStop {
  return { kind: block?.stopped ?? "", resetsAt: block?.resets_at ?? "" };
}

/** The clock of a usage limit shows until the limit resets, or until the next turn when no
 * reset is known. */
export function limitShown(stop: RowStop, now: number) {
  return stop.kind === "limit" && !(Date.parse(stop.resetsAt) <= now);
}

/** The tooltip of the state of a stopped row. */
export function stopTitle(stop: RowStop, now: number) {
  if (stop.kind === "") return "";
  if (stop.kind === "error") return "The last turn failed.";
  if (!limitShown(stop, now)) return "The usage limit was reset.";
  const reset = resetText(stop.resetsAt, now);
  return reset === "" ? "Usage limit reached." : `Usage limit reached. ${reset}.`;
}

/** The background tasks of a row: a chip per kind, its tooltip, and whether only they work. */
export type RowTasks = {
  shown: boolean;
  /** The number of subagents, "" when none. */
  agents: string;
  /** The number of shells, "" when none. */
  shells: string;
  title: string;
  /** The lead's turn ended: the spinner is fainter. */
  faint: boolean;
};

const NO_TASKS: RowTasks = { shown: false, agents: "", shells: "", title: "", faint: false };

function chipText(count: number) {
  return count > 0 ? String(count) : "";
}

/** The tasks a row shows: only a working agent shows them. */
export function tasksOf(state: string | null, block: AgentStateBlock | undefined): RowTasks {
  if (state !== "working" || block === undefined) return NO_TASKS;
  const faint = block.only_background === true;
  const total = block.background ?? 0;
  if (total <= 0) return { ...NO_TASKS, faint };
  const agents = Math.min(block.background_subagents ?? 0, total);
  const title = `Background tasks: ${block.detail ?? String(total)}`;
  return { shown: true, agents: chipText(agents), shells: chipText(total - agents), title, faint };
}

/** `look` with the faint spinner of a row where only the background tasks work. */
export function fainter(look: RowLook, faint: boolean): RowLook {
  return faint ? { ...look, cls: `${look.cls} background-only`.trim() } : look;
}

export const SPIN_MS = 90;
export const AGE_MS = 1000;

/** The beat of the one clock, in ms: fast for a spinner, one second for the times, 0 for none. */
export function clockPeriod(rows: readonly { look: RowLook; since: string }[], reduced: boolean) {
  if (!reduced && rows.some((r) => r.look.spinner)) return SPIN_MS;
  return rows.some((r) => r.since !== "") ? AGE_MS : 0;
}
