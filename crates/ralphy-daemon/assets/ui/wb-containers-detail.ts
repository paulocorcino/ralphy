/* ---------------------------------------------------------------------------
   The detail pane of the Containers tab: its header, its tabs and Overview
   (ADR-0105 D9, D17; ADR-0073 D2).

   `wbContainersDetail` is on the pane, beside `wbContainers`, which holds the
   selection and tells it as an event. It reads the container when the selection
   or the list changes: the daemon tells a change of the list, and the detail has
   no frame of its own. It has the buttons that start, stop and restart the
   container (`wb-containers-actions.ts`), and the one that opens a shell in it.
   It tells the Logs tab which log to follow, and the Stats, Origin and Network
   tabs which container they show. A value that may not be shown is one mark, whatever
   its length, until the operator asks for the values. Those are kept here only:
   they go when the container, the tab, the page's visibility or the pane changes.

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
  keyOf,
  mountOf,
  noticeOf,
  queryOf,
  READING,
  sameContainer,
  UNREAD,
  variablesOf,
  word,
} from "./wb-containers-facts.ts";
import { publishedPorts } from "./wb-containers-network.ts";
import { engineIn, goingIn, RUNS } from "./wb-containers-hosts.ts";
import { revealValues } from "./wb-containers-reveal.ts";
import type {
  ContainerDetail,
  DaemonContainers,
  DetailReply,
  RevealedValues,
} from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import { sendWindow } from "./wb-events.ts";
import { drawMoreDetail } from "./wb-more-detail.ts";

const SHORT_ID = 12;

export type DetailView = "overview" | "logs" | "stats" | "origin" | "network";

const firstView = (): DetailView => "overview";

export function wbContainersDetail() {
  // Only the last read that was asked is shown.
  let asked = 0;
  // A reveal that answers after its values had to go is dropped.
  let revealed = 0;
  return component([], {
    view: firstView(),
    target: null as Selection | null,
    detail: null as ContainerDetail | null,
    notice: "",
    running: false,
    /** Whether the pane covers the list. */
    wide: false,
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
    /** The values that the operator asked to see, in no store and no storage. */
    values: null as RevealedValues | null,
    revealing: false,
    /** Why the values are not shown, and what the engine said about it. */
    revealFailure: "",
    revealText: "",

    select({ selected, holding }: { selected: Selection | null; holding: boolean }) {
      this.holding = holding;
      const same = sameContainer(this.target, selected);
      this.target = selected;
      if (!same || !holding) this.hideValues();
      if (!same) {
        this.detail = null;
        this.running = false;
        this.told(null);
        this.noticeText = "";
        this.notice = selected === null ? "" : READING;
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
      if (!on) this.hideValues();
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
      if (this.detail === null) this.hideValues();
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
    // The Logs tab follows a log only while it shows; so do Origin and Network with their read,
    // and Stats with its charts.
    tell() {
      const shown = this.holding ? this.target : null;
      const tail = this.view === "logs" ? shown : null;
      sendWindow(window, "workbench:containers-tail", { target: tail, running: this.running });
      const { view, detail } = this;
      const local = this.onPageDaemon();
      sendWindow(window, "workbench:containers-view", { target: shown, view, detail, local });
    },
    // The first row of the list is that of the daemon of the page.
    onPageDaemon() {
      return this.target !== null && this.daemons[0]?.daemon === this.target.daemon;
    },
    hideValues() {
      revealed += 1;
      this.values = null;
      this.revealing = false;
      this.revealFailure = "";
      this.revealText = "";
    },
    visibility() {
      if (document.visibilityState === "hidden") this.hideValues();
    },
    canShowValues() {
      return this.detail !== null && this.values === null;
    },
    async showValues() {
      const { target } = this;
      if (target === null || this.revealing) return;
      this.hideValues();
      const turn = revealed;
      this.revealing = true;
      const answer = await revealValues(target);
      if (turn !== revealed) return;
      this.revealing = false;
      this.values = answer.values;
      this.revealFailure = answer.failure;
      this.revealText = answer.engineText;
    },
    /** The first published port that a browser on this page can open, or "". */
    openHref() {
      return this.openPort()?.href ?? "";
    },
    openLabel() {
      return `Open :${this.openPort()?.port ?? ""}`;
    },
    openPort() {
      if (this.target === null || this.detail === null) return null;
      const here = this.onPageDaemon();
      const ports = publishedPorts(this.detail, window.location.hostname, here);
      return ports.find((port) => port.open) ?? null;
    },
    /** The operation that runs on the container of the pane. */
    current() {
      return this.target === null ? null : (this.doing[keyOf(this.target)] ?? null);
    },
    /** Whether an operation runs on the container, or a removal takes it. */
    working() {
      const isGoing = goingIn(engineIn(this.daemons, this.target), "container").has(
        this.target?.id ?? "",
      );
      return this.current() !== null || isGoing;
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
      sendWindow(window, "workbench:containers-operated");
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
    canRemove() {
      return this.detail !== null;
    },
    removing() {
      return engineIn(this.daemons, this.target)?.removing !== undefined;
    },
    removeTitle() {
      return this.removing() ? RUNS : "Remove…";
    },
    askRemove(button: HTMLElement) {
      if (this.target === null || this.removing()) return;
      // Not every browser gives a button the focus at a click, and the dialog gives it back.
      button.focus();
      const { daemon, engine, id, host, engineName } = this.target;
      const place = [host, engineName].filter(Boolean).join(" · ");
      const target = { kind: "container" as const, daemon, engine, id, name: this.name(), place };
      sendWindow(window, "workbench:containers-remove", { target });
    },
    openShell() {
      if (this.target === null || this.shellOff()) return;
      const { daemon, engine, id } = this.target;
      WBConsole.openShell({ daemon, engine, container: id, name: this.name() });
    },
    toggleWide() {
      this.wide = !this.wide;
    },
    wideLabel() {
      return this.wide ? "Show the list" : "Expand";
    },
    wideIcon() {
      return this.wide ? "bi-fullscreen-exit" : "bi-fullscreen";
    },
    back() {
      this.wide = false;
      sendWindow(window, "workbench:containers-deselect");
    },
    showTab(view: DetailView) {
      if (view !== this.view) this.hideValues();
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
      return this.detail === null ? [] : factsOf(this.detail, this.values);
    },
    mounts() {
      return (this.detail?.mounts ?? []).map((mount) => mountOf(mount, this.values));
    },
    environment() {
      return this.detail === null ? [] : variablesOf(this.detail, this.values);
    },
    // Overview lists the labels only with their values.
    labels() {
      return this.values?.labels ?? [];
    },
    leftOut() {
      return this.detail?.truncated === true || this.values?.truncated === true;
    },
  });
}
