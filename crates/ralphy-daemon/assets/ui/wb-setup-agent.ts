/* ---------------------------------------------------------------------------
   Step 4 of the setup page, the first agent, and the end of the setup
   (ADR-0102 D7). The agent list is the daemon's roster (`GET /api/agents`),
   the list the Consoles menu reads; the page keeps no copy of it. When the
   roster has no available agent, the step shows each reason and tells the
   operator to run `ralphy doctor`.

   The end: the daemon finishes the setup, then "Require login" is put on, then
   the ADE opens the first project and the chosen agent's console, then the ADE
   shows its login. A refusal of "Require login" keeps the page open.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import { WBAgents } from "./wb-agents.ts";
import type { RosterRow } from "./wb-agents.ts";
import { launchAgentConsole } from "./wb-console-menu.ts";
import { formInit } from "./wb-setup-code.ts";
import { markOf } from "./wb-consoles-view-mark.ts";
import type { RowMark } from "./wb-consoles-view-mark.ts";

/** What the step tells the operator when no agent is available. */
export const DOCTOR_HINT =
  "Run `ralphy doctor` in a terminal to see what to install and how to sign in. " +
  "You can finish the setup now and open an agent later.";

/** The roster rows; none when the daemon does not answer. */
export async function readAgents(): Promise<RosterRow[]> {
  try {
    const r = await apiFetch("GET /api/agents");
    return r.ok ? await r.json() : [];
  } catch {
    return [];
  }
}

export function availableAgents(rows: RosterRow[]) {
  return rows.filter((row) => row.available === true);
}

/** One tile of step 4: a roster row, its mark, and whether it is picked. */
export type AgentTile = {
  id: string;
  label: string;
  /** The roster's reason, shown as the tooltip of a tile that cannot start. */
  reason: string;
  mark: RowMark;
  status: string;
  cls: string;
  pressed: boolean;
  /** Not found: the tile is picked only through "Try anyway". */
  locked: boolean;
  tryShown: boolean;
};

/** The tiles of step 4: the agents that can start first, in roster order. */
export function agentTiles(rows: RosterRow[], picked: string): AgentTile[] {
  const ordered = [...availableAgents(rows), ...rows.filter((row) => row.available !== true)];
  return ordered.map((row) => {
    const locked = row.available !== true;
    const pressed = row.id === picked;
    return {
      id: row.id,
      label: row.label ?? row.id,
      reason: row.reason ?? "",
      mark: markOf(rows, row.id, false),
      status: tileStatus(locked, pressed),
      cls: [locked ? "missing" : "", pressed ? "picked" : ""].join(" ").trim(),
      pressed,
      locked,
      tryShown: locked && !pressed,
    };
  });
}

function tileStatus(locked: boolean, pressed: boolean) {
  if (!locked) return "Ready";
  return pressed ? "Will try" : "Not installed";
}

/** What step 4 says when the picked agent was not found; "" otherwise. */
export function tryNote(rows: RosterRow[], picked: string) {
  const row = rows.find((r) => r.id === picked);
  if (row === undefined || row.available === true) return "";
  const label = row.label ?? row.id;
  return (
    `Ralphy will try to open ${label}, but it did not find it on this computer. ` +
    `If the console does not start, check that ${label} opens in a new terminal.`
  );
}

/** The text of the last button of step 4: it names the agent it opens. */
export function finishText(rows: RosterRow[], picked: string) {
  const row = rows.find((r) => r.id === picked);
  return row === undefined ? "Finish" : `Open ${row.label ?? row.id}`;
}

/** The agent the step picks first: the first available one, or none. */
export function firstAgent(rows: RosterRow[]) {
  return availableAgents(rows)[0]?.id ?? "";
}

/** The id of the first project, or an empty text. */
async function firstProjectId() {
  try {
    const r = await apiFetch("GET /api/repos");
    return r.ok ? ((await r.json())[0]?.id ?? "") : "";
  } catch {
    return "";
  }
}

/** Select the first project and open a console of `agent` there, through the
 * path of the Consoles menu. */
export async function openFirstConsole(
  ade: AlpineMagics["$store"],
  agent: string,
  roster: RosterRow[],
) {
  const project = await firstProjectId();
  if (project === "") return;
  await ade.projects.loadRepos();
  ade.projects.followOpen(project);
  if (agent === "") return;
  const row = WBAgents.menuRows({ roster, openSlug: project }).find((r) => r.kind === agent);
  // The operator picked it, so an agent not found is tried, as the menu's "Try anyway" does.
  if (WBAgents.consoleIntent(row, { tryAnyway: true })) launchAgentConsole(ade, agent);
}

/** Put the login gate on. Returns the reason it did not, or an empty text. */
export async function postRequireLogin() {
  try {
    const r = await fetch("/api/security/require-login", {
      method: "POST",
      ...formInit({ enable: "true" }),
    });
    return r.ok ? "" : "Ralphy could not turn on the login. Try again.";
  } catch {
    return "Cannot reach the daemon. Try again.";
  }
}

/** Show the ADE's login, as the Security dialog does after it turns the gate on. */
export async function showLogin(ade: AlpineMagics["$store"]) {
  ade.connection.securityChanged({ policy: "session" });
  await ade.connection.logOff();
  // The page read the login before step 2 set a password: the daemon says now.
  await ade.connection.probeSession();
}
