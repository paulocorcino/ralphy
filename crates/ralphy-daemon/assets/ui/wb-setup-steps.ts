// The four steps of the setup page, in their order (ADR-0102 D7), and the avatars of step 1.
import type { SetupState } from "./wb-api.ts";

/** The daemon's `identity::AVATARS`, in its order: the form posts the index. */
export const SETUP_AVATARS = [
  "🐙",
  "🐺",
  "🦊",
  "🦉",
  "🦅",
  "🐝",
  "🦫",
  "🦈",
  "🐢",
  "🐉",
  "🦂",
  "🦭",
];

/** The names of the steps, in their order. */
export const STEP_NAMES = ["Name", "Security", "Project", "First agent"];

/** The step names of the daemon's setup state, in the same order. */
export const STEP_KEYS = ["name", "security", "project", "agent"] as const;

/** The first step the operator has not done or skipped, from 1. */
export function firstOpenStep(state: SetupState, gate: boolean) {
  const i = STEP_KEYS.findIndex((key) => state.steps[key] === "open");
  const step = i < 0 ? STEP_KEYS.length : i + 1;
  return gate ? Math.min(step, 2) : step;
}

/** Whether Back shows on step `step`. On the setup gate step 2 ends with a
 * login, so step 3 does not go back to it. */
export function backShown(step: number, gate: boolean, ended: boolean) {
  if (ended || step <= 1 || step > STEP_NAMES.length) return false;
  return !(gate && step === 3);
}
