/* ---------------------------------------------------------------------------
   The reads of the Alpine store `projects` (wb-projects-store.ts): the
   project list with its fleet, the live sessions and the agent roster.

   Each read takes the store as `store`, and calls only its own methods, so
   the store stays the one writer of its fields.
   --------------------------------------------------------------------------- */
import { WBAgents } from "./wb-agents.ts";
import { apiFetch } from "./wb-api.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import { readRepos, readSessions } from "./wb-read-share.ts";
import { firstListWait, localRowsGate } from "./wb-projects-fleet.ts";
import type { LocalRowsIn } from "./wb-projects-fleet.ts";
import { localRows, openAfterRead, projectLive } from "./wb-projects-live.ts";
import { daemonOfRef, foldPeerReads, keepUnheard, unheardPeers } from "./wb-peer-unanswered.ts";
import type { PeerReads } from "./wb-peer-unanswered.ts";
import type { Project } from "./wb-project.ts";
import type { ReadState, RosterRow } from "./wb-shell-types.d.ts";

/** What the reads of the store `projects` read, write or call on it. */
export type ReadsStore = {
  openSlug: string | null;
  projects: Project[];
  _fleetRows: Project[];
  roster: RosterRow[];
  agents: ReturnType<typeof WBAgents.runRows>;
  _agentsSeq: number;
  _liveSeq: number;
  listReady: boolean;
  reposLoading: boolean;
  reposError: string;
  reposRead: ReadState;
  sessionsRead: ReadState;
  liveSessions: HostedSession[];
  fleetPeers: { daemon_id: string }[];
  /** The peers the last session list did not hear from. */
  silentPeers: string[];
  peerReads: PeerReads;
  setProjects(list: Project[]): void;
  followOpen(slug: string | null): void;
  shareProjectNames(): void;
  loadFleet(rowsIn: LocalRowsIn): Promise<void>;
  refreshLive(): Promise<void>;
  reposFailed(reason: string): void;
  sessionsFailed(reason: string): void;
};

// The daemon's adapter roster (#304). A failed fetch leaves the roster
// EMPTY rather than showing adapters this daemon may not have.
export async function loadAgents(store: ReadsStore, asked: string | null | undefined) {
  const repo = asked === undefined ? store.openSlug : asked;
  const seq = ++store._agentsSeq;
  try {
    const r = await apiFetch("GET /api/agents", {
      query: repo != null && repo !== "" ? { repo } : {},
    });
    if (!r.ok) throw new Error(`/api/agents ${r.status}`);
    const state = WBAgents.rosterState(await r.json(), repo);
    if (seq !== store._agentsSeq) return;
    store.roster = state.roster;
    store.agents = state.agents;
  } catch {
    if (seq !== store._agentsSeq) return;
    const state = WBAgents.rosterState([], repo);
    store.roster = state.roster;
    store.agents = state.agents;
  }
}

// Hydrate the accordion from the daemon's repo registry. `git: false`
// skips the change set and the branch: a peer tick or a project-list push
// says nothing about them (fact index: their own push, and a periodic
// read only while the Changes panel is open).
export async function loadRepos(store: ReadsStore, git: boolean) {
  store.reposLoading = true;
  const reply = readRepos();
  // The fleet probes the peers while this daemon reads its repos.
  const fleetGate = localRowsGate();
  const fleetDone = store.loadFleet(fleetGate.rowsIn);
  try {
    const r = await reply;
    if (r.ok) {
      const repos = await r.json();
      const local = localRows(repos, store.projects);
      store.setProjects(local.concat(store._fleetRows));
      store.followOpen(openAfterRead(store.openSlug, repos));
      store.shareProjectNames();
      store.reposError = "";
      store.reposRead = WBFail.readFold(store.reposRead, { ok: true, value: true, at: Date.now() });
      // The first list shows its local rows, its peers and its names at
      // once. A later read keeps the list shown and does not wait for a
      // down peer's timeout.
      fleetGate.settle(true);
      if (!store.listReady) await firstListWait(fleetDone);
    } else {
      store.reposFailed(`the daemon answered ${r.status}`);
    }
  } catch {
    store.reposFailed("the daemon did not answer");
  } finally {
    fleetGate.settle(false);
    store.reposLoading = false;
    store.listReady = true;
    // The sessions are read with the projects, whatever the projects read
    // answered: the live dots and the console menu come from them.
    void store.refreshLive();
    // The sidebar refresh button is the Changes count's manual reload (#307).
    if (git && store.openSlug !== null) {
      sendWindow(window, "workbench:changes-read", { ref: store.openSlug });
    }
  }
}

// A failed `/api/repos` (ADR-0070 D3). After a good read the list stays,
// marked not current. Before one, the list is empty and says why.
export function reposFailed(store: ReadsStore, reason: string) {
  store.reposRead = WBFail.readFold(store.reposRead, { ok: false, reason, at: Date.now() });
  store.reposError = WBFail.notCurrent(store.reposRead, WBFail.clock);
  if (!store.reposRead.goodAt) store.setProjects([]);
}

// Each project's `live` dot from `/api/sessions` (#204). Never overrides
// `offline`; a transport throw leaves the states untouched.
export async function refreshLive(store: ReadsStore) {
  // Reads close together can answer out of order: the newest owns the list.
  const seq = ++store._liveSeq;
  try {
    const r = await readSessions();
    if (seq !== store._liveSeq) return;
    if (!r.ok) {
      store.sessionsFailed(`the daemon answered ${r.status}`);
      return;
    }
    const sessions = await r.json();
    if (seq !== store._liveSeq) return;
    store.sessionsRead = WBFail.readFold(store.sessionsRead, {
      ok: true,
      value: true,
      at: Date.now(),
    });
    // The console menu's fold reads this (#304).
    // A peer named as not answered keeps its last consoles and its dots.
    const unheard = unheardPeers(r);
    const shown = keepUnheard(sessions, store.liveSessions, unheard, (s) => daemonOfRef(s.repo));
    const peers = store.fleetPeers.map((p) => p.daemon_id);
    for (const s of sessions) peers.push(daemonOfRef(s.repo));
    store.peerReads = foldPeerReads(store.peerReads, peers, unheard, Date.now());
    store.silentPeers = [...unheard];
    store.liveSessions = shown;
    // The console windows read their own row off the same poll (ADR-0059).
    window.WBConsole.ingestSessions(shown);
    projectLive(
      store.projects.filter((p) => !unheard.has(p.daemon ?? "")),
      shown,
    );
    store.shareProjectNames();
  } catch {
    if (seq === store._liveSeq) store.sessionsFailed("the daemon did not answer");
  }
}

// A failed `/api/sessions` keeps the last list and the live dots, marked
// not current in the console menu (ADR-0070 D3).
export function sessionsFailed(store: ReadsStore, reason: string) {
  store.sessionsRead = WBFail.readFold(store.sessionsRead, { ok: false, reason, at: Date.now() });
}
