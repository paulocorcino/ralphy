/* ---------------------------------------------------------------------------
   wb-api-repos.ts — the rows of the repo routes that the page reads: `/api/repos` and
   `/api/fleet`. `wb-api.ts` re-exports each type, so a caller imports it from there.
   --------------------------------------------------------------------------- */
import type { FleetPeer, FleetThis } from "./wb-fleet.ts";

/** What HEAD points at (`ralphy_git_read::Head`). */
export type Head = { kind: "branch"; name: string } | { kind: "detached"; sha: string };

/** A repo of `/api/repos` (`RepoView` in `routes/api_read.rs`). */
export type RepoRow = {
  /** The repo id: the key of the entry, which never changes. */
  id: string;
  name: string;
  /** The project identity: `owner/repo`, or the id when the entry has none. */
  project: string;
  path: string;
  reachable: boolean;
  /** Set only on a branch; `head` tells a detached HEAD from no answer. */
  branch: string | null;
  head: Head | null;
  dirty: boolean;
  remote: string | null;
  /** The absolute native root. */
  root: string | null;
  /** When the served facts were read, RFC 3339 UTC. */
  read_at?: string | null;
  /** `false` when the row holds the last facts of a slow repo; absent means current. */
  current?: boolean;
};

/** A repo of `/api/fleet`: the local ones (`local`) and each peer's
 * (`FederatedRepo` in `fleet.rs`). */
export type FleetRepoRow = {
  key: string;
  daemon_id: string;
  daemon_name: string;
  environment: string;
  os: string;
  peer_state: string;
  /** The repo id on its daemon. */
  id: string;
  name: string;
  /** The project identity: `owner/repo`, or the id when the entry has none. */
  project: string;
  path: string;
  reachable: boolean;
  branch: string | null;
  /** `null` on a local row: `/api/repos` reads it. */
  dirty: boolean | null;
  remote: string | null;
  /** The peer's absolute native root; `null` on a local row, and on a peer
   * that predates the field. */
  root?: string | null;
  local: boolean;
};

/** The reply of `/api/fleet`. */
/** `this` is absent from a daemon older than the field. */
export type FleetReply = { peers: FleetPeer[]; repos: FleetRepoRow[]; this?: FleetThis };
