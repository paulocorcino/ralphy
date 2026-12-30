/* ---------------------------------------------------------------------------
   The attention list: the requests that wait for the operator, as the daemon
   computed them (`GET /api/attention`, ADR-0085 D10, D13).

   `wbAttention` is the Alpine component of the rail button, its count and its
   panel. It holds the last list the daemon sent and whether the panel is
   open. It reads the list when it starts, and again on
   `workbench:attention-reread`, which the store `connection` sends on an
   `attention.dirty` push, a reopened presence socket and the tab coming back,
   and on `workbench:logged-in`. The page computes no request of its own: the
   list is the daemon's, joined across peers by the daemon the page talks to.

   The count is shown on the rail and in the tab title. A click on a row does
   its one action: a console's row shows the console through
   `showConsoleWindow` (wb-console-place.ts); a run's row shows the run
   in the Runs panel (`workbench:run-select`, heard by wb-runs-panel.ts).

   Each request has a "Clear" button, and "Clear all" clears the list (D12,
   amendment of 2026-12-29): `POST /api/attention/dismiss` hides it on every
   device, and the daemon of a peer's request stores it. A request of a peer
   that does not answer is cleared on this page until the peer answers. A
   request of an older peer that is not `dismissable` has no button. A console's `console-done`
   request also ends when the operator opens that console: the focus moving
   into its window, or a click on its row, dismisses it. A click on the row
   of a `console-silent` request dismisses it too.

   With the notification switch on (`WBNotify`, wb-notify.ts), a request id
   this page did not know before shows one browser notification while the
   tab is hidden.

   A link in a Telegram message opens the page with
   `?console=<daemon_id>/<session id>`: once the session list is read, that
   console is shown as a click on its row shows it, and the parameter is
   taken out of the URL.

   `main.ts` registers it as `wbAttention`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFleet, textOr } from "./wb-fleet.ts";
import { readAttention } from "./wb-read-share.ts";
import { daemonOfRef, keepUnheard, unheardPeers } from "./wb-peer-unanswered.ts";
import { WBNotify, canNotify } from "./wb-notify.ts";
import { WBProject } from "./wb-project.ts";
import { showConsoleWindow } from "./wb-console-place.ts";
import { isElement } from "./wb-dom-need.ts";
import { actionOf, dotOf, kindText } from "./wb-attention-kinds.ts";
import type { AttentionAction, AttentionKind } from "./wb-attention-kinds.ts";
import type { ConsoleWin } from "./wb-types.d.ts";

/** A request of `GET /api/attention` (`AttentionRequest` in `attention.rs`).
 * A peer's request has `id`, `console` and `repo` prefixed `<daemon_id>/`. */
export type AttentionRequest = {
  id: string;
  kind: AttentionKind;
  vendor: string;
  console?: string;
  name?: string;
  repo?: string;
  run?: string;
  issue?: string;
  since: string;
  detail?: string;
  dismissable: boolean;
};

/** The reply of `GET /api/attention`. */
export type AttentionReply = { requests: AttentionRequest[] };

/** How many times, a quarter of a second apart, the page tries to show the
 * console its URL names: the session list and the desk are read at load. */
export const LINK_TRIES = 40;
export const LINK_BEAT_MS = 250;

/** The console a page URL names: `?console=<daemon_id>/<session id>`. */
export function consoleLinkOf(search: string) {
  const value = new URLSearchParams(search).get("console");
  if (value === null) return null;
  const cut = value.lastIndexOf("/");
  if (cut <= 0) return null;
  const session = Number(value.slice(cut + 1));
  if (!Number.isInteger(session)) return null;
  return { daemon: value.slice(0, cut), session };
}

/** The tab title with no request open (`<title>` in `index.html`). */
export const PAGE_TITLE = "Ralphy";

/** The tab title for `count` open requests. */
export function attentionTitle(count: number) {
  return count > 0 ? `(${count}) ${PAGE_TITLE}` : PAGE_TITLE;
}

/** The tooltip of a row: what a click on it does. */
export function actionTitle(kind: AttentionKind) {
  const action: AttentionAction = actionOf(kind);
  switch (action) {
    case "console":
      return "Go to the console";
    case "run":
      return "Open the run";
    case "vault":
      return kind === "vault-only-here" ? "Open the vault" : "Open the vault password check";
    case "machine":
      return "Show the load of this machine";
    case "none":
      return "Show the whole text";
    default: {
      const unknown: never = action;
      return unknown;
    }
  }
}

/** Whether the daemon hid the request `id`, or no longer has it. */
async function postDismiss(id: string) {
  try {
    const r = await apiFetch("POST /api/attention/dismiss", {
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id }),
    });
    return r.ok || r.status === 404;
  } catch {
    // The daemon did not answer: the caller says so, or keeps the row.
    return false;
  }
}

/** How long ago `since` (RFC 3339) was, at `now` (ms); "" when it is not a time. */
export function ageText(since: string, now: number) {
  const at = Date.parse(since);
  if (Number.isNaN(at)) return "";
  const minutes = Math.floor(Math.max(0, now - at) / 60000);
  if (minutes < 1) return "Now";
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h`;
  return `${Math.floor(hours / 24)}d`;
}

/** The session a console request names: the number after the last `/` of
 * `console`, under the same repo ref (a peer's ref carries the peer). */
export function sessionOf(
  request: AttentionRequest,
  sessions: readonly HostedSession[] | null | undefined,
) {
  if (request.console === undefined || request.console === "") return null;
  const id = Number(request.console.slice(request.console.lastIndexOf("/") + 1));
  return (sessions ?? []).find((s) => s.id === id && s.repo === request.repo) ?? null;
}

export function wbAttention() {
  // The ids the last list held (`null` before the first list: what is on the
  // page at load is not new). A closure `let`, out of Alpine's data.
  let known: Set<string> | null = null;
  // It reads no `shell()` member.
  return component([], {
    open: false,
    requests: [] as AttentionRequest[],
    // The peers the last list did not hear from: their requests are unknown,
    // so the last ones stay.
    silent: [] as string[],
    // The request with no action whose whole text is shown.
    whole: "",
    // The clock the ages are read at: set at each read, and each minute.
    now: Date.now(),
    _seq: 0,
    _dismissing: new Set<string>(),
    // The console the page URL names, until it is shown.
    _link: null as { daemon: string; session: number } | null,
    _linkTimer: 0,
    _linkTries: 0,

    init() {
      void this.read();
      this._link = consoleLinkOf(window.location.search);
      if (this._link) {
        this._linkTimer = window.setInterval(() => {
          this.openLink();
        }, LINK_BEAT_MS);
      }
      window.addEventListener("workbench:attention-reread", () => {
        void this.read();
      });
      window.addEventListener("workbench:logged-in", () => {
        void this.read();
      });
      window.addEventListener("workbench:menus-close", () => {
        this.close();
      });
      document.addEventListener("focusin", (e) => {
        this.focused(e.target);
      });
      window.setInterval(() => {
        this.now = Date.now();
      }, 60000);
    },

    count() {
      return this.requests.length;
    },
    nothingWaits() {
      return this.requests.length === 0;
    },

    // Reads close together can answer out of order: the newest owns the list.
    // A failed read keeps the last list.
    async read() {
      const seq = ++this._seq;
      try {
        const r = await readAttention();
        if (!r.ok || seq !== this._seq) return;
        const reply = await r.json();
        if (seq !== this._seq) return;
        const unheard = unheardPeers(r);
        this.silent = [...unheard];
        this.show(keepUnheard(reply.requests, this.requests, unheard, (q) => daemonOfRef(q.id)));
      } catch {
        // A daemon that does not answer: the last list stays, and the next
        // push or reopened socket reads again.
      }
    },

    // Show the console the page URL named, once the session list is read
    // and its window is on the desk, then take the parameter out of the URL.
    // The page tries for [LINK_TRIES] beats; a console that is not in the
    // list is not shown.
    openLink() {
      const link = this._link;
      if (!link) return;
      if (++this._linkTries > LINK_TRIES) {
        this.endLink();
        return;
      }
      if (this.$store.projects.sessionsRead?.current !== true) return;
      const session = this.$store.projects.liveSessions.find(
        (s) => s.id === link.session && s.daemon_id === link.daemon,
      );
      if (session === undefined || session.record === undefined) this.endLink();
      else if (this.showLinked(session.record)) this.endLink();
    },
    // Show the window of the desk record `id`: `false` while it is not on
    // the desk yet.
    showLinked(id: string) {
      const tab = this.$store.tabs.tabOf(id);
      if (tab) {
        this.$store.tabs.activate(tab.id);
        return true;
      }
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      return Boolean(WBConsole.reveal(id));
    },
    endLink() {
      this._link = null;
      window.clearInterval(this._linkTimer);
      const url = new URL(window.location.href);
      url.searchParams.delete("console");
      window.history.replaceState(window.history.state, "", url.toString());
    },

    show(requests: AttentionRequest[]) {
      const before = known;
      known = new Set(requests.map((r) => r.id));
      this.requests = requests;
      this.now = Date.now();
      document.title = attentionTitle(this.requests.length);
      if (before && document.hidden && WBNotify.isOn()) {
        for (const request of requests) if (!before.has(request.id)) this.announce(request);
      }
    },

    // One browser notification for a new request. Its tag is the request id,
    // so the browser shows a repeat of the same request once.
    announce(request: AttentionRequest) {
      if (!canNotify() || Notification.permission !== "granted") return;
      const detail = (request.detail ?? "") === "" ? "" : `: ${request.detail}`;
      const note = new Notification(this.nameOf(request), {
        body: `${this.kindOf(request)}${detail}`,
        tag: request.id,
      });
      // The one handler of a new object, and the ui-tests' fakes have no addEventListener.
      // oxlint-disable-next-line unicorn/prefer-add-event-listener -- see the line above
      note.onclick = () => {
        window.focus();
      };
    },

    toggle() {
      const was = this.open;
      sendWindow(window, "workbench:menus-close");
      this.open = !was;
    },
    close() {
      this.open = false;
    },

    // The console's name when the daemon has one, else its project's name
    // (a remoteless repo's slug is a hash key, not a name), else the name of
    // the computer.
    nameOf(request: AttentionRequest) {
      const projects = this.$store.projects;
      const session = sessionOf(request, projects.liveSessions);
      const name = session?.name ?? "";
      if (name !== "") return name;
      const project = projects.projects.find((p) => projects.repoRef(p) === request.repo);
      if (project) return WBProject.projectName(project);
      return textOr(WBFleet.refSlug(request.repo), this.computerOf(request));
    },
    // The computer of `request`, in the words of the Projects panel.
    computerOf(request: AttentionRequest) {
      const { fleetPeers, fleetThis } = this.$store.projects;
      const daemon = daemonOfRef(request.id);
      if (daemon === "") return textOr(fleetThis?.environment, "This computer");
      const peer = fleetPeers.find((p) => p.daemon_id === daemon);
      return textOr(peer?.environment, textOr(peer?.name, "Another computer"));
    },
    // The computer, when there are two or more and the first line has another name.
    placeOf(request: AttentionRequest) {
      const computer = this.computerOf(request);
      const shown = this.$store.projects.fleetPeers.length > 0 && this.nameOf(request) !== computer;
      return shown ? computer : "";
    },
    kindOf(request: AttentionRequest) {
      return kindText(request.kind);
    },
    /** The text below the name: the vendor, the kind, the computer and the detail. */
    subOf(request: AttentionRequest) {
      const place = this.placeOf(request);
      const parts = [request.vendor, this.kindOf(request), place, request.detail ?? ""];
      return parts.filter((part) => part !== "").join(" · ");
    },
    ageOf(request: AttentionRequest) {
      return ageText(request.since, this.now);
    },
    actionOf(request: AttentionRequest) {
      return actionOf(request.kind);
    },
    dotOf(request: AttentionRequest) {
      return dotOf(request.kind);
    },
    actionTitle(request: AttentionRequest) {
      return actionTitle(request.kind);
    },
    // A click on the row: its one action.
    act(request: AttentionRequest) {
      const action = actionOf(request.kind);
      if (action === "console") this.goTo(request);
      if (action === "run") this.openRun(request);
      if (action === "vault") this.openVaultCheck(request);
      if (action === "machine") this.openMachine(request);
      if (action === "none") this.whole = this.isWhole(request) ? "" : request.id;
    },
    // Whether the row shows its whole text, not two lines of it.
    isWhole(request: AttentionRequest) {
      return this.whole === request.id;
    },
    canDismiss(request: AttentionRequest) {
      return request.dismissable;
    },
    canDismissAny() {
      return this.requests.some((request) => request.dismissable);
    },

    async dismiss(request: AttentionRequest) {
      await this.clear([request.id]);
    },
    async dismissAll() {
      const rows = this.requests.filter((request) => request.dismissable);
      await this.clear(rows.map((request) => request.id));
    },
    // Hide the requests `ids` on every device, then read the list again. A
    // refusal keeps the row and says so.
    async clear(ids: string[]) {
      const silent = new Set(ids.filter((id) => this.silent.includes(daemonOfRef(id))));
      if (silent.size > 0) this.show(this.requests.filter((r) => !silent.has(r.id)));
      const asked = ids.filter((id) => !silent.has(id));
      const sent = await Promise.all(asked.map((id) => postDismiss(id)));
      if (sent.includes(false)) this.$store.modals.flash("Could not clear. Try again.");
      await this.read();
    },

    // The operator opened the console that holds `target`: its `console-done`
    // requests end.
    focused(target: EventTarget | null) {
      const win = isElement(target) ? target.closest<ConsoleWin>(".session-window") : null;
      const deskId = win?._deskId ?? "";
      if (deskId === "") return;
      for (const request of this.requests) {
        const session = sessionOf(request, this.$store.projects.liveSessions);
        if (request.kind === "console-done" && session?.record === deskId) {
          void this.finish(request);
        }
      }
    },
    // Dismiss `request` with nothing said when the daemon refuses: the row
    // stays, with its button.
    async finish(request: AttentionRequest) {
      if (this._dismissing.has(request.id)) return;
      this._dismissing.add(request.id);
      await postDismiss(request.id);
      this._dismissing.delete(request.id);
      await this.read();
    },

    // Show the run of `request` in the Runs panel.
    openRun(request: AttentionRequest) {
      this.open = false;
      const { repo, run } = request;
      if (repo === undefined || repo === "" || run === undefined || run === "") return;
      sendWindow(window, "workbench:run-select", { repo, runid: run });
    },

    // Show the load summary of the machine `request` names: a peer's request
    // id starts with its daemon id, this daemon's has none.
    openMachine(request: AttentionRequest) {
      this.open = false;
      const daemon = daemonOfRef(request.id);
      sendWindow(window, "workbench:machine-open", { daemon: daemon === "" ? null : daemon });
    },

    // Open the vault modal on the password check of the vault `request` names;
    // its detail is the agent worktree, "" for the primary.
    openVaultCheck(request: AttentionRequest) {
      this.open = false;
      const { repo } = request;
      if (repo === undefined || repo === "") return;
      sendWindow(window, "workbench:vault-check", { repo, checkout: request.detail ?? "" });
    },

    // Show the console of `request`, as the Go-to picker shows a window: its
    // own tab when it has one, else the Consoles tab, panned to it.
    goTo(request: AttentionRequest) {
      this.open = false;
      const seen = request.kind === "console-done" || request.kind === "console-silent";
      if (seen) void this.finish(request);
      const id = sessionOf(request, this.$store.projects.liveSessions)?.record;
      if (id !== undefined && id !== "") this.reveal(id);
    },

    // Show the console window of the desk record `id`.
    reveal(id: string) {
      showConsoleWindow(
        this.$store.tabs,
        (reveal) => {
          void this.$nextTick(reveal);
        },
        id,
      );
    },
  });
}
