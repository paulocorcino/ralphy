/* ---------------------------------------------------------------------------
   The console's feeds: the last facts the Alpine stores handed it.

   `createFeeds(deps)` keeps the last session list, the project names and
   the fleet that the store `projects` feeds in (a Shown fact has one owner;
   the console keeps only its last answer), the ids of new records and the
   Go-to list. Values that change are read through `lastSessions()`,
   `wakePeerNow()` and `readFleetNow()`. It reads the console
   only through `deps` (#621).
--------------------------------------------------------------------------- */
import { WBConsoleName } from "./wb-console-name.ts";
import * as WBConsoleSession from "./wb-console-session.ts";
import { WBFleet } from "./wb-fleet.ts";
import { WBProject } from "./wb-project.ts";
import { WBSessionRoute } from "./wb-session-route.ts";
import { WBWindowState } from "./wb-window-state.ts";
import { apiFetch } from "./wb-api.ts";
import type { Group } from "./wb-fleet.ts";
import type { ConsoleWin, Presentation } from "./wb-types.d.ts";

const { sessionRowFor, agentStateTitle } = WBConsoleSession;
const { agentDotOf } = WBProject;
const { sessionIdOf } = WBWindowState;

// What the feeds read from the console, and nothing else.
export type FeedsDeps = {
  // Every console window: a feed redraws what it shows.
  wins: Set<ConsoleWin>;
  // Every console window of the page, in DOM order.
  pageWindows: () => ConsoleWin[];
  // Draws the title of a window again. Built later: a lazy arrow.
  renderTitle: (win: ConsoleWin, title: HTMLElement, presentation: Presentation) => void;
};

function newId(prefix: string) {
  // `crypto.randomUUID` is undefined in a non-secure context and the daemon can
  // bind a plain-http LAN address (ADR-0032), so build the id by hand.
  return prefix + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
}

// Whether the console of a window that ended runs in a new session.
function runsAgain(win: ConsoleWin, sessions: readonly HostedSession[]) {
  if (!win._rest || !win.classList.contains("ended")) return false;
  const id = sessionIdOf(win);
  return id !== null && sessions.some((s) => s.record === win._deskId && s.id !== id);
}

export function createFeeds(deps: FeedsDeps) {
  const { wins, pageWindows, renderTitle } = deps;

  function newDeskId() {
    return newId("w-");
  }
  function newFenceId() {
    return newId("f-");
  }
  // `/api/sessions` and the peers it did not hear from (`unheard`, a Set of
  // daemon ids). Rejects when the list cannot be read. On this read a console
  // of an unheard peer is neither running nor gone: nothing relaunches, adopts
  // or forgets it (ADR-0050 amendment 2026-10-04).
  // Reads in flight at the same moment share one request: every held box
  // asks on the same fleet read, and each request asks every peer.
  let sessionsRead: Promise<{ sessions: HostedSession[]; unheard: ReadonlySet<string> }> | null =
    null;
  function readSessions() {
    sessionsRead ??= (async () => {
      const r = await apiFetch("GET /api/sessions");
      if (!r.ok) throw new Error("sessions unavailable");
      const route = WBSessionRoute;
      return {
        sessions: await r.json(),
        unheard: route.unanswered(r.headers.get(route.UNANSWERED_HEADER)),
      };
    })().finally(() => {
      sessionsRead = null;
    });
    return sessionsRead;
  }
  // The project name and tooltip text per repo ref, fed by the store
  // `projects` (`ingestProjects`) from the daemon's project list. A ref the store has not
  // named yet (the detached popup, a desk read before the list) falls back to
  // its slug, never to the ref: a peer ref carries a `<daemon_id>/` routing
  // head (ADR-0052 §5).
  const projectNames = new Map<string | null | undefined, { name: string; title: string }>();
  function projectNameOf(ref: string | null | undefined) {
    const known = projectNames.get(ref);
    if (known) return known.name;
    return WBFleet.refSlug(ref);
  }
  function projectTitleOf(ref: string | null | undefined) {
    if (ref === "~") return ref;
    const title = projectNames.get(ref)?.title ?? "";
    return title === "" ? projectNameOf(ref) : title;
  }
  // `rows` is `[{ ref, name, title }]`. Titles and tooltips already drawn are
  // drawn again; a console NAME already given is the operator's and stays.
  function ingestProjects(
    rows: { ref: string; name: string; title?: string }[] | null | undefined,
  ) {
    projectNames.clear();
    for (const r of rows ?? []) {
      if (r.ref && r.name) {
        const title = r.title ?? "";
        projectNames.set(r.ref, { name: r.name, title: title === "" ? r.name : title });
      }
    }
    for (const win of wins) {
      redrawProject(win);
    }
  }

  function redrawProject(win: ConsoleWin) {
    if (!win._title || !win._presentation) return;
    const p = win._presentation;
    p.tooltip = WBConsoleName.tooltipLines(
      projectTitleOf(win._deskRepo),
      p.environment,
      p.name,
    ).join("\n");
    win._title.title = p.tooltip;
    renderTitle(win, win._title, p);
  }

  // Each peer's fleet group by daemon id, and the store's wake action, fed by
  // the Alpine store `projects` (wb-projects-store.ts, `ingestFleet`) after
  // every fleet read. The store owns the fleet; this is only its last answer,
  // for the placeholders of peer projects. `readFleet` is the store's fleet
  // read on demand, for a window that saw
  // its peer fail.
  const peerGroups = new Map<string, Group>();
  let wakePeer: ((daemon: string) => Promise<boolean>) | null = null;
  let readFleet: (() => void) | null = null;
  function ingestFleet(
    groups: (Group | null)[] | null | undefined,
    hooks: { wake?: (daemon: string) => Promise<boolean>; read?: () => void } | null | undefined,
  ) {
    keepPeerGroups(groups);
    if (typeof hooks?.wake === "function") wakePeer = hooks.wake;
    if (typeof hooks?.read === "function") readFleet = hooks.read;
    for (const win of [...wins]) if (typeof win._peerRefresh === "function") win._peerRefresh();
  }

  // The fleet groups of the peers, by daemon id; the local group is not kept.
  function keepPeerGroups(groups: (Group | null)[] | null | undefined) {
    peerGroups.clear();
    for (const g of groups ?? []) {
      if (g !== null && g.daemon && !g.local) peerGroups.set(g.daemon, g);
    }
  }

  // The store `projects`' last `/api/sessions` poll, kept for the menus' state dots.
  let lastSessionsRead: HostedSession[] = [];

  // Every window on the plane, for the Go-to picker. Reads the DOM, not `wins`:
  // a snapshot at menu open, not reactive state.
  function list() {
    return pageWindows().map((w) => ({
      id: w._deskId,
      agent: w._deskAgent,
      name: w._deskConsoleName ?? null,
      // The title's tooltip, so the Go-to row says what the title says.
      tooltip: w._title?.title ?? "",
      // `"~"` is the desk's "no repo".
      repo: w._deskRepo === "~" ? null : w._deskRepo,
      kind: w._deskKind,
      running: !w.classList.contains("placeholder"),
      state: w._agentState ?? null,
      detail: w._agentDetail,
    }));
  }

  // The agent-state dot per window, from the store `projects`' `/api/sessions` poll
  // (ADR-0059 §5): the state word as a class, hidden when the row says
  // nothing. A placeholder has no session and keeps no dot.
  // A placeholder whose console now runs, started by the CLI or by another
  // page, attaches to it. So does a window whose console ended with its
  // daemon, and runs again: it first becomes a placeholder.
  function reviveStarted(sessions: readonly HostedSession[]) {
    for (const win of [...wins]) if (runsAgain(win, sessions)) win._rest?.();
    for (const win of wins) {
      if (win._revive && sessions.some((s) => s.record === win._deskId)) void win._revive();
    }
  }

  function ingestSessions(sessions: HostedSession[] | null | undefined) {
    lastSessionsRead = Array.isArray(sessions) ? sessions : [];
    reviveStarted(lastSessionsRead);
    for (const win of wins) {
      const dot = win._stateDot;
      if (!dot) continue;
      // A shell console has no agent, so it shows no agent state.
      const block = win._deskKind === "console" ? null : sessionRowFor(win, sessions)?.agent_state;
      const { state, detail } = agentDotOf(block);
      win._agentState = state;
      win._agentDetail = detail;
      const shown = state !== null && state !== "";
      dot.className = "session-state" + (shown ? ` ${state}` : "");
      dot.title = agentStateTitle(state, detail);
      dot.hidden = !shown;
    }
  }

  const lastSessions = () => lastSessionsRead;
  const wakePeerNow = () => wakePeer;
  const readFleetNow = () => readFleet;

  return {
    newId,
    newDeskId,
    newFenceId,
    readSessions,
    projectNameOf,
    projectTitleOf,
    ingestProjects,
    peerGroups,
    ingestFleet,
    ingestSessions,
    list,
    lastSessions,
    wakePeerNow,
    readFleetNow,
  };
}
