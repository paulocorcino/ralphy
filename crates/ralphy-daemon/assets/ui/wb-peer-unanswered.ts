/* ---------------------------------------------------------------------------
   A peer that did not answer a joined read (`/api/sessions`,
   `/api/attention`): the daemon names it in `x-ralphy-unanswered`. Its part of
   the list is unknown, not empty (ADR-0070 D3), so the page keeps the last
   rows it had of that peer, and says when it last heard from it.
   --------------------------------------------------------------------------- */
import { textOr, WBFleet } from "./wb-fleet.ts";
import type { FleetPeer } from "./wb-fleet.ts";
import { WBSessionRoute } from "./wb-session-route.ts";

/** The time (ms) of the last read that a peer answered, by daemon id. */
export type PeerReads = Record<string, number>;

/** No peer has answered yet. */
export function noPeerReads(): PeerReads {
  return {};
}

/** The daemon ids that the reply names as not answered. */
export function unheardPeers(reply: { headers?: Headers }) {
  const route = WBSessionRoute;
  return route.unanswered(reply.headers?.get(route.UNANSWERED_HEADER));
}

/** The daemon id at the head of a peer's ref or request id, "" for a local one. */
export function daemonOfRef(ref: string | undefined) {
  return WBFleet.refDaemon(ref);
}

/** The reads after one read at `at`: each peer in `peers` that is not in
 * `unheard` answered it. A peer in `unheard` keeps the time it had. */
export function foldPeerReads(
  before: PeerReads,
  peers: Iterable<string>,
  unheard: ReadonlySet<string>,
  at: number,
): PeerReads {
  const next = { ...before };
  for (const id of peers) if (id !== "" && !unheard.has(id)) next[id] = at;
  return next;
}

/** The rows of `fresh`, and the rows of `before` that belong to a peer in
 * `unheard`: that peer's part of this read is unknown, so its last rows stay. */
export function keepUnheard<T>(
  fresh: T[],
  before: readonly T[],
  unheard: ReadonlySet<string>,
  daemonOf: (row: T) => string,
): T[] {
  if (unheard.size === 0) return fresh;
  return fresh.concat(before.filter((row) => unheard.has(daemonOf(row))));
}

/** The line of one silent peer, keyed by its daemon id. */
export type SilentLine = { id: string; text: string };

/** One line per silent peer: its name, what is unknown, and the time of its
 * last good read when the page has one. */
export function silentPeerLines(
  heard: { silent: readonly string[]; peers: readonly FleetPeer[]; reads: PeerReads },
  what: string,
  fmt: (ms: number) => string,
): SilentLine[] {
  const { peers, reads } = heard;
  return heard.silent.map((id) => {
    const peer = peers.find((p) => p.daemon_id === id);
    const name = peer ? textOr(peer.environment, textOr(peer.name, "A peer")) : "A peer";
    const at = reads[id] ?? 0;
    const when = at > 0 ? `shown as of ${fmt(at)}` : "not known yet";
    return { id, text: `${name} did not answer. Its ${what} are ${when}.` };
  });
}
