/* ---------------------------------------------------------------------------
   The open project and the list of projects: the Alpine store `projects`
   (ADR-0073 amendment of 2026-10-08, decision 3).

   The store is the one owner of this fact, and of the fleet, the agent
   roster and the live sessions (#621). Its fields change only through its
   own methods. `shell()` code reads `this.$store.projects`, the markup reads
   `$store.projects`, and code outside Alpine reads `Alpine.store("projects")`.

   It reads no `shell()` member and calls no component; it reads the store
   `connection`. Its `init()` reads the projects and the agents, hears
   `workbench:repos-reread` and `workbench:sessions-reread`, and starts the
   peer read. It tells the files that the fleet was read with
   `workbench:fleet-read`, and the consoles through `WBConsole`. The peer rows
   and the update of a peer are in wb-projects-fleet.ts.

   `main.ts` registers it as `projects`. `projectsStore` builds it without
   Alpine, so `node --test` can test it (ADR-0073 D3, D6).
   --------------------------------------------------------------------------- */
import type { WBAgents } from "./wb-agents.ts";
import { apiFetch } from "./wb-api.ts";
import { WBFail } from "./wb-fail.ts";
import { WBFleet } from "./wb-fleet.ts";
import type { FleetThis } from "./wb-fleet.ts";
import { projectReadNotices } from "./wb-projects-errors.ts";
import { WBProject } from "./wb-project.ts";
import { projectLive } from "./wb-projects-live.ts";
import { silentPeerLines } from "./wb-peer-unanswered.ts";
import type { PeerReads } from "./wb-peer-unanswered.ts";
import {
  loadAgents,
  loadRepos,
  refreshLive,
  reposFailed,
  sessionsFailed,
} from "./wb-projects-reads.ts";
import { sendWindow } from "./wb-events.ts";
import { readFleetAfter, updatePeer, wakeRefusal } from "./wb-projects-fleet.ts";
import type { LocalRowsIn } from "./wb-projects-fleet.ts";
import type { Messages } from "./wb-messages.ts";
import type { Project } from "./wb-project.ts";
import type { FleetPeer, Group, ReadState, RosterRow, Timer } from "./wb-shell-types.d.ts";

/** What `main.ts` gives the store. */
export type ProjectsStoreDeps = {
  /** The door for operator messages: a failed wake says why. */
  messages: Messages;
};

const fmtClock = (ms: number) => window.Alpine.store("connection").fmtClock(ms);

export function projectsStore(deps: ProjectsStoreDeps) {
  return {
    openSlug: null as string | null,
    projects: [] as Project[],
    // The open project's ref as the key of a per-project record. With no
    // project open the key is "null", which no project ref is, so a read
    // finds nothing.
    openKey() {
      return String(this.openSlug);
    },
    setOpen(slug: string | null) {
      this.openSlug = slug;
    },
    setProjects(list: Project[]) {
      this.projects = list;
      if ((this.sessionsRead?.goodAt ?? 0) > 0) projectLive(this.projects, this.liveSessions);
    },
    // The git fields of one row: the branch acts (and their revert) and the
    // sync read set them. It takes the row the caller found, not its ref: a
    // revert after a new repo read lands on the old row, not on the new one.
    setRowGit(
      p: Project,
      git: { branch?: string | undefined; branches?: string[] | undefined; head?: Project["head"] },
    ) {
      if (git.branches !== undefined) p.branches = git.branches;
      if (git.branch !== undefined) p.branch = git.branch;
      if (git.head !== undefined) p.head = git.head;
    },
    repoRef(p: Project) {
      return WBFleet.repoRef(p);
    },
    // The open project's row, for the panels that reuse a per-row control.
    openProject() {
      return this.projects.find((p) => this.repoRef(p) === this.openSlug) ?? null;
    },
    openProjectBranch() {
      const row = this.projects.find((p) => this.repoRef(p) === this.openSlug);
      return (row?.branch ?? "") || "current";
    },
    hasOpen() {
      return this.openProject() !== null;
    },
    // A read moved the open project: the panels drop the old key, as on a click.
    followOpen(slug: string | null) {
      const previous = this.openSlug;
      if (slug === previous) return;
      this.setOpen(slug);
      sendWindow(window, "workbench:project-changed", { slug, previous });
    },
    // The branch chip lives on the Files bar (#332), which only the OPEN
    // project renders.
    rowOpen(p: Project) {
      return this.openSlug === this.repoRef(p);
    },
    // What every surface OUTSIDE the sidebar prints for a repo ref. A peer ref
    // is `<daemon_id>/<owner>/<repo>`: the ULID is how the fleet ROUTES
    // (ADR-0052 §5), so the environment is printed in its place. The ref itself
    // is untouched on the wire, the desk and the tab ids. Row lookup by
    // `repoRef`, not slug: the same `owner/repo` on two daemons is two rows.
    projectLabel(ref: string | null | undefined) {
      if (ref == null || ref === "") return "";
      const row = this.projects.find((p) => this.repoRef(p) === ref);
      if (!row) return WBFleet.refLabel(ref);
      const name = WBProject.projectName(row);
      return (row.daemon ?? "") !== "" && row.env ? `${name} · ${row.env}` : name;
    },
    // The environment of a peer project, or "" for a project of this daemon.
    envOf(ref: string) {
      const row = this.projects.find((p) => this.repoRef(p) === ref);
      return row && (row.daemon ?? "") !== "" ? row.env : "";
    },
    // The tooltip twin of `projectLabel`: `owner/repo` or the full folder of
    // a remoteless repo, plus the environment of a peer.
    projectTitle(ref: string | null | undefined) {
      if (ref == null || ref === "") return "";
      const row = this.projects.find((p) => this.repoRef(p) === ref);
      if (!row) return WBFleet.refLabel(ref);
      const who = WBProject.projectTitle(row);
      return (row.daemon ?? "") !== "" && row.env ? `${who} · ${row.env}` : who;
    },

    // The adapter roster comes from `/api/agents`, never a list here (#304).
    agents: [] as ReturnType<typeof WBAgents.runRows>,
    roster: [] as RosterRow[],
    // A failed `/api/repos` (#202): a visible error. Cleared on login
    // (`clearReposError`), before the read again.
    reposError: "",
    // The read state of the shown facts this sidebar shows (ADR-0070 D3):
    // `WBFail.readFold` results, `null` before the first read.
    reposRead: null as ReadState,
    fleetRead: null as ReadState,
    fleetError: "",
    // The peers the daemon could not read: they list no project, so the
    // sidebar says so instead of showing an empty fleet (ADR-0070 D4).
    fleetRejectNote: "",
    sessionsRead: null as ReadState,
    liveSessions: [] as HostedSession[],
    // The peers the last session list did not hear from, and when each peer
    // last answered: their rows and consoles are unknown, not gone.
    silentPeers: [] as string[],
    peerReads: {} as PeerReads,
    // The peer rows of the last good `/api/fleet`, kept when a read fails.
    _fleetRows: [] as Project[],
    // The local fleet's peers (ADR-0052 §5, #349), from `/api/fleet`. Empty: a
    // fleet of one, or a daemon too old to serve the route.
    fleetPeers: [] as FleetPeer[],
    // This daemon as `/api/fleet` names it; null before a read or from an older daemon.
    fleetThis: null as FleetThis | null,
    // Peers with a wake in flight, keyed by daemon_id: a second click sends no
    // second nudge.
    waking: {} as Record<string, boolean>,
    // SSH hosts with an update in flight, keyed by daemon_id.
    updating: {} as Record<string, boolean>,
    // A repo refresh in flight. The list does not refresh by itself; the
    // button picks up a new repo or a branch/dirty change.
    reposLoading: false,
    // The first project read has ended: until then the sidebar shows that it
    // is loading, not a list that is still growing.
    listReady: false,
    listWaiting() {
      return !this.listReady;
    },
    // The count in the sidebar head, once the list shows.
    shownCount() {
      return this.listReady ? String(this.projects.length) : "";
    },

    // Alpine calls this once, when `main.ts` registers the store.
    init() {
      void this.loadRepos();
      void this.loadAgents();
      // A push, a reopened socket or the tab coming back (the store
      // `connection`) asks to read these facts again.
      window.addEventListener(
        "workbench:repos-reread",
        (e) => void this.loadRepos({ git: e.detail.git }),
      );
      window.addEventListener("workbench:sessions-reread", () => void this.refreshLive());
      // A peer pushes neither its reachability nor its sessions, so they are
      // read every 30 s while a peer is listed and the tab is visible
      // (ADR-0070 D2 event 6). `loadRepos` reads the fleet and the sessions.
      this._peerTick = setInterval(() => {
        this.peerTick();
      }, this.PEER_READ_MS);
    },

    // A peer reads no git fact: the change set and the branch have their own
    // triggers.
    peerTick() {
      if (!window.Alpine.store("connection").tabHidden() && this.fleetPeers.length > 0) {
        void this.loadRepos({ git: false });
      }
    },
    PEER_READ_MS: 30000,
    _peerTick: null as Timer,

    // The daemon's adapter roster (#304). A failed fetch leaves the roster
    // EMPTY rather than showing adapters this daemon may not have.
    _agentsSeq: 0,
    loadAgents(asked?: string | null) {
      return loadAgents(this, asked);
    },
    // The project list and its fleet (wb-projects-reads.ts).
    loadRepos({ git = true } = {}) {
      return loadRepos(this, git);
    },

    reposFailed(reason: string) {
      reposFailed(this, reason);
    },
    readNotices() {
      const heard = { silent: this.silentPeers, peers: this.fleetPeers, reads: this.peerReads };
      const silent = silentPeerLines(heard, "projects and consoles", fmtClock).map((l) => l.text);
      return projectReadNotices(this.reposRead, this.fleetRead, fmtClock).concat(silent);
    },

    // The fleet read is in wb-projects-fleet.ts.
    fleetRejectText(peers: FleetPeer[]) {
      const bad = peers.filter((p) => p.state === "malformed");
      if (bad.length === 0) return "";
      const what = bad.length === 1 ? "a peer" : `${bad.length} peers`;
      return `Could not read ${what}: ${bad.map((p) => p.diagnosis || p.name).join("; ")}`;
    },
    // With no `rowsIn`, the fleet is read alone, at once.
    async loadFleet(rowsIn: LocalRowsIn = Promise.resolve(true)) {
      await readFleetAfter(this, rowsIn);
    },
    _fleetSeq: 0,

    // One fleet read now, for a panel that saw a peer fail before the 30 s
    // read could. Calls close together share the read in flight: every
    // console of a peer that drops asks at the same moment.
    readFleetNow() {
      this._fleetNow ??= this.loadFleet().finally(() => {
        this._fleetNow = null;
      });
      return this._fleetNow;
    },
    _fleetNow: null as Promise<void> | null,

    // The fleet read that confirms a removed host waits up to 2 s for the
    // peer that is now down: until then its row would come back.
    hostRemoved(daemon: string) {
      this.fleetPeers = this.fleetPeers.filter((p) => p.daemon_id !== daemon);
      this._fleetRows = this._fleetRows.filter((r) => r.daemon !== daemon);
      this.setProjects(this.projects.filter((r) => r.daemon !== daemon));
    },

    // Wake a sleeping peer. The operator's action is the consent (ADR-0052 §4).
    // `/api/fleet/nudge` resolves when the environment is USABLE.
    async wakePeer(daemonId: string) {
      if (!daemonId || this.waking[daemonId] === true) return false;
      this.waking[daemonId] = true;
      try {
        const r = await apiFetch("POST /api/fleet/nudge", { query: { daemon_id: daemonId } });
        const woke = r.ok ? await r.json().catch(() => null) : null;
        if (woke?.ready !== true) {
          deps.messages.flash(await wakeRefusal(r, woke));
          return false;
        }
        // `loadRepos`, not `loadFleet`: the latter CONCATENATES peer rows.
        await this.loadRepos();
        sendWindow(window, "workbench:peer-woken", { daemon: daemonId });
        return true;
      } catch {
        deps.messages.flash("Could not wake the peer: the daemon is not connected.");
        return false;
      } finally {
        delete this.waking[daemonId];
      }
    },

    // Install this computer's Ralphy on an SSH host, then add it again
    // (wb-projects-fleet.ts).
    updatePeer(daemonId: string) {
      return updatePeer(this, deps.messages, daemonId);
    },
    peerUpdatable(g: Group) {
      return WBFleet.updatable(g);
    },

    // Opening a row on a sleeping peer wakes it. A no-op for every other row.
    wakePeerFor(ref: string | null | undefined) {
      const daemon = WBFleet.refDaemon(ref);
      if (!daemon) return;
      const group = this.fleetGroups().find((g) => g.daemon === daemon);
      if (WBFleet.wakeable(group)) void this.wakePeer(daemon);
    },

    peerWakeable(g: Group) {
      return WBFleet.wakeable(g);
    },
    peerAvailable(g: Group) {
      return WBFleet.available(g);
    },
    refAvailable(ref: string | null | undefined) {
      const daemon = WBFleet.refDaemon(ref);
      if (!daemon) return true;
      return WBFleet.available(this.fleetGroups().find((g) => g.daemon === daemon));
    },
    peerIcon(g: Group) {
      return WBFleet.stateIcon(g);
    },
    // The `:class` of `.peer-state.wake` binds plain strings, never an object inside the array:
    // Alpine turns that into `[object Object]` and `waking` never applies.
    peerFault(g: Group) {
      return WBFleet.stateFault(g);
    },
    groupTitle(g: Group) {
      return WBFleet.groupTitle(g);
    },
    groupLabel(g: Group) {
      return WBFleet.groupLabel(g);
    },
    groupHost(g: Group) {
      return WBFleet.groupHost(g);
    },
    groupHostPrefix(g: Group) {
      const host = this.groupHost(g);
      return host === "" ? "" : `${host} · `;
    },
    // The sidebar tells there is no project only once the list has loaded without a failure.
    noProjectNotice() {
      return this.projects.length === 0 && this.reposError === "" && !this.reposLoading;
    },
    // The project search, while no project is open and there is one to find.
    searchShown() {
      return this.listReady && (this.openSlug ?? "") === "" && this.projects.length > 0;
    },
    // `x` is a fleet group or a peer of `/api/fleet`: both carry `os` and
    // `environment`.
    osOf(x: { os?: string; environment?: string } | null | undefined) {
      return WBFleet.system(x && x.os, x && x.environment);
    },

    // Local rows first, then one group per peer environment (wb-fleet.ts).
    // The sidebar gives its filtered rows; a group's state comes from the
    // peer list, and the open row always passes the filter.
    fleetGroups(rows?: Project[]) {
      return WBFleet.fleetGroups(rows ?? this.projects, this.fleetPeers, this.fleetThis);
    },
    // Each project's `live` dot from `/api/sessions` (wb-projects-reads.ts).
    refreshLive() {
      return refreshLive(this);
    },
    _liveSeq: 0,
    sessionsFailed(reason: string) {
      sessionsFailed(this, reason);
    },
    sessionsError() {
      return WBFail.notCurrent(this.sessionsRead, (ms) =>
        window.Alpine.store("connection").fmtClock(ms),
      );
    },

    // The consoles this daemon hosts. A peer's rows in `/api/sessions` carry the
    // peer's `daemon_id`; they end only when that peer restarts.
    localSessions() {
      const peers = new Set(this.fleetPeers.map((p) => p.daemon_id));
      return this.liveSessions.filter((s) => !peers.has(s.daemon_id));
    },
    // The consoles a peer hosts, by the peer's `daemon_id`.
    peerSessions(daemonId: string) {
      return this.liveSessions.filter((s) => s.daemon_id === daemonId);
    },

    // The consoles name their project too (title, tooltip, default name), and
    // `wb-console.ts` has no project list of its own.
    shareProjectNames() {
      window.WBConsole.ingestProjects(
        this.projects.map((p) => ({
          ref: this.repoRef(p),
          name: WBProject.projectName(p),
          title: WBProject.projectTitle(p),
        })),
      );
    },
    // A console of a peer project says what its peer's state is, and comes
    // back when the peer does. Every project, not the filtered list: a search
    // in the sidebar must not change what a console says.
    shareFleet() {
      window.WBConsole.ingestFleet(
        WBFleet.fleetGroups(this.projects, this.fleetPeers, this.fleetThis),
        {
          wake: (daemonId) => this.wakePeer(daemonId),
          read: () => void this.readFleetNow(),
        },
      );
    },
    clearReposError() {
      this.reposError = "";
    },
  };
}

/** The Alpine store `projects`. */
export type ProjectsStore = ReturnType<typeof projectsStore>;
