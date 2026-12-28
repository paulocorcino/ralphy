/* The tokens a run has spent so far, read from its snapshot's finished phases. */

import { count } from "./wb-number.ts";
import type { RunTokens } from "./wb-runs.ts";

/** "1,500 tokens", or "" while no phase has finished. */
export function tokensLabel(phases: readonly RunTokens[]): string {
  const total = phases.reduce(
    (sum, p) => sum + p.input + p.output + p.cache_read + p.cache_write,
    0,
  );
  return total > 0 ? `${count(total)} tokens` : "";
}
