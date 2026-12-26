/* ---------------------------------------------------------------------------
   Step 2 of the setup page, who can open Ralphy (ADR-0102 D7, amendment
   2026-12-17): no login, or a login with the authenticator code and an
   optional password. It calls the routes of the Security dialog and keeps
   nothing: the daemon owns the factors.

   The password is set before the authenticator app, because a password change
   ends the setup cookie and the page trades the setup code again (ADR-0102
   D4). "Require login" is not applied here: it logs the page off, so the page
   posts it after the setup ends.
   --------------------------------------------------------------------------- */
import { apiFetch, isRecord } from "./wb-api.ts";
import { UNREACHABLE, formInit, setupFetch } from "./wb-setup-code.ts";
import { wbQr } from "./wb-qr.ts";

/** The two answers to "Who can open Ralphy?". */
export type LoginChoice = "none" | "code";

/** What the operator typed and chose in step 2. */
export type SecurityDraft = {
  login: LoginChoice;
  /** An optional password: an empty field sets none. */
  password: string;
  confirm: string;
  passwordSet: boolean;
  /** The QR code of the pending authenticator seed; empty until it is shown. */
  qrHtml: string;
  code: string;
  totpSet: boolean;
};

export function newSecurityDraft(): SecurityDraft {
  return {
    login: "none",
    password: "",
    confirm: "",
    passwordSet: false,
    qrHtml: "",
    code: "",
    totpSet: false,
  };
}

/** The catalog code of a refusal of the setup gate (`setup_gate.rs`). */
const GATE_REFUSAL = "setup-code-required";

/** Whether `text`, the body of a refusal, is a refusal of the setup gate. */
function isGateRefusal(text: string) {
  try {
    const body: unknown = JSON.parse(text);
    const failure = isRecord(body) ? body["failure"] : undefined;
    return isRecord(failure) && failure["code"] === GATE_REFUSAL;
  } catch {
    return false;
  }
}

/** Why the daemon does not end the setup, from the body of a `409`; empty when it is done. */
export function conflictReason(text: string) {
  if (text === "") return "";
  const body: unknown = JSON.parse(text);
  return isRecord(body) ? String(body["message"]) : text;
}

/** The lead text of step 2; on the setup gate the login is needed. */
export function securityLead(gate: boolean) {
  if (!gate) {
    return (
      "Ralphy opens in a browser. Choose if the browser must log in first. " +
      "You can change this later in Security."
    );
  }
  return (
    "This computer is shared, so every browser must log in. " +
    "Add the authenticator app now. The password is optional."
  );
}

/** Whether the setup gate holds: while the login is required and not armed,
 * the daemon serves only the setup (ADR-0102 D6). A failed read says no. */
export async function gateHolds() {
  try {
    const r = await apiFetch("GET /api/setup");
    if (r.ok) return (await r.json()).gate;
    return r.status === 401 && isGateRefusal(await r.text());
  } catch {
    return false;
  }
}

/** Whether a password was typed and is still to be set. */
export function passwordWanted(d: SecurityDraft) {
  return d.login === "code" && !d.passwordSet && d.password.trim() !== "";
}

/** Whether the authenticator app still has to be added. */
export function totpWanted(d: SecurityDraft) {
  return d.login === "code" && !d.totpSet;
}

/** Whether `code` is the 6 digits an authenticator app shows. */
function sixDigits(code: string) {
  return /^\d{6}$/u.test(code.trim());
}

/** Whether the typed code is confirmed at once. Not on the setup gate: there the
 * password is set first (`applySecurity`), so Continue confirms the code. */
export function codeReady(d: SecurityDraft, gate: boolean) {
  return !gate && totpWanted(d) && sixDigits(d.code);
}

/** The first thing wrong with what the operator typed, or an empty text. */
export function securityProblem(d: SecurityDraft) {
  if (totpWanted(d)) {
    if (d.qrHtml === "") return "Show the QR code and scan it with the app.";
    if (!sixDigits(d.code)) return "Type the 6 digits the app shows.";
  }
  if (passwordWanted(d) && d.password !== d.confirm) {
    return "The two passwords are not the same.";
  }
  return "";
}

/** How the step ended: "No login" is the choice that skips it. */
export function securityOutcome(d: SecurityDraft) {
  return d.login === "code" ? "done" : "skipped";
}

/** Ask the daemon for a pending authenticator seed and draw its QR code. */
export async function showQrCode(d: SecurityDraft) {
  try {
    const r = await apiFetch("POST /api/security/totp/enroll");
    if (!r.ok) return "Ralphy could not make a QR code. Try again.";
    d.qrHtml = wbQr((await r.json()).uri);
    return "";
  } catch {
    return UNREACHABLE;
  }
}

async function savePassword(d: SecurityDraft) {
  const r = await apiFetch(
    "POST /api/security/password",
    formInit({ password: d.password.trim() }),
  );
  if (!r.ok) return (await r.text()) || "Ralphy could not set the password. Try again.";
  if (!(await r.json()).password_set) return "Ralphy did not set the password. Try again.";
  d.passwordSet = true;
  d.password = "";
  d.confirm = "";
  return "";
}

async function confirmTotp(d: SecurityDraft) {
  const r = await apiFetch("POST /api/security/totp/confirm", formInit({ code: d.code.trim() }));
  if (!r.ok || !(await r.json()).confirmed) {
    return "Wrong code. Type the code the app shows now.";
  }
  d.totpSet = true;
  d.qrHtml = "";
  d.code = "";
  return "";
}

/** Confirm the typed code now. Returns the reason it failed, or an empty text. */
export async function checkCode(d: SecurityDraft) {
  try {
    return await confirmTotp(d);
  } catch {
    return UNREACHABLE;
  }
}

/** Set what is wanted, the password first. Returns the reason it stopped, or
 * an empty text. A factor that is set stays set when a later one fails. On the
 * setup gate the confirm needs the setup cookie, which the password ended: the
 * setup read between them trades the code again. */
export async function applySecurity(d: SecurityDraft, gate = false) {
  try {
    const password = passwordWanted(d) ? await savePassword(d) : "";
    if (password !== "") return password;
    if (gate && d.passwordSet) await setupFetch("GET /api/setup");
    return totpWanted(d) ? await confirmTotp(d) : "";
  } catch {
    return UNREACHABLE;
  }
}
