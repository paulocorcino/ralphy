/* ---------------------------------------------------------------------------
   The rows of the Consoles view: the desk windows of the open project, in
   desk order, each joined to its session row by the desk record. A window
   with no running process stays, as `exited`, until it is closed.
   --------------------------------------------------------------------------- */
import { WBConsoleName } from "./wb-console-name.ts";
import { WBProject } from "./wb-project.ts";
import { tokensLabel } from "./wb-runs-tokens.ts";

/** A window as `WBConsole.list()` answers it. */
export type DeskWindow = {
  id: string;
  agent: string;
  name: string | null;
  repo: string | null;
  kind: string;
  running: boolean;
};

/** One row of the view. `dot` is a class of `.dot`; `worktree` is "" on `primary`.
 * `name` has no agent tag, since the mark shows the agent; `title` has it. */
export type ConsoleRow = {
  id: string;
  name: string;
  title: string;
  worktree: string;
  /** The model and the current tool, joined; "" when the agent sent none. */
  facts: string;
  exited: boolean;
  /** The class of the row: `exited` dims it. */
  cls: string;
  dot: string;
};

/** The class of a row's dot: a plain console is live while it runs, and an
 * agent shows the dot of its state. */
function dotOf(win: DeskWindow, session: HostedSession | undefined) {
  if (!win.running) return "";
  if (win.kind === "console") return "live";
  const state = WBProject.agentDotOf(session?.agent_state).state;
  if (state === "working") return "live";
  return state === "waiting" || state === "silent" ? state : "";
}

/** "$0.02", "Under $0.01", or "" when the cost is not known. */
function costLabel(cost: number | undefined) {
  if (cost === undefined) return "";
  return cost < 0.01 ? "Under $0.01" : `$${cost.toFixed(2)}`;
}

/** The model and the current tool of the agent, when it sent them, then the
 * tokens and the cost of its session. */
function factsOf(session: HostedSession | undefined) {
  const { model, tool } = session?.agent_state ?? {};
  const usage = session?.usage;
  const spent = usage
    ? [tokensLabel([{ phase: "", ...usage.tokens }]), costLabel(usage.cost_usd)]
    : [];
  return [model, tool, ...spent].filter((part) => part !== undefined && part !== "").join(" · ");
}

/** The consoles of the repo ref `openRef`, in the order of `windows`. */
export function consoleRows(input: {
  windows: readonly DeskWindow[];
  sessions: readonly HostedSession[] | null | undefined;
  openRef: string | null;
}): ConsoleRow[] {
  const { windows, sessions, openRef } = input;
  return windows
    .filter((win) => openRef !== null && win.repo === openRef)
    .map((win) => {
      const session = (sessions ?? []).find((s) => s.record === win.id);
      return {
        id: win.id,
        name: win.name ?? "",
        title: WBConsoleName.consoleLabel(win.name ?? "", win.agent),
        worktree: session?.checkout ?? "",
        facts: factsOf(session),
        exited: !win.running,
        cls: win.running ? "" : "exited",
        dot: dotOf(win, session),
      };
    });
}
