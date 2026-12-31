/* ---------------------------------------------------------------------------
   The authenticator app of the Security dialog: the setup of a new app and its
   confirm code, the removal, and the words for a refused code (ADR-0032 §C,
   amendment E).
   --------------------------------------------------------------------------- */
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { wbQr } from "./wb-qr.ts";
import { loseAccess, OPEN_AGAIN } from "./wb-security-state.ts";
import type { LoginKeeper } from "./wb-security-state.ts";

/** The fields of the dialog's form that hold a setup in progress. */
export type AppSetup = {
  secret: string;
  otpauthUri: string;
  qrHtml: string;
  pendingEnroll: boolean;
  confirmCode: string;
  totpError: string;
};

/** The members of the dialog that the authenticator app reads and calls. */
export type AppDialog = {
  $store: AlpineMagics["$store"];
  securityForm: AppSetup & { requireLoginError: string; stepUpError: string };
  securityOpen: boolean;
  appRemovalLocksOut: boolean;
  lockedOut: boolean;
  loginKeptBy: LoginKeeper;
  askFreshCode(label: string): Promise<string | null>;
  stepUpBody(fields: Record<string, string>, code: string): string;
  noteStepUpRefusal(r: Response): Promise<void>;
  lostAccess(r: Response): Promise<boolean>;
  toggleRequireLogin(): Promise<void>;
  hideState(why: string): void;
};

/** The words for a request that got no answer. */
export const NO_ANSWER = "The daemon did not answer. Try again.";

/** Drop the setup in progress, its one-time secret included. */
export function forgetSetup(form: AppSetup) {
  form.pendingEnroll = false;
  form.secret = "";
  form.otpauthUri = "";
  form.qrHtml = "";
  form.confirmCode = "";
  form.totpError = "";
}

// The words for a step-up refusal. `Retry-After` is the throttle (amendment
// §D), the same brake the login has.
export function stepUpRefusal(r: Response): string {
  if (r.status === 429) {
    const wait = (r.headers.get("Retry-After") ?? "") || "a few";
    return `Too many attempts — wait ${wait} s and try again.`;
  }
  if (r.status === 401) {
    return "Code rejected. Enter the current code from your authenticator app.";
  }
  if (r.status === 409) return "The login stays on. The line under “Login” says why.";
  return `The daemon refused (${r.status}).`;
}

/** Start the setup: a PENDING seed (mint-once), not armed until `confirmApp`
 * proves possession. */
export async function enrollApp(dialog: AppDialog) {
  const form = dialog.securityForm;
  form.requireLoginError = "";
  try {
    const r = await apiFetch("POST /api/security/totp/enroll");
    if (!r.ok) {
      form.requireLoginError = `The daemon refused (${r.status}).`;
      return;
    }
    const { uri } = await r.json();
    // The secret is not kept in a dialog that closed.
    if (!dialog.securityOpen) return;
    form.pendingEnroll = true;
    form.totpError = "";
    form.confirmCode = "";
    form.otpauthUri = uri;
    form.secret = (uri.split("secret=")[1] ?? "").split("&")[0] ?? "";
    form.qrHtml = wbQr(uri);
  } catch {
    form.requireLoginError = "Cannot reach the daemon. Try again.";
  }
}

/** Verify the code against the pending seed and arm it (ADR-0032 §C). */
export async function confirmApp(dialog: AppDialog) {
  const form = dialog.securityForm;
  const code = form.confirmCode.trim();
  if (code.length !== 6) return;
  try {
    const r = await apiFetch("POST /api/security/totp/confirm", {
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: "code=" + encodeURIComponent(code),
    });
    if (!r.ok) {
      if (await dialog.lostAccess(r)) return;
      form.totpError = r.status === 429 ? stepUpRefusal(r) : `The daemon refused (${r.status}).`;
      return;
    }
    if (!(await r.json()).confirmed) {
      form.totpError = "Wrong code. Enter the current code from your authenticator app.";
      return;
    }
    dialog.$store.connection.securityChanged({ totpEnrolled: true });
    forgetSetup(form);
    // The person asked for the login: the app was only the way to it.
    if (!dialog.$store.connection.security.requireLogin) await dialog.toggleRequireLogin();
  } catch {
    form.totpError = "Cannot reach the daemon. Try again.";
  }
}

/** Leave the setup: drop the pending seed on the daemon too. A pending seed
 * never gated anything, so the route asks for no code. */
export async function cancelAppSetup(dialog: AppDialog) {
  try {
    await fetch("/api/security/totp/revoke", {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: "",
    });
  } catch {}
  forgetSetup(dialog.securityForm);
}

const NAME_KEEPS_APP =
  "Ralphy has a public name, so the login stays on. To remove the name, run " +
  "“ralphy daemon install --no-allowed-host” on the computer that runs Ralphy. " +
  "Ralphy then also starts when you log in to that computer.";

/** Who can open Ralphy after the removal. The daemon says whether a browser still can. */
function removalMessage(dialog: AppDialog) {
  const { requireLogin } = dialog.$store.connection.security;
  if (dialog.appRemovalLocksOut) {
    return `The login turns off, and no browser can open Ralphy. ${OPEN_AGAIN}`;
  }
  if (requireLogin) return "The login turns off. Anyone who uses this computer can open Ralphy.";
  return "To turn the login on later, you must add an app again.";
}

/** Remove the app: the daemon deletes the live AND pending seeds. With a live
 * seed armed it costs a fresh code (step-up). */
export async function removeApp(dialog: AppDialog) {
  // A public name keeps the app (ADR-0032 amendment of 2026-12-26, V2).
  if (dialog.loginKeptBy === "public-name") {
    dialog.securityForm.stepUpError = NAME_KEEPS_APP;
    return;
  }
  const sure = await dialog.$store.modals.askConfirm({
    title: "Remove the authenticator app?",
    message: removalMessage(dialog),
    confirmLabel: "Remove app",
    danger: true,
  });
  if (!sure) return;
  dialog.securityForm.stepUpError = "";
  const code = await dialog.askFreshCode("remove the authenticator app");
  if (code === null) return;
  try {
    const r = await fetch("/api/security/totp/revoke", {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: dialog.stepUpBody({}, code),
    });
    if (!r.ok) {
      await dialog.noteStepUpRefusal(r);
      return;
    }
  } catch {
    dialog.securityForm.stepUpError = NO_ANSWER;
    return;
  }
  forgetSetup(dialog.securityForm);
  // The daemon turned the required login off with the seed.
  dialog.$store.connection.securityChanged({ totpEnrolled: false, requireLogin: false });
  if (dialog.appRemovalLocksOut) {
    loseAccess(dialog);
    return;
  }
  await dialog.$store.connection.probeSession();
}
