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
    if (!r.ok) noteLoginRefusal(dialog, want, r);
    return r.ok;
  } catch {
    dialog.securityForm.requireLoginError = "Cannot reach the daemon. Try again.";
    return false;
  }
}

function noteLoginRefusal(dialog: LoginDialog, want: boolean, r: Response) {
  if (want) dialog.securityForm.requireLoginError = `The daemon refused (${r.status}).`;
  else dialog.noteStepUpRefusal(r);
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
