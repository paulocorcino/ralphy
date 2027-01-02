/* The verb that reads the sizes of the volumes of one engine (ADR-0105 D10, D21).
   `wbContainersObjects` calls it for the volumes that show. */
import type { DaemonContainers, VolumeSize } from "./wb-containers-wire.d.ts";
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

/** Where a measured size is kept: a volume can come back with the same name and other data. */
export const sizeKey = (
  daemon: string | null,
  engine: string,
  { name, created }: { name: string; created: number | null },
) => `${daemon ?? ""}/${engine}/${created ?? ""}/${name}`;

/** The sizes that one engine measured, also of a volume that the search hides. */
export function sizesByKey(
  daemons: DaemonContainers[],
  at: { daemon: string | null; engine: string },
  sizes: VolumeSize[],
): Record<string, number> {
  const rows = daemons.filter(({ daemon }) => daemon === at.daemon).flatMap((row) => row.engines);
  const volumes = rows.find(({ id }) => id === at.engine)?.volumes ?? [];
  const made = new Map(volumes.map(({ name, created }) => [name, created ?? null]));
  const keyed = sizes.map(({ name, size }): [string, number] => [
    sizeKey(at.daemon, at.engine, { name, created: made.get(name) ?? null }),
    size,
  ]);
  return Object.fromEntries(keyed);
}

/** The `sizeKey` of each volume that no container uses. */
export const unusedSizes = (daemons: DaemonContainers[]) =>
  daemons.flatMap(({ daemon, engines }) =>
    engines.flatMap(({ id, volumes }) =>
      (volumes ?? [])
        .filter((volume) => volume.containers.length === 0)
        .map((volume) => sizeKey(daemon, id ?? "", volume)),
    ),
  );
