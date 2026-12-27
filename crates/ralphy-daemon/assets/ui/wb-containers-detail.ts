/* ---------------------------------------------------------------------------
   The detail pane of the Containers tab: its header, its tabs and Overview
   (ADR-0105 D9, D17; ADR-0073 D2).

   `wbContainersDetail` is on the pane, beside `wbContainers`, which holds the
   selection and tells it as an event. It reads the container when the selection
   or the list changes: the daemon tells a change of the list, and the detail has
   no frame of its own. It has the buttons that start, stop and restart the
   container (`wb-containers-actions.ts`), and the one that opens a shell in it.
   It tells the Logs tab which log to follow. A value that may not be shown is one
   mark, whatever its length.

   `main.ts` registers it as `wbContainersDetail` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { actionsOf, operate, shellOf } from "./wb-containers-actions.ts";
import type { NotDone, Operation } from "./wb-containers-actions.ts";
import {
  dotOf,
  endedSoon,
  factsOf,
  joined,
  MASK,
  mountOf,
  noticeOf,
  word,
} from "./wb-containers-facts.ts";
import type { ContainerDetail, DaemonContainers, DetailReply } from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import { sendWindow } from "./wb-events.ts";
import { DASH } from "./wb-machine-reason.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";

const UNREAD = "Could not read this container.";
const SHORT_ID = 12;

export type DetailView = "overview" | "logs";

const sameContainer = (a: Selection | null, b: Selection | null) =>
  a?.daemon === b?.daemon && a?.engine === b?.engine && a?.id === b?.id;

const keyOf = ({ daemon, engine, id }: Selection) => `${daemon ?? ""}/${engine}/${id}`;

function queryOf({ daemon, engine, id }: Selection): Record<string, string> {
  return daemon === null ? { engine, id } : { daemon, engine, id };
}

export function wbContainersDetail() {
  // Only the last read that was asked is shown.
  let asked = 0;
  return component([], {
    view: "overview",
    target: null as Selection | null,
    detail: null as ContainerDetail | null,
    notice: "",
    running: false,
    /** Whether the tab keeps its channel. */
    holding: false,
    /** The operation that runs on each container, by `keyOf`. */
    doing: emptyRecord<Operation | null>(),
    /** Why the last operation was not done. */
    failure: "",
    /** What the engine said about it, or "". */
    failureText: "",
    noticeText: "",
    /** The container that a start or a restart of this page ran last, by `keyOf`. */
    started: "",
    /** That it ended soon after, or "". */
    ended: "",
    /** The last list, which says whether an engine can open a shell. */
    daemons: [] as DaemonContainers[],

    select({ selected, holding }: { selected: Selection | null; holding: boolean }) {
      this.holding = holding;
      const same = sameContainer(this.target, selected);
      this.target = selected;
      if (!same) {
        this.detail = null;
        this.running = false;
        this.told(null);
        this.noticeText = "";
        this.notice = selected === null ? "" : "Reading the container…";
      }
      this.tell();
      this.reread();
    },
    // The list was read: the daemon tells a change of the list only.
    listed({ daemons }: { daemons: DaemonContainers[] }) {
      this.daemons = daemons;
      this.reread();
    },
    reread() {
      if (this.target !== null) void this.read(this.target);
    },
    hold({ on }: { on: boolean }) {
      this.holding = on;
      this.tell();
    },
    async read(target: Selection) {
      asked += 1;
      const turn = asked;
      try {
        const res = await apiFetch("GET /api/containers/detail?id", { query: queryOf(target) });
        if (!res.ok) throw new Error(`the daemon answered ${res.status}`);
        const reply = await res.json();
        if (turn === asked) this.take(reply);
      } catch {
        if (turn !== asked) return;
        this.notice = UNREAD;
        this.noticeText = "";
      }
    },
    take(reply: DetailReply) {
      this.detail = reply.state === "ready" ? reply.container : null;
      this.running = this.detail?.state === "running";
      this.notice = noticeOf(reply);
      this.noticeText = "failure" in reply ? (reply.failure.engine_text ?? "") : "";
      this.ended = this.startedHere() && this.detail !== null ? endedSoon(this.detail) : "";
      this.tell();
    },
    startedHere() {
      return this.target !== null && this.started === keyOf(this.target);
    },
    /** Show why the last operation was not done; `null` for no failure. */
    told(failure: NotDone | null) {
      this.failure = failure?.cause ?? "";
      this.failureText = failure?.engineText ?? "";
      this.started = "";
      this.ended = "";
    },
    more: drawMoreDetail,
    // The container may run again already: only a read made from now on says so.
    logEnded() {
      this.running = false;
      this.reread();
    },
    // The Logs tab follows a log only while it shows.
    tell() {
      const target = this.holding && this.view === "logs" ? this.target : null;
      sendWindow(window, "workbench:containers-tail", { target, running: this.running });
    },
    /** The operation that runs on the container of the pane. */
    current() {
      return this.target === null ? null : (this.doing[keyOf(this.target)] ?? null);
    },
    working() {
      return this.current() !== null;
    },
    actions() {
      return actionsOf(this.detail?.state ?? null, this.current());
    },
    // The buttons wait for the new state: a stopped container offers no Stop.
    async operate(operation: Operation) {
      const { target } = this;
      if (target === null || this.working()) return;
      const key = keyOf(target);
      this.told(null);
      this.doing[key] = operation;
      const failure = await operate(target, operation);
      if (sameContainer(this.target, target)) {
        this.told(failure);
        // The end after a stop is the one that the user asked for.
        if (failure === null && operation !== "stop") this.started = key;
        await this.read(target);
      }
      this.doing[key] = null;
    },
    shell() {
      return shellOf(this.target, this.detail?.state ?? null, this.daemons);
    },
    shellOff() {
      return this.working() || this.shell().reason !== "";
    },
    openShell() {
      if (this.target === null || this.shellOff()) return;
      const { daemon, engine, id } = this.target;
      WBConsole.openShell({ daemon, engine, container: id, name: this.name() });
    },
    back() {
      sendWindow(window, "workbench:containers-deselect");
    },
    showTab(view: DetailView) {
      this.view = view;
      this.tell();
    },
    // Also from the Logs tab: the log is then read again, and shows its end.
    viewLogs() {
      this.showTab("overview");
      this.showTab("logs");
    },
    name() {
      return this.detail?.name ?? this.target?.name ?? "";
    },
    stateWord() {
      return this.detail === null ? "" : word(this.detail.state);
    },
    healthWord() {
      return word(this.detail?.health?.status ?? "");
    },
    dot() {
      if (this.detail === null) return "idle";
      return dotOf(this.detail.state, this.healthWord(), this.detail.exit_code);
    },
    // Host, engine, compose project and short ID.
    place() {
      if (this.target === null) return "";
      const { host, engineName, id } = this.target;
      const compose = this.detail?.compose;
      const project = compose ? [compose.project, compose.service].filter(Boolean).join(" / ") : "";
      return joined(host, engineName, project, id.slice(0, SHORT_ID));
    },
    facts() {
      return this.detail === null ? [] : factsOf(this.detail);
    },
    mounts() {
      return (this.detail?.mounts ?? []).map((mount) => mountOf(mount));
    },
    environment() {
      return (this.detail?.environment ?? []).map(({ name, value }) => ({
        name,
        value: value === null ? DASH : MASK,
      }));
    },
    leftOut() {
      return this.detail?.truncated === true;
    },
  });
}
