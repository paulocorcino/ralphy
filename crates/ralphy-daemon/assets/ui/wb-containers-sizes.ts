/* The verb that reads the sizes of the volumes of one engine (ADR-0105 D10, D21).
   `wbContainersObjects` calls it for the volumes that show. */
import type { VolumeSize } from "./wb-containers-wire.d.ts";
import { WBFail } from "./wb-fail.ts";

const FAILED = "Could not read the sizes.";

/** Why the sizes of one engine were not read. */
export type SizeFailure = { key: string; cause: string; engineText: string };

/** `cause` is "" when the sizes were read. */
export type Sizes = { sizes: VolumeSize[]; cause: string; engineText: string };

export async function measureSizes(daemon: string | null, engine: string): Promise<Sizes> {
  try {
    const payload = daemon === null ? { engine } : { daemon, engine };
    const reply = await window.WBDaemon.observe("engine.volume.size", payload);
    if (!WBFail.isError(reply)) return { sizes: reply.sizes ?? [], cause: "", engineText: "" };
    const cause = WBFail.failed(reply, FAILED);
    return { sizes: [], cause, engineText: reply.engine_text ?? "" };
  } catch {
    const cause = WBFail.failed({ status: "error", reason: WBFail.transport }, FAILED);
    return { sizes: [], cause, engineText: "" };
  }
}
