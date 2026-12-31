/* ---------------------------------------------------------------------------
   The Security dialog: the daemon auth model (ADR-0032), an opt-in access
   token, an optional password, and TOTP whose secret is shown exactly once.

   `securityDialog` is the Alpine component `wbSecurityDialog`. It reaches
   `shell()` only through the names in `uses` (ADR-0073 D4). The security fact
   (`security`) and log off are the Alpine store `connection`
   (wb-connection-store.ts), because the boot, the login gate and log off read
   it too: the dialog reads it, and changes it only through
   `securityChanged`. The dialog opens on the `workbench:security-open` event,
   and log off closes it with the `workbench:log-off` event (ADR-0073 D5).

   `main.ts` registers it as `wbSecurityDialog` (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import {
  cancelAppSetup,
  confirmApp,
  enrollApp,
  forgetSetup,
  removeApp,
  NO_ANSWER,
  stepUpRefusal,
} from "./wb-security-app.ts";
import {
  afterRequireLogin,
  appShown,
  loginNote,
  loginOn,
  loginShown,
  passwordEndsLogins,
  postRequireLogin,
} from "./wb-security-login.ts";
import {
  canSavePassword,
  notePasswordRefusal,
  passwordBody,
  removePassword,
  savePassword,
} from "./wb-security-password.ts";
import { hiddenStateText, readSecurityState } from "./wb-security-state.ts";
import type { LoginKeeper } from "./wb-security-state.ts";
import { replaceToken } from "./wb-security-token.ts";

/** The change of a toggle: the checkbox, which the handler puts back in sync. */
type CheckboxChange = { target: HTMLInputElement | null };

// `:checked` won't re-sync when the bound value did not change.
function syncCheckbox(ev: CheckboxChange | undefined, checked: boolean) {
  if (ev?.target) ev.target.checked = checked;
}

export function securityDialog() {
  // Hands the step-up code back to the action that asked; out of Alpine's data.
  let stepUpResolve: ((code: string | null) => void) | null = null;
  // The number of the newest state read. Each close drops the open read too.
  let reads = 0;
  // Every `shell()` member this component's code or markup reads or calls.
  // `loadComponent` in ui-tests/harness.mjs fails on any other name, and the
  // type check fails on a name the code reads.
  return component([], {
    // Each password field has its own `x-if` on this, because the fields are flex children of
    // `.sec-actions` and a wrapper would become the flex item.
    securityOpen: false,
    // The dialog's own form state. The fact it shows is `security` in the store
    // `connection`.
    securityForm: {
      passwordDraft: "",
      passwordConfirm: "",
      passwordOpen: false, // the password fields are on screen
      // Set only in the moment after enrolling; the daemon shows it once.
      secret: "",
      otpauthUri: "",
      qrHtml: "",
      pendingEnroll: false, // QR shown, awaiting the confirm code (ADR-0032 §C)
      confirmCode: "",
      totpError: "",
      // A page keeps the image policy (`security.remoteImages`) it loaded
      // with, so a change asks for a reload.
      remoteImagesReload: false,
      // The enrolled password, typed once to change or remove it (step-up,
      // ADR-0032 amendment E). Never kept after the request.
      passwordCurrent: "",
      // The last step-up refusal, shown under the card that asked.
      stepUpError: "",
      // Why the login switch did not change, shown under it.
      requireLoginError: "",
      // Why each switch that loosens a policy did not change, shown under it.
      remoteImagesError: "",
      webContentError: "",
      // The token was replaced and no login ended with it, so the dialog says
      // where the new one is.
      tokenReplaced: false,
    },
    // The step-up prompt (ADR-0032 amendment E): lowering the auth posture —
    // rotating the token, lifting the login gate, revoking TOTP — costs a
    // fresh authenticator code once a seed is armed. One prompt serves all
    // three; `label` says which.
    stepUp: { open: false, code: "", label: "" },

    // The daemon answered a read since the dialog opened. Until then, and after
    // a failed read, no control shows. ADR-0070 D3 keeps an old value, marked as
    // not current; this dialog does not, because it changes protections, and a
    // choice made on an old value is worse than no choice.
    stateRead: false,
    // Why the controls are not there.
    stateError: "",
    // The daemon says that removing the authenticator app leaves every browser
    // without access.
    appRemovalLocksOut: false,
    // No browser can open Ralphy: the way back shows until a read succeeds.
    lockedOut: false,
    // What keeps the login on, so that "Off" cannot turn it off.
    loginKeptBy: null as LoginKeeper,

    openSecurity() {
      // A request of an earlier opening can have ended after its close.
      this.forgetForm();
      this.securityOpen = true;
      this.hideState("");
      return this.readState();
    },
    // The REAL daemon auth state. The newest read wins.
    readState() {
      reads += 1;
      const mine = reads;
      return readSecurityState(this, () => mine !== reads);
    },
    hideState(why: string) {
      this.stateRead = false;
      this.stateError = hiddenStateText(this.lockedOut, why);
    },
    stateLoading() {
      return !this.stateRead && this.stateError === "";
    },
    closeSecurity() {
      this.securityOpen = false;
      reads += 1;
      this.hideState("");
      this.forgetForm();
    },
    // Drop what was typed, the one-time secret, the code prompt and every
    // message. The pending seed survives server-side (mint-once).
    forgetForm() {
      forgetSetup(this.securityForm);
      this.closePassword();
      Object.assign(this.securityForm, {
        stepUpError: "",
        requireLoginError: "",
        remoteImagesError: "",
        webContentError: "",
        tokenReplaced: false,
      });
      this.cancelStepUp();
    },

    // Whether the daemon will demand a fresh code for a posture downgrade: a
    // live TOTP seed is armed. A pending (unconfirmed) enrolment never counts.
    stepUpNeeded() {
      return this.$store.connection.security.totpEnrolled;
    },
    // Ask the operator for the current 6-digit code before `label`. Resolves
    // to the code, to `""` when no seed is armed (nothing to ask), or to
    // `null` when they cancel. A question that was answered after the dialog
    // closed opens no prompt: the next person would see it.
    askFreshCode(label: string) {
      if (!this.securityOpen) return Promise.resolve(null);
      if (!this.stepUpNeeded()) return Promise.resolve("");
      this.cancelStepUp();
      this.securityForm.stepUpError = "";
      this.stepUp = { open: true, code: "", label };
      void this.$nextTick(() => document.querySelector<HTMLElement>(".step-up input")?.focus());
      return new Promise<string | null>((resolve) => {
        stepUpResolve = resolve;
      });
    },
    submitStepUp() {
      const code = this.stepUp.code.trim();
      if (code.length !== 6) return;
      const resolve = stepUpResolve;
      stepUpResolve = null;
      this.stepUp = { open: false, code: "", label: "" };
      resolve?.(code);
    },
    cancelStepUp() {
      const resolve = stepUpResolve;
      stepUpResolve = null;
      this.stepUp = { open: false, code: "", label: "" };
      resolve?.(null);
    },
    // The form body for a step-up-guarded mutation: the base fields plus the
    // code, only when there is one to send (the daemon treats an absent code
    // as "nothing armed", and a stray empty field would read as a wrong code).
    stepUpBody(fields: Record<string, string>, code: string) {
      const p = new URLSearchParams(fields);
      if (code) p.set("code", code);
      return p.toString();
    },
    // Turn a step-up refusal into the line under the card. `Retry-After` is
    // the throttle (amendment §D) — the same brake the login has.
    async noteStepUpRefusal(r: Response) {
      if (await this.lostAccess(r)) return;
      this.securityForm.stepUpError = stepUpRefusal(r);
    },
    // A 401 is a wrong code, or a login that ended in another browser. A 409
    // says that this dialog shows an old fact. The state read tells: true when
    // it took the controls away.
    async lostAccess(r: Response) {
      if (r.status !== 401 && r.status !== 409) return false;
      await this.readState();
      return !this.stateRead;
    },

    // The authenticator app (wb-security-app.ts).
    enrollTotp() {
      return enrollApp(this);
    },
    confirmTotp() {
      return confirmApp(this);
    },
    cancelEnroll() {
      return cancelAppSetup(this);
    },
    revokeTotp() {
      return removeApp(this);
    },

    // The password (wb-security-password.ts).
    passwordBody(pw: string) {
      return passwordBody(this, pw);
    },
    canSavePassword() {
      return canSavePassword(this);
    },
    passwordActionText() {
      return this.$store.connection.security.passwordSet ? "Change" : "Add password";
    },
    openPassword() {
      this.securityForm.passwordOpen = true;
    },
    closePassword() {
      this.securityForm.passwordOpen = false;
      this.securityForm.passwordCurrent = "";
      this.securityForm.passwordDraft = "";
      this.securityForm.passwordConfirm = "";
    },
    savePassword() {
      return savePassword(this);
    },
    clearPassword() {
      return removePassword(this);
    },
    notePasswordRefusal(r: Response) {
      return notePasswordRefusal(this, r);
    },
    remintToken() {
      return replaceToken(this);
    },

    loginNote() {
      return loginNote(this.$store.connection.security, this.loginKeptBy);
    },
    loginPressed(on: boolean) {
      return loginShown(this.$store.connection.security, this.securityForm.pendingEnroll) === on;
    },
    loginSegClass(on: boolean) {
      return this.loginPressed(on) ? "on" : "";
    },
    appShown() {
      return appShown(this.$store.connection.security, this.securityForm.pendingEnroll);
    },
    // The password belongs to a login that is on.
    passwordShown() {
      return loginOn(this.$store.connection.security) && !this.securityForm.pendingEnroll;
    },
    passwordFieldsShown() {
      return this.passwordShown() && this.securityForm.passwordOpen;
    },
    passwordEndsLogins() {
      return passwordEndsLogins(this.$store.connection.security);
    },
    passwordsDiffer() {
      const { passwordConfirm, passwordDraft } = this.securityForm;
      return passwordConfirm !== "" && passwordDraft !== passwordConfirm;
    },
    loginOffLocked() {
      return this.loginKeptBy !== null;
    },
    // A segment of the Login card. "On" with no app starts its setup, and
    // `confirmTotp` then turns the login on; "Off" during the setup leaves it.
    async chooseLogin(on: boolean) {
      if (this.loginPressed(on) || this.loginOffLocked()) return;
      if (this.securityForm.pendingEnroll) await this.cancelEnroll();
      else if (on && !this.$store.connection.security.totpEnrolled) await this.enrollTotp();
      else await this.toggleRequireLogin();
    },

    async toggleRequireLogin(ev?: CheckboxChange) {
      // Only meaningful once TOTP is enrolled; the server refuses (400) an
      // enable with no seed, the client guard just avoids the round-trip.
      const want = !this.$store.connection.security.requireLogin;
      this.securityForm.requireLoginError = "";
      if (want && !this.$store.connection.security.totpEnrolled) {
        this.$store.connection.securityChanged({ requireLogin: false });
        syncCheckbox(ev, false);
        this.securityForm.requireLoginError = "Add the authenticator app first.";
        return;
      }
      // Turning the gate OFF is the gate itself being lowered: it costs a
      // fresh code (step-up). Turning it on stays free.
      const code = want ? "" : await this.askFreshCode("turn login off");
      if (code === null) {
        syncCheckbox(ev, this.$store.connection.security.requireLogin);
        return;
      }
      const ok = await postRequireLogin(this, want, code);
      if (ok) this.$store.connection.securityChanged({ requireLogin: want });
      syncCheckbox(ev, this.$store.connection.security.requireLogin);
      if (!ok) return;
      await afterRequireLogin(this, want);
    },

    // One of the two switches that loosen a content policy. Turning it ON
    // costs a fresh code once a seed is armed; turning it off stays free.
    // True when the daemon took the change.
    async loosen(flag: Loosening, ev?: CheckboxChange) {
      const want = !this.$store.connection.security[flag];
      const { route, act, error } = LOOSENINGS[flag];
      this.securityForm[error] = "";
      const code = want ? await this.askFreshCode(act) : "";
      let ok = false;
      if (code !== null) {
        try {
          const r = await fetch(route, {
            method: "POST",
            headers: { "Content-Type": "application/x-www-form-urlencoded" },
            body: this.stepUpBody({ enable: String(want) }, code),
          });
          ok = r.ok;
          if (!ok) await this.noteLoosenRefusal(r, error);
        } catch {
          this.securityForm[error] = NO_ANSWER;
        }
      }
      if (ok) this.$store.connection.securityChanged({ [flag]: want });
      // `:checked` won't re-sync when the bound value did not change.
      if (ev?.target) ev.target.checked = this.$store.connection.security[flag];
      return ok;
    },

    async noteLoosenRefusal(r: Response, error: LoosenError) {
      if (await this.lostAccess(r)) return;
      this.securityForm[error] = stepUpRefusal(r);
      this.securityForm.stepUpError = stepUpRefusal(r);
    },

    async toggleRemoteImages(ev?: CheckboxChange) {
      // A page keeps the image policy it loaded with.
      if (await this.loosen("remoteImages", ev)) this.securityForm.remoteImagesReload = true;
    },

    async toggleWebContent(ev?: CheckboxChange) {
      await this.loosen("webContent", ev);
    },
  });
}

/** A switch of the dialog that loosens a content policy of the daemon. */
type Loosening = "remoteImages" | "webContent";

// Per switch: its route, the act the code prompt names, its refusal field.
type LoosenError = "remoteImagesError" | "webContentError";
const LOOSENINGS: Record<Loosening, { route: string; act: string; error: LoosenError }> = {
  remoteImages: {
    route: "/api/security/remote-images",
    act: "show remote images",
    error: "remoteImagesError",
  },
  webContent: {
    route: "/api/security/web-content",
    act: "load web content in pages with scripts",
    error: "webContentError",
  },
};

// `openFlag` is the path of the open flag that the dialog gives to `scrim()`.
// Code outside the component asks the modal stack with it (`modalOpen`), and
// never reads the flag (ADR-0073 D5).
export const WBSecurityDialog = { openFlag: "securityOpen" };
