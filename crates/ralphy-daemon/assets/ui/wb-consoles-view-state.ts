/* ---------------------------------------------------------------------------
   The look of a Consoles view row (docs/design-system/consoles-view.md, A row):
   the spinner of a working agent, the haloed dot of a waiting one, the hollow
   dot of a console with no process. Pure: the component owns the clock.
   --------------------------------------------------------------------------- */
import { WBProject } from "./wb-project.ts";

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

/** The look of a running row from its agent state; today's dots for the rest. */
export function rowLook(state: string | null, plain: boolean, running: boolean): RowLook {
  if (!running) return { ...STILL, dot: "off" };
  if (plain) return { ...STILL, dot: "live" };
  return (state === null ? undefined : LOOKS[state]) ?? STILL;
}

/** The agent state and its `since` of the session bound to desk record `record`. */
export function agentOf(sessions: readonly HostedSession[] | null | undefined, record: string) {
  const block = (sessions ?? []).find((s) => s.record === record)?.agent_state;
  const background = block?.background ?? 0;
  return { state: WBProject.agentDotOf(block).state, since: block?.since ?? "", background };
}

/** The background count of a row: only a working agent with tasks shows one. */
export function countText(state: string | null, background: number) {
  return state === "working" && background > 0 ? String(background) : "";
}

export const SPIN_MS = 90;
export const AGE_MS = 1000;

/** The beat of the one clock, in ms: fast for a spinner, one second for the times, 0 for none. */
export function clockPeriod(rows: readonly { look: RowLook; since: string }[], reduced: boolean) {
  if (!reduced && rows.some((r) => r.look.spinner)) return SPIN_MS;
  return rows.some((r) => r.since !== "") ? AGE_MS : 0;
}
