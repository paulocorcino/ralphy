/* ---------------------------------------------------------------------------
   The setup page of the first-run setup (ADR-0102 D5, D7): a full page over
   the ADE, with the step indicator and one step at a time. The setup state
   has one owner, the daemon store; the page reads it from the setup routes
   and keeps no copy.

   The page opens from the setup link (`#setup=<code>`), from an address that
   asks for the setup with no code, and from `workbench:setup-open`. With no
   setup cookie and no code it asks for the setup code.

   Only step 1 is built: after it the page marks the step and opens the ADE,
   and the setup stays pending.

   `main.ts` registers it as `wbSetup`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { sendWindow } from "./wb-events.ts";
import type { SetupState } from "./wb-api.ts";
import {
  asksForSetup,
  formInit,
  readSetupFragment,
  setupFetch,
  tradeSetupCode,
} from "./wb-setup-code.ts";

/** The daemon's `identity::AVATARS`, in its order: the form posts the index. */
export const SETUP_AVATARS = [
  "🐙",
  "🐺",
  "🦊",
  "🦉",
  "🦅",
  "🐝",
  "🦫",
  "🦈",
  "🐢",
  "🐉",
  "🦂",
  "🦭",
];

/** The names of the steps, in their order (ADR-0102 D7). */
const STEP_NAMES = ["Name", "Security", "Project", "First agent"];

const UNREACHABLE = "Cannot reach the daemon. Try again.";

/** The text for a trade of the setup code that the daemon refused. */
function tradeRefusal(status: number) {
  if (status === 401) return "This setup code is not right.";
  if (status === 429) return "Too many tries. Wait a moment, then try again.";
  return "The daemon could not check the setup code. Try again.";
}

type View = "closed" | "code" | "step";
const CLOSED: View = "closed";

export function wbSetup() {
  // It reads no `shell()` member.
  return component([], {
    view: CLOSED,
    /** The step shown, from 1. */
    step: 1,
    name: "",
    /** The index of the picked avatar in `SETUP_AVATARS`. */
    avatar: 0,
    avatars: SETUP_AVATARS,
    /** The setup code the operator types. It is emptied when it is sent. */
    codeInput: "",
    error: "",
    busy: false,

    init() {
      window.addEventListener("workbench:setup-open", () => {
        void this.openSetup();
      });
      return this.start();
    },

    async start() {
      const asked = asksForSetup(window.location.hash);
      const code = readSetupFragment(window.location, window.history);
      if (code !== null) await this.trade(code);
      else if (asked) this.askForCode("");
    },

    /** Show the setup when this browser has a setup cookie, else ask for the code. */
    async openSetup() {
      try {
        const r = await setupFetch("GET /api/setup");
        if (r.ok) await this.showState(await r.json());
        else if (r.status === 401) this.askForCode("");
      } catch {
        this.askForCode(UNREACHABLE);
      }
    },

    async trade(code: string) {
      this.busy = true;
      try {
        const r = await tradeSetupCode(code);
        if (r.ok) {
          await this.showState(await r.json());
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

    async showState(state: SetupState) {
      if (state.status === "done") {
        this.close();
        return;
      }
      this.view = "step";
      this.step = 1;
      this.error = "";
      await this.readIdentity();
    },

    /** Fill step 1 with the daemon's name and avatar. */
    async readIdentity() {
      try {
        const r = await apiFetch("GET /api/identity");
        if (!r.ok) return;
        const id = await r.json();
        this.name = id.name;
        this.avatar = Math.max(0, SETUP_AVATARS.indexOf(id.avatar));
      } catch {
        // The field stays empty, and the operator types a name.
      }
    },

    close() {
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

    async continueStep() {
      this.error = "";
      const fields = { name: this.name.trim(), avatar: String(this.avatar) };
      await this.send(async () => {
        const r = await setupFetch("POST /api/setup/identity", formInit(fields));
        if (await this.refused(r)) return;
        void this.$store.connection.loadIdentity();
        await this.markStep("done");
      });
    },

    skipStep() {
      this.error = "";
      return this.send(() => this.markStep("skipped"));
    },

    async markStep(outcome: "done" | "skipped") {
      const r = await setupFetch("POST /api/setup/step", formInit({ step: "name", outcome }));
      if (await this.refused(r)) return;
      // The later steps are not built yet: the ADE opens after step 1.
      this.close();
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
      else if (r.status === 409) this.close();
      else if (r.status === 400) this.error = (await r.text()) || "Pick one of the avatars.";
      else this.error = "Ralphy could not save this step. Try again.";
      return true;
    },

    pickAvatar(i: number) {
      this.avatar = i;
    },

    pageShown() {
      return this.view !== "closed";
    },
    codeShown() {
      return this.view === "code";
    },
    stepShown() {
      return this.view === "step";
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
      return this.step === 1 ? "is-hidden" : "";
    },
  });
}
