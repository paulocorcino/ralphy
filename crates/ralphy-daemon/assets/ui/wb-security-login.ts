/* ---------------------------------------------------------------------------
   The login of the Security dialog: the requests that put the login gate on
   or off (ADR-0032 §A), and what the dialog does after the daemon took one.
   --------------------------------------------------------------------------- */
import type { AlpineMagics } from "./wb-alpine.ts";

/** The members of the dialog that the login switch calls. */
export type LoginDialog = {
  $store: AlpineMagics["$store"];
  securityForm: { requireLoginError: string };
  stepUpBody(fields: Record<string, string>, code: string): string;
  noteStepUpRefusal(r: Response): void;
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
    dialog.noteStepUpRefusal(r);
    return;
  }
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

/** The security fact that the Login card reads. */
type LoginFact = AlpineMagics["$store"]["connection"]["security"];

/** Whether the login is on: asked for, or set by a network bind with an armed seed. */
export function loginOn(s: LoginFact) {
  return s.requireLogin || s.policy === "session";
}

/** Whether a network bind asks every browser to log in, which "No login" cannot lift. */
export function loginForced(s: LoginFact) {
  return s.policy === "session" && !s.requireLogin;
}

/** The line under the title of the Login card: who can open Ralphy now. */
export function loginNote(s: LoginFact) {
  if (loginForced(s)) {
    return "Ralphy is open to the network, so every browser must log in with the code.";
  }
  if (s.requireLogin) return "Every browser must log in with the code from the authenticator app.";
  if (!s.totpEnrolled) {
    return (
      "Anyone who uses this computer can open Ralphy. " +
      "Add the authenticator app to turn on the login."
    );
  }
  return "Anyone who uses this computer can open Ralphy.";
}
