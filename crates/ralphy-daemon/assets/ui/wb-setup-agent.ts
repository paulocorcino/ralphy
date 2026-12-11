/* ---------------------------------------------------------------------------
   Step 4 of the setup page, the first agent, and the end of the setup
   (ADR-0102 D7). The agent list is the daemon's roster (`GET /api/agents`),
   the list the Consoles menu reads; the page keeps no copy of it. When the
   roster has no available agent, the step shows each reason and tells the
   operator to run `ralphy doctor`.

   The end: the daemon finishes the setup, then the ADE opens the first project
   and the chosen agent's console, then "Require login" is applied. It comes
   last because it logs this page off.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import type { AlpineMagics } from "./wb-alpine.ts";
import type { RosterRow } from "./wb-agents.ts";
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

/** Select the first project and open a console of `agent` there. */
export async function openFirstConsole(ade: AlpineMagics["$store"], agent: string) {
  const project = await firstProjectId();
  if (project === "") return;
  await ade.projects.loadRepos();
  ade.projects.followOpen(project);
  if (agent === "") return;
  ade.tabs.activate("consoles");
  WBConsole.open({ repo: project, agent, checkout: null });
}

/** Put the login gate on and show the ADE's login, as the Security dialog does. */
export async function applyRequireLogin(ade: AlpineMagics["$store"]) {
  const r = await fetch("/api/security/require-login", {
    method: "POST",
    ...formInit({ enable: "true" }),
  });
  if (!r.ok) return false;
  ade.connection.securityChanged({ policy: "session" });
  await ade.connection.logOff();
  return true;
}
