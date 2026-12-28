/* The plan of a removal and the replies of the verbs that remove (ADR-0105 D10, D16). */

import type { ReadFailure } from "./wb-containers-wire.d.ts";

export type RemovalKind = "container" | "network" | "volume" | "image";

/** Why an item is not offered, or was kept. */
export type KeptWhy =
  | "used-by"
  | "built-on"
  | "needed-by"
  | "pod-infra"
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
  | "no-program"
  | "no-time"
  | "stopping";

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
  /** Every tag that goes with an image. The verb gets them back. */
  tags?: string[];
  /** The ID of the item that takes this one with it: it must be confirmed too. */
  goes_with?: string;
};

/** The reply of `GET /api/containers/removal`. */
export type RemovalPlanReply = { daemon: string | null; engine: string; id: string } & (
  | { state: "ready"; items: RemovalItem[] }
  | { state: "no-container" | "no-object" | "no-engine" | "off" }
  | { state: "not-read"; failure: ReadFailure }
);

export type ReportedItem = { kind: RemovalKind; id: string };

export type KeptItem = ReportedItem & {
  why: KeptWhy;
  used_by?: string[];
  engine_text?: string;
  /** The removal stopped this container, and it is still there. */
  stopped?: boolean;
  /** The tags of the image that are gone. */
  tags_gone?: string[];
};

/** The reply of the verbs that remove. Nothing is known about the items of `unknown`. */
export type RemovalReply = DaemonReply & {
  removed?: ReportedItem[];
  kept?: KeptItem[];
  unknown?: ReportedItem[];
  engine_text?: string;
};
