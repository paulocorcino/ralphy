/* ---------------------------------------------------------------------------
   The Command panel of the vault modal (ADR-0092 D11, D17, D18): pick a vault
   profile, copy the `ralphy vault run` command for it, see the variables it
   gives, or open a console that starts in `ralphy vault shell`. The panel
   builds a command and runs nothing itself.

   It reads `vault.secrets` each time it opens, so it shows the profiles of
   now. `main.ts` registers it.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { WBConsoleName } from "./wb-console-name.ts";
import { focusConsole } from "./wb-consoles-view-gestures.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import { DEV_PROFILE, isIn, knownProfiles, variablesOf } from "./wb-vault-profiles.ts";
import { copied, secretsOfReply, type Secret } from "./wb-vault-secrets.ts";

const COPY_FAILED = "The command could not be copied.";

/** The flag of `profile`; none for `dev`, which a command gets when it names none. */
const profileArgs = (profile: string) => (profile === DEV_PROFILE ? "" : ` --profile ${profile}`);

/** The command the operator puts a program after. */
export function runCommand(profile: string): string {
  return `ralphy vault run${profileArgs(profile)} -- `;
}

/** The command the console of the panel starts with. */
export function shellCommand(profile: string): string {
  return `ralphy vault shell${profileArgs(profile)}`;
}

/** Under `anchor`, its right edge on the anchor's: the panel is wider than the button. */
function placeUnderRight(anchor: HTMLElement) {
  const r = anchor.getBoundingClientRect();
  return { top: `${r.bottom + 4}px`, left: "auto", right: `${window.innerWidth - r.right}px` };
}

export function wbVaultCommand() {
  return component([], {
    open: false,
    secrets: [] as Secret[],
    profile: DEV_PROFILE,
    place: { top: "0px", left: "auto", right: "0px" },
    error: "",

    // A second click on the button closes the panel.
    toggle(anchor: HTMLElement) {
      if (this.open) {
        this.close();
        return;
      }
      this.place = placeUnderRight(anchor);
      this.profile = DEV_PROFILE;
      this.error = "";
      this.open = true;
      void this.read();
    },
    close() {
      this.open = false;
    },
    async read() {
      const payload = this.$store.vault.payload();
      const reply = await window.WBDaemon.observe("vault.secrets", payload).catch(() => null);
      if (reply === null || WBFail.isError(reply)) {
        this.error = WBFail.cause(reply, "The daemon did not answer.");
        return;
      }
      this.secrets = secretsOfReply(reply) ?? [];
    },
    placeStyle() {
      return this.place;
    },
    profiles() {
      return knownProfiles(this.secrets);
    },
    profileClass(profile: string) {
      return { on: this.profile === profile };
    },
    pick(profile: string) {
      this.profile = profile;
    },
    commandText() {
      return runCommand(this.profile);
    },
    variablesLine() {
      const chosen = this.secrets.filter((s) => isIn(s, this.profile));
      const names = [...new Set(chosen.flatMap((s) => variablesOf(s)))];
      return names.length === 0 ? "No secret is in this profile." : `It gets ${names.join(", ")}.`;
    },
    // The operator's own click (the clipboard contract of the guide).
    async copy() {
      this.error = (await copied(this.commandText())) ? "" : COPY_FAILED;
    },
    consoleText() {
      return `>_ Open a console with ${this.profile}`;
    },
    // One console per profile: a second click shows the console the first one opened.
    openConsole() {
      const command = shellCommand(this.profile);
      const repo = this.$store.vault.repo;
      const held = WBConsole.list().find(
        (w) => w.kind === "console" && w.agent === command && w.repo === repo,
      );
      const id = held?.id ?? WBConsole.open({ repo, plain: true, command });
      if (id === null) return;
      this.$store.tabs.openConsoleTab(id, WBConsoleName.consoleLabel(held?.name ?? "", command));
      // After the tab store moved the window into its tab.
      void window.Alpine.nextTick(() => {
        focusConsole(id);
      });
      this.close();
      sendWindow(window, "workbench:vault-dismiss");
    },
  });
}
