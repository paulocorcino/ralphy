/* The call that reads the values which the detail of a container marks (ADR-0105 D17).
   The values go to the caller and nowhere else. */
import type { RevealedValues } from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import { WBFail } from "./wb-fail.ts";

/** The values, or why they are not shown and what the engine said about it. */
export type Revealed = { values: RevealedValues | null; failure: string; engineText: string };

const FAILED = "Could not show the values.";
const IN_CLEAR = "The values are not shown over this connection.";

const refused = (failure: string, engineText = ""): Revealed => ({
  values: null,
  failure,
  engineText,
});

export async function revealValues({ daemon, engine, id }: Selection): Promise<Revealed> {
  try {
    const payload = { daemon, engine, id };
    const reply = await window.WBDaemon.observe("engine.container.reveal", payload);
    // The daemon's text for this code speaks of the vault.
    if (WBFail.codeOf(reply) === "vault-secret-in-clear") return refused(IN_CLEAR);
    if (WBFail.isError(reply) || reply.values === undefined) {
      return refused(WBFail.failed(reply, FAILED), reply.engine_text ?? "");
    }
    return { values: reply.values, failure: "", engineText: "" };
  } catch {
    return refused(WBFail.failed({ status: "error", reason: WBFail.transport }, FAILED));
  }
}
