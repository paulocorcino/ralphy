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
import { apiFetch } from "./wb-api.ts";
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
  loginForced,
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

/** The change of a toggle: the checkbox, which the handler puts back in sync. */
type CheckboxChange = { target: HTMLInputElement | null };

// `:checked` won't re-sync when the bound value did not change.
function syncCheckbox(ev: CheckboxChange | undefined, checked: boolean) {
  if (ev?.target) ev.target.checked = checked;
}

export function securityDialog() {
  // Hands the step-up code back to the action that asked; out of Alpine's data.
  let stepUpResolve: ((code: string | null) => void) | null = null;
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
    },
    // The step-up prompt (ADR-0032 amendment E): lowering the auth posture —
    // rotating the token, lifting the login gate, revoking TOTP — costs a
    // fresh authenticator code once a seed is armed. One prompt serves all
    // three; `label` says which.
    stepUp: { open: false, code: "", label: "" },

    // The daemon answered the last read. Until then, and after a failed read,
    // no control shows, because its value is not known (ADR-0070 D3).
    stateRead: false,
    // Why the controls are not there.
    stateError: "",
    // The daemon says that removing the authenticator app leaves every browser
    // without access.
    appRemovalLocksOut: false,

    openSecurity() {
      this.securityOpen = true;
      return this.readState();
    },
    // The REAL daemon auth state.
    async readState() {
      try {
        const r = await apiFetch("GET /api/security/state");
        if (!r.ok) {
          this.hideState(readFailed(`the daemon refused (${r.status})`));
          return;
        }
        const s = await r.json();
        this.$store.connection.securityChanged({
          tokenSet: s.token_set,
          passwordSet: s.password_set,
          totpEnrolled: s.totp_enrolled,
          requireLogin: s.require_login,
          remoteImages: s.remote_images,
          webContent: s.web_content,
        });
        this.appRemovalLocksOut = s.app_removal_locks_out;
        this.stateRead = true;
        this.stateError = "";
      } catch {
        this.hideState(readFailed("the daemon did not answer"));
      }
    },
    hideState(why: string) {
      this.stateRead = false;
      this.stateError = why;
    },
    stateLoading() {
      return !this.stateRead && this.stateError === "";
    },
    closeSecurity() {
      this.securityOpen = false;
      // Drop the one-time secret when leaving. The pending seed survives
      // server-side (mint-once).
      forgetSetup(this.securityForm);
      this.closePassword();
      this.securityForm.stepUpError = "";
      this.securityForm.requireLoginError = "";
      this.cancelStepUp();
    },

    // Whether the daemon will demand a fresh code for a posture downgrade: a
    // live TOTP seed is armed. A pending (unconfirmed) enrolment never counts.
    stepUpNeeded() {
      return this.$store.connection.security.totpEnrolled;
    },
    // Ask the operator for the current 6-digit code before `label`. Resolves
    // to the code, to `""` when no seed is armed (nothing to ask), or to
    // `null` when they cancel.
    askFreshCode(label: string) {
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
    noteStepUpRefusal(r: Response) {
      this.securityForm.stepUpError = stepUpRefusal(r);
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
      notePasswordRefusal(this, r);
    },
    async remintToken() {
      // Rotates the token AND bumps the session epoch (ADR-0032 amendment §B):
      // every cookie, this browser's included, is invalidated IMMEDIATELY.
      // Costs a fresh code once TOTP is armed (step-up): the session must not
      // be able to rotate the key it rides on.
      const sure = await this.$store.modals.askConfirm({
        title: "Replace the access token?",
        message: "The old token stops working. Every browser that logged in must log in again.",
        confirmLabel: "Replace token",
        danger: true,
      });
      if (!sure) return;
      this.securityForm.stepUpError = "";
      const code = await this.askFreshCode("replace the access token");
      if (code === null) return;
      try {
        const r = await fetch("/api/security/token/remint", {
          method: "POST",
          headers: { "Content-Type": "application/x-www-form-urlencoded" },
          body: this.stepUpBody({}, code),
        });
        if (!r.ok) {
          this.noteStepUpRefusal(r);
          return;
        }
      } catch {
        this.securityForm.stepUpError = NO_ANSWER;
        return;
      }
      if (this.$store.connection.security.policy === "session") {
        void this.$store.connection.logOff();
      }
    },

    loginNote() {
      return loginNote(this.$store.connection.security);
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
      return loginForced(this.$store.connection.security);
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
          if (!ok) this.securityForm[error] = stepUpRefusal(r);
          if (!ok) this.noteStepUpRefusal(r);
        } catch {
          this.securityForm[error] = NO_ANSWER;
        }
      }
      if (ok) this.$store.connection.securityChanged({ [flag]: want });
      // `:checked` won't re-sync when the bound value did not change.
      if (ev?.target) ev.target.checked = this.$store.connection.security[flag];
      return ok;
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

/** Why the settings are not on screen. */
function readFailed(cause: string) {
  return `Could not read the security settings: ${cause}.`;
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
