/* ---------------------------------------------------------------------------
   The optional password of the Security dialog: when it can be saved, and the
   requests that set, change and remove it (ADR-0032 §4, amendment E).
   --------------------------------------------------------------------------- */
import type { AlpineMagics } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { NO_ANSWER } from "./wb-security-app.ts";
import { afterPasswordChange } from "./wb-security-login.ts";

/** The members of the dialog that the password reads and calls. */
export type PasswordDialog = {
  $store: AlpineMagics["$store"];
  securityForm: {
    passwordDraft: string;
    passwordConfirm: string;
    passwordCurrent: string;
    stepUpError: string;
  };
  noteStepUpRefusal(r: Response): Promise<void>;
  lostAccess(r: Response): Promise<boolean>;
  closePassword(): void;
  closeSecurity(): void;
};

// The `/api/security/password` body: the new password (empty = remove) and,
// once one is enrolled, the current one, which the daemon demands before it
// changes or removes the factor. `password` is ALWAYS present: an absent field
// is a 400, never a clear.
export function passwordBody(dialog: PasswordDialog, pw: string) {
  const p = new URLSearchParams({ password: pw });
  if (dialog.$store.connection.security.passwordSet) {
    p.set("current", dialog.securityForm.passwordCurrent);
  }
  return p.toString();
}

// A matching confirmation is required before the value ever leaves the field.
export function canSavePassword(dialog: PasswordDialog) {
  const form = dialog.securityForm;
  const needsCurrent = dialog.$store.connection.security.passwordSet && form.passwordCurrent === "";
  const confirmed = form.passwordDraft === form.passwordConfirm;
  return form.passwordDraft.trim() !== "" && confirmed && !needsCurrent;
}

export async function savePassword(dialog: PasswordDialog) {
  if (!canSavePassword(dialog)) return;
  const pw = dialog.securityForm.passwordDraft.trim();
  dialog.securityForm.stepUpError = "";
  try {
    const r = await apiFetch("POST /api/security/password", {
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: passwordBody(dialog, pw),
    });
    if (!r.ok) {
      await notePasswordRefusal(dialog, r);
      return;
    }
    const { password_set: passwordSet } = await r.json();
    dialog.$store.connection.securityChanged({ passwordSet });
  } catch {
    dialog.securityForm.stepUpError = NO_ANSWER;
    return;
  } finally {
    dialog.securityForm.passwordCurrent = "";
  }
  dialog.closePassword();
  await afterPasswordChange(dialog);
}

export async function removePassword(dialog: PasswordDialog) {
  const form = dialog.securityForm;
  if (dialog.$store.connection.security.passwordSet && !form.passwordCurrent) return;
  form.stepUpError = "";
  try {
    const r = await fetch("/api/security/password", {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: passwordBody(dialog, ""),
    });
    if (!r.ok) {
      await notePasswordRefusal(dialog, r);
      return;
    }
  } catch {
    dialog.securityForm.stepUpError = NO_ANSWER;
    return;
  } finally {
    form.passwordCurrent = "";
  }
  dialog.$store.connection.securityChanged({ passwordSet: false });
  dialog.closePassword();
  await afterPasswordChange(dialog);
}

export async function notePasswordRefusal(dialog: PasswordDialog, r: Response) {
  if (r.status !== 401) await dialog.noteStepUpRefusal(r);
  else if (!(await dialog.lostAccess(r))) {
    dialog.securityForm.stepUpError = "Current password rejected.";
  }
}
