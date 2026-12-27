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
} from "./wb-containers-wire.d.ts";
import { memorySize } from "./wb-machine-load.ts";
import { DASH } from "./wb-machine-reason.ts";
import { fullTime } from "./wb-time.ts";

export const MASK = "••••••••";
/** A container that ends this soon after its start did not work. */
const SOON_S = 10;

/** `logs`: the row has a button that opens the log. */
export type Fact = { label: string; text: string; logs: boolean };

export const word = (text: string) => text.slice(0, 1).toUpperCase() + text.slice(1);

const when = (seconds: number | null) => (seconds === null ? "" : fullTime(seconds * 1000));

export const joined = (...parts: string[]) => parts.filter((part) => part !== "").join(" · ");

function commandText({ command }: ContainerDetail): string {
  if (command === null) return DASH;
  return command.arguments === null ? command.program : `${command.program} ${MASK}`;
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
  const logs = badEnd(detail);
  return facts
    .filter((fact) => fact.text !== "")
    .map((fact) => ({ ...fact, logs: logs && fact.label === "Ended" }));
}

export function mountOf({ kind, name, source, destination, read_only }: ContainerMount) {
  return {
    source: name ?? (source === null ? DASH : MASK),
    destination: destination ?? DASH,
    mode: `${kind ?? "mount"} · ${read_only ? "ro" : "rw"}`,
  };
}

/** What the pane says instead of a container, or "". */
export function noticeOf(reply: DetailReply): string {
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
