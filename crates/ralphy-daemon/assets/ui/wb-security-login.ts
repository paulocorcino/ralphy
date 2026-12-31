/* ---------------------------------------------------------------------------
   The login of the Security dialog: the requests that put the login gate on
   or off (ADR-0032 §A), and what the dialog does after the daemon took one.
   --------------------------------------------------------------------------- */
import type { AlpineMagics } from "./wb-alpine.ts";
import type { LoginKeeper } from "./wb-security-state.ts";

/** The members of the dialog that the login switch calls. */
export type LoginDialog = {
  $store: AlpineMagics["$store"];
  securityForm: { requireLoginError: string };
  stepUpBody(fields: Record<string, string>, code: string): string;
  noteStepUpRefusal(r: Response): Promise<void>;
  lostAccess(r: Response): Promise<boolean>;
  closeSecurity(): void;
};

// Ask the daemon to put the login gate on or off. True when it did. A refusal
// to lift the gate is a step-up refusal; any other failure is said under the
// switch.
export async function postRequireLogin(dialog: LoginDialog, want: boolean, code: string) {
  try {
    const r = await fetch("/api/security/require-login", {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: dialog.stepUpBody({ enable: String(want) }, code),
    });
    if (!r.ok) await noteLoginRefusal(dialog, want, r);
    return r.ok;
  } catch {
    dialog.securityForm.requireLoginError = "Cannot reach the daemon. Try again.";
    return false;
  }
}

async function noteLoginRefusal(dialog: LoginDialog, want: boolean, r: Response) {
  if (!want) {
    await dialog.noteStepUpRefusal(r);
    return;
  }
  if (await dialog.lostAccess(r)) return;
  // A 400 says which secret does not open.
  const reason = r.status === 400 ? await r.text() : "";
  dialog.securityForm.requireLoginError = reason || `The daemon refused (${r.status}).`;
}

// What follows a change of the gate that the daemon took.
export async function afterRequireLogin(dialog: LoginDialog, want: boolean) {
  if (want) {
    // The gate applies to THIS bind, loopback included (ADR-0032 §A); the
    // daemon invalidated sessions, so drop to the login screen.
    dialog.$store.connection.securityChanged({ policy: "session" });
    dialog.closeSecurity();
    void dialog.$store.connection.logOff();
  } else {
    // Gate lifted — re-sync authed/policy from the server.
    await dialog.$store.connection.probeSession();
  }
}

/** Whether a changed password ends this login: a daemon with no login has none to end. */
export function passwordEndsLogins(s: LoginFact) {
  return s.policy === "session";
}

// The daemon ended every login with the password: go to the login page. The
// second read tells that page whether it still asks for a password.
export async function afterPasswordChange(dialog: Pick<LoginDialog, "$store" | "closeSecurity">) {
  const { connection } = dialog.$store;
  if (!passwordEndsLogins(connection.security)) return;
  dialog.closeSecurity();
  await connection.logOff();
  await connection.probeSession();
}

/** The security fact that the Login card reads. */
type LoginFact = AlpineMagics["$store"]["connection"]["security"];

/** Whether the login is on: asked for, or set by a network bind with an armed seed. */
export function loginOn(s: LoginFact) {
  return s.requireLogin || s.policy === "session";
}

/** Whether the app's row shows. A linked app stays with the login off, and its
 * code is still asked, so the person can remove it. */
export function appShown(s: LoginFact, settingUp: boolean) {
  return !settingUp && (loginOn(s) || s.totpEnrolled);
}

/** Whether the card shows "On": the login is on, or its setup is open. */
export function loginShown(s: LoginFact, settingUp: boolean) {
  return loginOn(s) || settingUp;
}

const KEPT_NOTE = {
  "public-name": "Ralphy has a public name, so the login stays on.",
  "access-token": "Ralphy asks for an access token, so every browser must log in with the code.",
};

/** The line under the title of the Login card: who can open Ralphy now, and why
 * "Off" cannot be chosen. */
export function loginNote(s: LoginFact, keptBy: LoginKeeper) {
  if (keptBy !== null) return KEPT_NOTE[keptBy];
  if (s.requireLogin) return "Every browser must log in with a code.";
  return "Anyone who uses this computer can open Ralphy.";
}
