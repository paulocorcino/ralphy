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
import type { Operation } from "./wb-containers-actions.ts";
import { stateText } from "./wb-containers-view.ts";
import type {
  ContainerDetail,
  ContainerHealth,
  ContainerMount,
  ContainerRestart,
  ContainerState,
  DaemonContainers,
  DetailReply,
} from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import { sendWindow } from "./wb-events.ts";
import { memorySize } from "./wb-machine-load.ts";
import { DASH } from "./wb-machine-reason.ts";
import { fullTime } from "./wb-time.ts";

export const MASK = "••••••••";
const UNREAD = "Could not read this container.";
const SHORT_ID = 12;

export type DetailView = "overview" | "logs";

export type Fact = { label: string; text: string };

const word = (text: string) => text.slice(0, 1).toUpperCase() + text.slice(1);

const when = (seconds: number | null) => (seconds === null ? "" : fullTime(seconds * 1000));

const joined = (...parts: string[]) => parts.filter((part) => part !== "").join(" · ");

function commandText({ command }: ContainerDetail): string {
  if (command === null) return DASH;
  return command.arguments === null ? command.program : `${command.program} ${MASK}`;
}

function endedText({ exit_code: code, finished }: ContainerDetail): string {
  return code === null ? "" : joined(`Exit code ${code}`, when(finished));
}

function restartText(restart: ContainerRestart | null): string {
  if (restart === null) return DASH;
  const { policy, retries, count } = restart;
  const most = retries === null ? "" : ` (at most ${retries})`;
  const times = count === 1 ? "time" : "times";
  return joined(`${policy}${most}`, count === null ? "" : `restarted ${count} ${times}`);
}

function lastResult(last: ContainerHealth["last"]): string {
  if (last === null) return "";
  const result = last.exit_code === 0 ? "last OK" : `last failed (${last.exit_code ?? DASH})`;
  return joined(`${result} ${when(last.ended)}`.trim());
}

function healthText(health: ContainerHealth | null): string {
  if (health === null) return "No health check";
  const every = health.interval_ms === null ? "" : `every ${health.interval_ms / 1000} s`;
  return joined(every, lastResult(health.last)) || DASH;
}

function limitsText({ limits: { cpus, memory, pids } }: ContainerDetail): string {
  return joined(
    `CPU ${cpus ?? "none"}`,
    `Memory ${memory === null ? "none" : memorySize(memory)}`,
    `Processes ${pids ?? "none"}`,
  );
}

/** The properties of the container, in the order of Overview; an empty one is left out. */
export function factsOf(detail: ContainerDetail): Fact[] {
  const facts = [
    { label: "Image", text: detail.image ?? DASH },
    { label: "Command", text: commandText(detail) },
    { label: "Created", text: when(detail.created) },
    { label: "Started", text: detail.state === "running" ? when(detail.started) : "" },
    { label: "Ended", text: endedText(detail) },
    { label: "Restart", text: restartText(detail.restart) },
    { label: "Health", text: healthText(detail.health) },
    { label: "Limits", text: limitsText(detail) },
  ];
  return facts.filter((fact) => fact.text !== "");
}

function mountOf({ kind, name, source, destination, read_only }: ContainerMount) {
  return {
    source: name ?? (source === null ? DASH : MASK),
    destination: destination ?? DASH,
    mode: `${kind ?? "mount"} · ${read_only ? "ro" : "rw"}`,
  };
}

/** What the pane says instead of a container, or "". */
function noticeOf(reply: DetailReply): string {
  switch (reply.state) {
    case "ready":
      return "";
    case "no-container":
      return "This container was removed.";
    case "no-engine":
      return "This engine is no longer here.";
    case "off":
      return "The containers view is off.";
    case "not-read":
      return stateText(reply.failure);
    default: {
      const unknown: never = reply;
      return String(unknown);
    }
  }
}

function dotOf(state: ContainerState, health: string, code: number | null) {
  if (state === "running") return health === "Unhealthy" ? "warn" : "running";
  return code !== null && code !== 0 ? "failed" : "idle";
}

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
    /** The last list, which says whether an engine can open a shell. */
    daemons: [] as DaemonContainers[],

    select({ selected, holding }: { selected: Selection | null; holding: boolean }) {
      this.holding = holding;
      const same = sameContainer(this.target, selected);
      this.target = selected;
      if (!same) {
        this.detail = null;
        this.running = false;
        this.failure = "";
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
        if (turn === asked) this.notice = UNREAD;
      }
    },
    take(reply: DetailReply) {
      this.detail = reply.state === "ready" ? reply.container : null;
      this.running = this.detail?.state === "running";
      this.notice = noticeOf(reply);
      this.tell();
    },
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
      this.failure = "";
      this.doing[key] = operation;
      const failure = await operate(target, operation);
      if (sameContainer(this.target, target)) {
        this.failure = failure;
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
