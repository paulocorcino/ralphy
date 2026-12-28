/* What the detail pane of the Containers tab writes about one container: the properties of
   Overview, its mounts, its dot and the line that stands for a container that cannot be read
   (ADR-0105 D9, D17). Pure: no Alpine and no page. */
import { stateText } from "./wb-containers-view.ts";
import type {
  ContainerDetail,
  ContainerHealth,
  ContainerMount,
  ContainerRestart,
  ContainerState,
  DetailReply,
  OriginReply,
  RevealedValues,
} from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import { DASH } from "./wb-machine-reason.ts";
import { count, memorySize, plain } from "./wb-number.ts";
import { fullTime } from "./wb-time.ts";

export const MASK = "••••••••";
export const UNREAD = "Could not read this container.";
export const READING = "Reading the container…";
/** A container that ends this soon after its start did not work. */
const SOON_S = 10;

/** `logs`: the row has a button that opens the log. `code`: its lines do not wrap. */
export type Fact = { label: string; text: string; logs: boolean; code: boolean };

/** The size of a volume, an image or one of its layers, which can be of some bytes. */
export const sizeText = (bytes: number | null) => (bytes === null ? DASH : memorySize(bytes));

export const word = (text: string) => text.slice(0, 1).toUpperCase() + text.slice(1);

const when = (seconds: number | null) => (seconds === null ? "" : fullTime(seconds * 1000));

export const joined = (...parts: string[]) => parts.filter((part) => part !== "").join(" · ");

export const sameContainer = (a: Selection | null, b: Selection | null) =>
  a?.daemon === b?.daemon && a?.engine === b?.engine && a?.id === b?.id;

export const keyOf = ({ daemon, engine, id }: Selection) => `${daemon ?? ""}/${engine}/${id}`;

type Asked = Pick<Selection, "daemon" | "engine" | "id">;

export function queryOf({ daemon, engine, id }: Asked): Record<string, string> {
  return daemon === null ? { engine, id } : { daemon, engine, id };
}

function commandText({ command }: ContainerDetail, values: RevealedValues | null): string {
  if (command === null) return DASH;
  if (command.arguments === null) return command.program;
  return [command.program, ...(values?.arguments ?? [MASK])].join(" ");
}

function endedText({ exit_code: code, finished }: ContainerDetail): string {
  return code === null ? "" : joined(`Exit code ${code}`, when(finished));
}

/** Whether the container ended, and not with code 0. */
const badEnd = ({ state, exit_code: code }: ContainerDetail) =>
  state !== "running" && code !== null && code !== 0;

/** What a container that ended soon after its start says, or "". Both times are of the clock of
 * the engine. */
export function endedSoon(detail: ContainerDetail): string {
  const { started, finished, exit_code: code } = detail;
  if (!badEnd(detail) || started === null || finished === null) return "";
  return finished - started <= SOON_S ? `The container stopped with code ${code}.` : "";
}

function restartText(restart: ContainerRestart | null): string {
  if (restart === null) return DASH;
  const { policy, retries, count: times } = restart;
  const most = retries === null ? "" : ` (at most ${retries})`;
  return joined(
    `${policy}${most}`,
    times === null ? "" : `restarted ${count(times)} ${times === 1 ? "time" : "times"}`,
  );
}

function lastResult(last: ContainerHealth["last"]): string {
  if (last === null) return "";
  const result = last.exit_code === 0 ? "last OK" : `last failed (${last.exit_code ?? DASH})`;
  return joined(`${result} ${when(last.ended)}`.trim());
}

function healthText(health: ContainerHealth | null): string {
  if (health === null) return "No health check";
  const every = health.interval_ms === null ? "" : `every ${plain(health.interval_ms / 1000)} s`;
  return joined(every, lastResult(health.last)) || DASH;
}

function limitsText({ limits: { cpus, memory, pids } }: ContainerDetail): string {
  return joined(
    `CPU ${cpus === null ? "none" : plain(cpus)}`,
    `Memory ${memory === null ? "none" : memorySize(memory)}`,
    `Processes ${pids === null ? "none" : count(pids)}`,
  );
}

/** The properties of the container, in the order of Overview; an empty one is left out. */
export function factsOf(detail: ContainerDetail, values: RevealedValues | null = null): Fact[] {
  const facts = [
    { label: "Image", text: detail.image ?? DASH },
    { label: "Command", text: commandText(detail, values) },
    { label: "Created", text: when(detail.created) },
    { label: "Started", text: detail.state === "running" ? when(detail.started) : "" },
    { label: "Ended", text: endedText(detail) },
    { label: "Restart", text: restartText(detail.restart) },
    { label: "Stop", text: detail.auto_remove === true ? "Removed when it stops" : "" },
    { label: "Health", text: healthText(detail.health) },
    { label: "Check", text: values?.check.join(" ") ?? "" },
    { label: "Check output", text: values?.check_output ?? "" },
    { label: "Limits", text: limitsText(detail) },
  ];
  const logs = badEnd(detail);
  return facts
    .filter((fact) => fact.text !== "")
    .map((fact) => ({
      ...fact,
      logs: logs && fact.label === "Ended",
      code: fact.label === "Command",
    }));
}

export function mountOf(mount: ContainerMount, values: RevealedValues | null) {
  const { kind, name, source, destination, read_only } = mount;
  const shown = values?.mounts.find((one) => one.destination === destination)?.source;
  return {
    source: name ?? (source === null ? DASH : (shown ?? MASK)),
    destination: destination ?? DASH,
    mode: `${kind ?? "mount"} · ${read_only ? "ro" : "rw"}`,
  };
}

/** The variables of Overview, with their values when the operator asked for them. */
export function variablesOf({ environment }: ContainerDetail, values: RevealedValues | null) {
  return environment.map(({ name, value }) => {
    if (values === null) return { name, value: value === null ? DASH : MASK };
    return { name, value: values.environment.find((one) => one.name === name)?.value ?? DASH };
  });
}

/** What the pane says instead of a container, or "". */
export function noticeOf(reply: DetailReply | OriginReply): string {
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

export function dotOf(state: ContainerState, health: string, code: number | null) {
  if (state === "running") return health === "Unhealthy" ? "warn" : "running";
  return code !== null && code !== 0 ? "failed" : "idle";
}
