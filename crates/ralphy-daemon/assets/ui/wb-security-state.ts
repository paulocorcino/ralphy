/* ---------------------------------------------------------------------------
   The read behind the Security dialog: `GET /api/security/state`, what a
   refused read means for this browser, and why the login stays on.
   --------------------------------------------------------------------------- */
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import type { ApiResponse } from "./wb-api.ts";

/** The reply of the daemon to the read. */
type StateResponse = Extract<ApiResponse<"GET /api/security/state">, { ok: true }>;
type StateReply = Awaited<ReturnType<StateResponse["json"]>>;

/** What keeps the login on when nobody asks for it; `null` when "Off" turns it off. */
export type LoginKeeper = StateReply["login_kept_by"];

/** The members of the dialog that a read changes. */
export type StateDialog = {
  $store: AlpineMagics["$store"];
  stateRead: boolean;
  stateError: string;
  lockedOut: boolean;
  appRemovalLocksOut: boolean;
  loginKeptBy: LoginKeeper;
  hideState(why: string): void;
  closeSecurity(): void;
};

/** How to open Ralphy again when no browser can. */
export const OPEN_AGAIN =
  "To open it again, run “ralphy daemon setup”, then “ralphy daemon restart”, " +
  "on the computer that runs Ralphy. For a Ralphy in WSL, run them in WSL.";

/** Read the state of the login. `late` says that a newer read, or a close,
 * took the place of this one: its reply is then dropped. */
export async function readSecurityState(dialog: StateDialog, late: () => boolean) {
  try {
    const r = await apiFetch("GET /api/security/state");
    const reply = r.ok ? await r.json() : null;
    if (late()) return;
    if (reply !== null) showState(dialog, reply);
    else if (r.status === 401) await showNoAccess(dialog, late);
    else dialog.hideState(readFailed(`the daemon refused (${r.status})`));
  } catch {
    if (!late()) dialog.hideState(readFailed("the daemon did not answer"));
  }
}

function showState(dialog: StateDialog, s: StateReply) {
  dialog.$store.connection.securityChanged({
    tokenSet: s.token_set,
    passwordSet: s.password_set,
    totpEnrolled: s.totp_enrolled,
    requireLogin: s.require_login,
    remoteImages: s.remote_images,
    webContent: s.web_content,
  });
  dialog.appRemovalLocksOut = s.app_removal_locks_out;
  dialog.loginKeptBy = s.login_kept_by;
  dialog.lockedOut = false;
  dialog.stateRead = true;
  dialog.stateError = "";
}

// A 401: the login of this browser ended, and the login page then takes the
// place of the dialog. A daemon with no login page refuses the session read
// too, so `authed` stays, and only its own computer can open it again.
async function showNoAccess(dialog: StateDialog, late: () => boolean) {
  const { connection } = dialog.$store;
  await connection.probeSession();
  if (late()) return;
  if (connection.authed) {
    loseAccess(dialog);
  } else {
    dialog.lockedOut = false;
    dialog.closeSecurity();
  }
}

/** No browser can open Ralphy now. The way back stays on screen until a read
 * succeeds or the login page is there. */
export function loseAccess(dialog: Pick<StateDialog, "lockedOut" | "hideState">) {
  dialog.lockedOut = true;
  dialog.hideState("");
}

/** The line in the place of the controls: the way back, or `why`. */
export function hiddenStateText(lockedOut: boolean, why: string) {
  return lockedOut ? `This browser has no access to Ralphy now. ${OPEN_AGAIN}` : why;
}

function readFailed(cause: string) {
  return `Could not read the security settings: ${cause}.`;
}
