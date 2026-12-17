// The four steps of the setup page, in their order (ADR-0102 D7).
import type { SetupState } from "./wb-api.ts";

/** The names of the steps, in their order. */
export const STEP_NAMES = ["Name", "Security", "Project", "First agent"];

/** The step names of the daemon's setup state, in the same order. */
export const STEP_KEYS = ["name", "security", "project", "agent"] as const;

/** The first step the operator has not done or skipped, from 1. */
export function firstOpenStep(state: SetupState) {
  const i = STEP_KEYS.findIndex((key) => state.steps[key] === "open");
  return i < 0 ? STEP_KEYS.length : i + 1;
}
