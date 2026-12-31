/* ---------------------------------------------------------------------------
   The setup page of the first-run setup (ADR-0102 D5, D7): a full page over
   the ADE, with the step indicator and one step at a time. The setup state
   has one owner, the daemon store; the page reads it from the setup routes
   and keeps no copy.

   The page opens from the setup link (`#setup=<code>`), from an address that
   asks for the setup with no code, from any page load while the setup is
   pending, and from `workbench:setup-open`. With no code, the daemon gives
   the setup cookie to a page its bind policy admits; on the setup gate it
   refuses, and the page asks for the setup code.
   After step 4 the daemon finishes the setup and the page opens the ADE.

   On the setup gate (ADR-0102 D6, D7) step 2 arms the login, and the page
   goes on after `workbench:logged-in`.

   `main.ts` registers it as `wbSetup`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { sendWindow } from "./wb-events.ts";
import { readSetupStatus } from "./wb-setup-bar.ts";
import type { SetupState } from "./wb-api.ts";
import {
  UNREACHABLE,
  asksForSetup,
  forgetSetupCode,
  formInit,
  readSetupFragment,
  setupFetch,
  tradeRefusal,
  tradeSetupCode,
} from "./wb-setup-code.ts";
import {
  applySecurity,
  checkCode,
  codeReady,
  gateHolds,
  conflictReason,
  newSecurityDraft,
  securityOutcome,
  securityLead,
  securityProblem,
  showQrCode,
  totpWanted,
} from "./wb-setup-security.ts";
import type { RosterRow } from "./wb-agents.ts";
import type { LoginChoice } from "./wb-setup-security.ts";
import { paintMark } from "./wb-consoles-view-mark.ts";
import {
  DOCTOR_HINT,
  agentTiles,
  availableAgents,
  finishText,
  firstAgent,
  openFirstConsole,
  postRequireLogin,
  readAgents,
  showLogin,
  tryNote,
} from "./wb-setup-agent.ts";
import {
  addedProjects,
  openAddProject,
  projectCount,
  stackDialogsAbove,
} from "./wb-setup-project.ts";
import {
  SETUP_AVATARS,
  STEP_KEYS,
  STEP_NAMES,
  backShown,
  firstOpenStep,
} from "./wb-setup-steps.ts";
import { NAME_RULE, nameProblem } from "./wb-setup-name.ts";

type View = "closed" | "code" | "step" | "login";
const CLOSED: View = "closed";

export function wbSetup() {
  // It reads no `shell()` member.
  return component([], {
    view: CLOSED,
    /** The step shown, from 1. */
    step: 1,
    name: "",
    nameRule: NAME_RULE,
    /** The index of the picked avatar in `SETUP_AVATARS`. */
    avatar: 0,
    avatars: SETUP_AVATARS,
    /** What step 2 holds; the daemon owns the factors. */
    security: newSecurityDraft(),
    /** The setup gate held when the page opened: the login is armed in step 2. */
    gate: false,
    /** The daemon has finished the setup; only "Require login" may be left. */
    ended: false,
    /** The roster rows step 4 shows, and the id of the agent it picked. */
    agents: [] as RosterRow[],
    agent: "",
    /** The setup code the operator types. It is emptied when it is sent. */
    codeInput: "",
    error: "",
    busy: false,

    init() {
      window.addEventListener("workbench:setup-open", () => void this.openSetup());
      window.addEventListener("workbench:auth-read", () => void this.askOnGate());
      window.addEventListener("workbench:logged-in", () => void this.resumeAfterLogin());
      window.addEventListener("workbench:setup-reread", () => void this.closeWhenDone());
      return this.start();
    },

    /** Open the setup when the setup gate holds: the daemon serves nothing else. */
    async askOnGate() {
      if (this.view === CLOSED && (await gateHolds())) await this.openSetup();
    },

    /** Close when another page ended the setup; not while this page ends it. */
    async closeWhenDone() {
      const waits = () => this.pageShown() && !this.busy && !this.ended;
      if (waits() && (await readSetupStatus())?.pending === false && waits()) this.close();
    },

    /** After the login step 2 armed, record step 2; the post trades the code again. */
    async resumeAfterLogin() {
      if (this.view !== "login") return;
      this.view = "step";
      await this.send(() => this.markStep(securityOutcome(this.security)));
    },

    async start() {
      const asked = asksForSetup(window.location.hash);
      const code = readSetupFragment(window.location, window.history);
      if (code !== null) await this.trade(code);
      else if (asked || (await readSetupStatus())?.pending === true) await this.openSetup();
    },

    /** Show the setup when this browser has a setup cookie, else ask for the code. */
    async openSetup() {
      try {
        const r = await setupFetch("GET /api/setup");
        if (r.ok) {
          const state = await r.json();
          await this.showState(state, state.gate);
        } else if (r.status === 401) this.askForCode("");
      } catch {
        this.askForCode(UNREACHABLE);
      }
    },

    async trade(code: string) {
      this.busy = true;
      try {
        const r = await tradeSetupCode(code);
        if (r.ok) {
          await this.showState(await r.json(), await gateHolds());
          // The cookie is set: the bar of this page can hide.
          sendWindow(window, "workbench:setup-reread");
        } else if (r.status === 409) this.close();
        else this.askForCode(tradeRefusal(r.status));
      } catch {
        this.askForCode(UNREACHABLE);
      } finally {
        this.busy = false;
      }
    },

    askForCode(error: string) {
      this.view = "code";
      this.error = error;
    },

    /** Show `state`; `gate` says the setup gate holds, so the login is armed in step 2. */
    async showState(state: SetupState, gate = false) {
      if (state.status === "done") {
        this.close();
        return;
      }
      if (gate) {
        this.gate = true;
        this.security.login = "code";
      }
      // Before the step shows: a late reply would replace a typed name.
      await this.readIdentity();
      this.view = "step";
      this.error = "";
      await this.goTo(firstOpenStep(state, gate));
    },

    /** Show step `step`; past the last step the setup ends. Forward, step 3 may be passed. */
    async goTo(step: number, forward = true) {
      this.step = step;
      this.error = "";
      stackDialogsAbove(step === 3);
      if (step > STEP_NAMES.length) await this.finish();
      else if (step === 3 && forward) await this.enterProject();
      else if (step === 4) await this.enterAgent();
    },

    async enterAgent() {
      this.agents = await readAgents();
      this.agent = firstAgent(this.agents);
    },

    /** End the setup: the daemon finishes it, "Require login" is put on, the
     * ADE opens the first project and the chosen agent, then shows its login.
     * A refusal of "Require login" keeps the page open with the reason. */
    async finish() {
      if (!this.ended) {
        const r = await setupFetch("POST /api/setup/finish");
        if (await this.refused(r)) return;
        this.ended = true;
        forgetSetupCode();
      }
      const arm = this.security.login === "code" && !this.gate;
      if (arm) {
        const failure = await postRequireLogin();
        if (failure !== "") {
          this.error = failure;
          return;
        }
      }
      this.close();
      try {
        await openFirstConsole(this.$store, this.agent, this.agents);
      } finally {
        if (arm) await showLogin(this.$store);
      }
    },

    async enterProject() {
      if ((await projectCount()) > 0) await this.markStep("done");
    },

    /** Fill step 1 with the daemon's name and avatar. */
    async readIdentity() {
      try {
        const r = await apiFetch("GET /api/identity");
        if (!r.ok) return;
        const id = await r.json();
        if (this.view === "step") return;
        this.name = id.name;
        this.avatar = Math.max(0, SETUP_AVATARS.indexOf(id.avatar));
      } catch {
        // The field stays empty, and the operator types a name.
      }
    },

    close() {
      forgetSetupCode();
      stackDialogsAbove(false);
      this.view = "closed";
      this.error = "";
      sendWindow(window, "workbench:setup-reread");
    },

    submit() {
      return this.view === "code" ? this.submitCode() : this.continueStep();
    },

    async submitCode() {
      const code = this.codeInput.trim();
      this.codeInput = "";
      if (code === "") return;
      await this.trade(code);
    },

    continueStep() {
      this.error = "";
      switch (this.step) {
        case 1:
          return this.continueName();
        case 2:
          return this.continueSecurity();
        case 3:
          return this.continueProject();
        default:
          return this.continueAgent();
      }
    },

    async continueAgent() {
      if (this.ended) return this.send(() => this.finish());
      await this.send(() => this.markStep(this.agent === "" ? "skipped" : "done"));
    },

    async continueName() {
      if (nameProblem(this.name) !== "") return;
      const fields = { name: this.name.trim(), avatar: String(this.avatar) };
      await this.send(async () => {
        const r = await setupFetch("POST /api/setup/identity", formInit(fields));
        if (await this.refused(r)) return;
        void this.$store.connection.loadIdentity();
        await this.markStep("done");
      });
    },

    async continueSecurity() {
      const problem = securityProblem(this.security);
      if (problem !== "") {
        this.error = problem;
        return;
      }
      await this.send(async () => {
        const failure = await applySecurity(this.security, this.gate);
        if (failure !== "") this.error = failure;
        else if (this.gate) await this.signInFirst();
        else await this.markStep(securityOutcome(this.security));
      });
    },

    async signInFirst() {
      this.view = "login";
      this.$store.connection.securityChanged({ passwordSet: this.security.passwordSet });
      await showLogin(this.$store);
    },

    async continueProject() {
      await this.send(async () => {
        if (!this.noProjectAdded() || (await projectCount()) > 0) await this.markStep("done");
        else this.error = "Add a project, or skip this step.";
      });
    },

    skipStep() {
      this.error = "";
      if (this.step === 4) this.agent = "";
      return this.send(() => this.markStep("skipped"));
    },

    /** Record the outcome of the step shown, then show the next one. */
    async markStep(outcome: "done" | "skipped") {
      const step = STEP_KEYS[this.step - 1] ?? "agent";
      const r = await setupFetch("POST /api/setup/step", formInit({ step, outcome }));
      if (await this.refused(r)) return;
      await this.goTo(this.step + 1);
    },

    async showQr() {
      this.error = await showQrCode(this.security);
    },
    /** The 6th digit confirms the code at once, as Continue would. */
    async codeTyped() {
      if (this.busy || !codeReady(this.security, this.gate)) return;
      await this.send(async () => {
        this.error = await checkCode(this.security);
      });
    },
    addProject() {
      openAddProject();
    },
    addedProjects() {
      return addedProjects(this.$store.projects);
    },
    noProjectAdded() {
      return this.addedProjects().length === 0;
    },
    async back() {
      if (backShown(this.step, this.gate, this.ended)) await this.goTo(this.step - 1, false);
    },

    async send(work: () => Promise<void>) {
      this.busy = true;
      try {
        await work();
      } catch {
        this.error = UNREACHABLE;
      } finally {
        this.busy = false;
      }
    },

    /** Whether `r` is a refusal; the page shows what it means. */
    async refused(r: Response) {
      if (r.ok) return false;
      if (r.status === 401) this.askForCode("Type the setup code again.");
      else if (r.status === 409) {
        // With no text, the setup is done already.
        this.error = conflictReason(await r.text());
        if (this.error === "") this.close();
      } else if (r.status === 400) this.error = (await r.text()) || "Pick one of the avatars.";
      else this.error = "Ralphy could not save this step. Try again.";
      return true;
    },

    pickAvatar(i: number) {
      this.avatar = i;
    },

    pageShown() {
      return this.view !== "closed" && this.view !== "login";
    },
    codeShown() {
      return this.view === "code";
    },
    stepShown() {
      return this.view === "step";
    },
    nameShown() {
      return this.view === "step" && this.step === 1;
    },
    /** The problem of the typed name, else the daemon's refusal of it. */
    nameError() {
      return nameProblem(this.name) || this.error;
    },
    forgetError() {
      this.error = "";
    },
    continueBlocked() {
      return this.busy || (this.nameShown() && nameProblem(this.name) !== "");
    },
    securityShown() {
      return this.view === "step" && this.step === 2;
    },
    projectShown() {
      return this.view === "step" && this.step === 3;
    },
    agentShown() {
      return this.view === "step" && this.step === 4;
    },
    tiles() {
      return agentTiles(this.agents, this.agent);
    },
    pickAgent(id: string) {
      this.agent = id;
    },
    paintMark,
    noAgent() {
      return availableAgents(this.agents).length === 0;
    },
    missingShown() {
      return this.agents.some((row) => row.available !== true) && this.tryNote() === "";
    },
    tryNote() {
      return tryNote(this.agents, this.agent);
    },
    doctorHint() {
      return DOCTOR_HINT;
    },
    continueText() {
      return this.step === 4 ? finishText(this.agents, this.agent) : "Continue";
    },
    skipShown() {
      return this.view === "step" && this.step !== 2;
    },
    passwordOpen() {
      return !this.security.passwordSet;
    },
    passwordSet() {
      return this.security.passwordSet;
    },
    totpSet() {
      return this.security.totpSet;
    },
    qrShown() {
      return totpWanted(this.security) && this.security.qrHtml !== "";
    },
    qrAsked() {
      return totpWanted(this.security) && this.security.qrHtml === "";
    },
    securityLead() {
      return securityLead(this.gate);
    },
    noLoginShown() {
      return !this.gate;
    },
    codeChosen() {
      return this.security.login === "code";
    },
    choiceClass(choice: LoginChoice) {
      return this.security.login === choice ? "picked" : "";
    },
    markText() {
      if (this.view === "step") return SETUP_AVATARS[this.avatar] ?? "";
      return this.$store.connection.identityMark();
    },
    stepName() {
      return STEP_NAMES[this.step - 1] ?? "";
    },
    stepCount() {
      return `Step ${this.step} of ${STEP_NAMES.length}`;
    },
    stepLabel() {
      return `${this.stepCount()}, ${this.stepName()}`;
    },
    barClass(i: number) {
      if (i < this.step) return "is-done";
      return i === this.step ? "is-current" : "";
    },
    avatarClass(i: number) {
      return i === this.avatar ? "is-picked" : "";
    },
    avatarPicked(i: number) {
      return i === this.avatar ? "true" : "false";
    },
    backClass() {
      return backShown(this.step, this.gate, this.ended) ? "" : "is-hidden";
    },
  });
}
