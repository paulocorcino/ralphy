/* ---------------------------------------------------------------------------
   The operations of the detail pane of the Containers tab: which ones the
   state of a container offers, and the call of one (ADR-0105 D10); and whether a
   shell can be opened in it (D15).

   `wbContainersDetail` (`wb-containers-detail.ts`) has the buttons and keeps
   which operation runs.
   --------------------------------------------------------------------------- */
import type { ContainerState, DaemonContainers, OperationReply } from "./wb-containers-wire.d.ts";
import type { Selection } from "./wb-containers.ts";
import { WBFail } from "./wb-fail.ts";

export type Operation = "start" | "stop" | "restart";

/** A button of the header; `doing` is on the one whose operation runs. */
export type Action = { operation: Operation; label: string; icon: string; doing: boolean };

export const WORDS: Record<
  Operation,
  { label: string; doing: string; icon: string; failed: string }
> = {
  start: {
    label: "Start",
    doing: "Starting…",
    icon: "play",
    failed: "Could not start the container.",
  },
  stop: {
    label: "Stop",
    doing: "Stopping…",
    icon: "square",
    failed: "Could not stop the container.",
  },
  restart: {
    label: "Restart",
    doing: "Restarting…",
    icon: "rotate-cw",
    failed: "Could not restart the container.",
  },
};

const LEFT_STOPPED = "The container is stopped and did not start again.";
const OF_STOPPED: Operation[] = ["start"];
const OF_RUNNING: Operation[] = ["restart", "stop"];

export function offered(state: ContainerState): Operation[] {
  switch (state) {
    case "created":
    case "exited":
    case "stopped":
      return OF_STOPPED;
    case "running":
    case "paused":
    case "restarting":
      return OF_RUNNING;
    case "removing":
    case "dead":
    case "stopping":
    case "unknown":
      return [];
    default: {
      const other: never = state;
      return other;
    }
  }
}

/** The buttons for `state`. The state can change before the operation `doing` ends, and its
 * button stays until then. */
export function actionsOf(state: ContainerState | null, doing: Operation | null): Action[] {
  let shown = state === null ? [] : offered(state);
  if (doing !== null) shown = doing === "start" ? OF_STOPPED : OF_RUNNING;
  return shown.map((operation) => {
    const { label, doing: progress, icon } = WORDS[operation];
    const runs = operation === doing;
    return { operation, label: runs ? progress : label, icon, doing: runs };
  });
}

/** What the Shell button of a container says: `reason` is why it is disabled, or "". */
export type ShellButton = { shown: boolean; reason: string };

/** Why the program of the engine cannot be run, in one line, or "". `null` when the engine did
 * not say whether it can. */
export function programOf(
  daemons: readonly DaemonContainers[],
  daemon: string | null | undefined,
  engine: string | undefined,
): string | null {
  const row = daemons.find((one) => one.daemon === daemon);
  const offer = row?.engines.find(({ id }) => id !== null && id === engine)?.shell;
  if (offer === undefined) return null;
  return offer.state === "ready" ? "" : `${offer.program} is not installed on this computer.`;
}

/** The Shell button for `target`, by the last list. An engine that did not say whether it
 * can open one has no button. */
export function shellOf(
  target: Selection | null,
  state: ContainerState | null,
  daemons: readonly DaemonContainers[],
): ShellButton {
  const reason = programOf(daemons, target?.daemon, target?.engine);
  if (state !== "running" || reason === null) return { shown: false, reason: "" };
  return { shown: true, reason };
}

/** Why an operation was not done, and the words of the engine about it. */
export type NotDone = { cause: string; engineText: string };

/** Do `operation` on the container `target`: `null`, or why it was not done. */
export async function operate(
  target: Pick<Selection, "daemon" | "engine" | "id">,
  operation: Operation,
): Promise<NotDone | null> {
  const { daemon, engine, id } = target;
  const { failed } = WORDS[operation];
  // A peer that gave no answer may still do it: that is no "could not".
  const causeOf = (reply: OperationReply) => {
    const unknown = WBFail.codeOf(reply) === "containers-result-unknown";
    if (unknown) return WBFail.cause(reply, failed);
    return WBFail.failed(reply, reply.left_stopped === true ? LEFT_STOPPED : failed);
  };
  try {
    const payload = { daemon, engine, id };
    const reply = await window.WBDaemon.observe(`engine.container.${operation}`, payload);
    if (!WBFail.isError(reply)) return null;
    // A container that is gone is stopped, and the pane says that it was removed.
    const isGone = WBFail.codeOf(reply) === "containers-no-container";
    if (isGone && operation === "stop") return null;
    return { cause: causeOf(reply), engineText: reply.engine_text ?? "" };
  } catch {
    const cause = WBFail.failed({ status: "error", reason: WBFail.transport }, failed);
    return { cause, engineText: "" };
  }
}
