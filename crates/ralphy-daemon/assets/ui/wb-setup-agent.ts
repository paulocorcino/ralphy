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

/** The rows that cannot start, each with the reason the roster gives. */
export function missingAgents(rows: RosterRow[]) {
  return rows
    .filter((row) => row.available !== true)
    .map((row) => ({ id: row.id, label: row.label ?? row.id, reason: row.reason ?? "" }));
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
  if (WBAgents.consoleIntent(row)) launchAgentConsole(ade, agent);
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
}
