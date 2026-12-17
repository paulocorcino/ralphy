/* ---------------------------------------------------------------------------
   Step 3 of the setup page, the first project (ADR-0102 D7). A project is
   added in the Add a project dialog, which the page opens and does not copy.
   The step is passed when the page reaches it and this daemon has a project
   (`GET /api/repos`); Back shows it again, with the project added.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import { sendWindow } from "./wb-events.ts";
import type { Group } from "./wb-fleet.ts";
import type { ProjectsStore } from "./wb-projects-store.ts";

/** The class of `body` while the page asks for a project: the dialog stacks
 * above the setup page (`styles/11-appended.css`). */
const ASKING = "setup-asks-project";

let asking = false;

/** The number of projects the daemon lists; 0 when it does not answer. */
export async function projectCount() {
  try {
    const r = await apiFetch("GET /api/repos");
    return r.ok ? (await r.json()).length : 0;
  } catch {
    return 0;
  }
}

/** Open the Add a project dialog. */
export function openAddProject() {
  sendWindow(window, "workbench:add-project-open");
}

/** Stack the dialogs above the setup page, or stop. */
export function stackDialogsAbove(on: boolean) {
  if (on === asking) return;
  asking = on;
  document.body.classList.toggle(ASKING, on);
}

/** What step 3 shows of the project the operator added. */
export type AddedProject = {
  key: string;
  name: string;
  path: string;
  branch: string;
  /** Where the project lives: this computer or a peer, with its system. */
  place: string;
  /** The Bootstrap icon of the system. */
  icon: string;
};

const SYSTEM_ICONS: Record<string, string> = {
  windows: "bi-windows",
  macos: "bi-apple",
  linux: "bi-terminal",
};

function placeText(store: ProjectsStore, group: Group) {
  const env = `${store.groupHostPrefix(group)}${group.environment}`;
  if (!group.local) return env;
  return env === "" ? "This computer" : `This computer · ${env}`;
}

/** The open project, else the first one, as a list of none or one for an `x-for`.
 * It reads the store, which lists the projects of the peers too. */
export function addedProjects(store: ProjectsStore): AddedProject[] {
  const rows = store.fleetGroups().flatMap((group) => group.rows.map((row) => ({ group, row })));
  const hit = rows.find(({ row }) => store.repoRef(row) === store.openSlug) ?? rows[0];
  if (hit === undefined) return [];
  const { group, row } = hit;
  const project = {
    key: store.repoRef(row),
    name: row.name,
    path: row.root ?? row.path,
    branch: row.branch,
    place: placeText(store, group),
    icon: SYSTEM_ICONS[store.osOf(group)] ?? "bi-display",
  };
  return [project];
}
