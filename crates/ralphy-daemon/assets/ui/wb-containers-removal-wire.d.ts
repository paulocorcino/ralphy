/* The plan of a removal and the replies of the verbs that remove (ADR-0105 D10, D16). */

import type { ReadFailure } from "./wb-containers-wire.d.ts";

export type RemovalKind = "container" | "network" | "volume" | "image";

/** Why an item is not offered, or was kept. */
export type KeptWhy =
  | "used-by"
  | "built-on"
  | "needed-by"
  | "pod-infra"
  | "built-in"
  | "goes-with-container"
  | "goes-with-image"
  | "volumes-unknown"
  | "odd-name"
  | "other-names"
  | "not-confirmed"
  | "not-part"
  | "changed"
  | "refused"
  | "not-read"
  | "history-not-read"
  | "no-program"
  | "no-time"
  | "stopping"
  | "cancelled";

export type RemovalItem = {
  kind: RemovalKind;
  id: string;
  name: string;
  /** In bytes; only of an image. */
  size?: number;
  offered: boolean;
  selected: boolean;
  why?: KeptWhy;
  /** The names of what `why` speaks of. */
  used_by?: string[];
  /** When the engine made a volume, in its own words. The verb gets it back. */
  created?: string;
  /** Every tag that goes with an image. The verb gets them back. */
  tags?: string[];
  /** The ID of the item that takes this one with it: it must be confirmed too. */
  goes_with?: string;
};

/** The reply of `GET /api/containers/removal`. */
export type RemovalPlanReply = { daemon: string | null; engine: string; id: string } & (
  | {
      state: "ready";
      items: RemovalItem[];
      /** The containers of the project name more than one folder. */
      several_folders?: boolean;
    }
  | { state: "no-container" | "no-object" | "no-engine" | "off" }
  | { state: "not-read"; failure: ReadFailure }
);

export type ReportedItem = { kind: RemovalKind; id: string };

/** An item with the name that the engine gave it, once the daemon read it. */
export type NamedItem = ReportedItem & { name?: string };

/** What a removal is of. */
export type RemovedKind = "container" | "containers" | "project" | "image" | "volumes" | "networks";

/** The removal that runs on an engine. */
export type EngineRemoving = {
  number: string;
  target: RemovedKind;
  /** The name of a project. */
  name?: string;
  items: NamedItem[];
  /** Those whose turn did not end yet. */
  left: NamedItem[];
  /** The operator stopped it: what has begun goes to its end. */
  cancelled: boolean;
};

/** What the last removal that the daemon ran by itself left. */
export type EngineRemoved = { number: string; target: RemovedKind; items: NamedItem[] } & Required<
  Pick<RemovalReply, "removed" | "kept" | "unknown">
> &
  Pick<RemovalReply, "gone_too" | "alike_unchecked">;

/** An item that is not known to be gone. */
export type LeftItem = ReportedItem & {
  /** The removal stopped this container. */
  stopped?: boolean;
  /** The tags of the image that are gone. */
  tags_gone?: string[];
};

export type KeptItem = LeftItem & {
  why: KeptWhy;
  used_by?: string[];
  engine_text?: string;
};

/** The reply of the verbs that remove. Nothing is known about the items of `unknown`. */
export type RemovalReply = DaemonReply & {
  removed?: ReportedItem[];
  kept?: KeptItem[];
  unknown?: LeftItem[];
  /** The volumes that were gone too after the removal of one whose name starts theirs. */
  gone_too?: string[];
  /** The volumes of `gone_too` could not be looked for, so one may be gone. */
  alike_unchecked?: boolean;
  engine_text?: string;
  /** The container that could not be read, so that nothing was removed. */
  container?: string;
};

/** The reply of a verb whose removal the daemon runs: its number, when it began. */
export type RemovalStarted = RemovalReply & { started?: string };
