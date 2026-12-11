/* ---------------------------------------------------------------------------
   Step 3 of the setup page, the first project (ADR-0102 D7). The project list
   is `GET /api/repos`; a project is added in the Add a project dialog, which
   the page opens and does not copy. The step is not shown when a project
   exists.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import { sendWindow } from "./wb-events.ts";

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
