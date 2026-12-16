/* ---------------------------------------------------------------------------
   The Command panel of the vault modal (ADR-0092 D11, D17, D18): pick a vault
   profile, copy the `ralphy vault run` command for it, see the variables it
   gives, or open a console that starts in `ralphy vault shell`. The panel
   builds a command and runs nothing itself.

   It reads `vault.secrets` each time it opens, so it shows the profiles of
   now. `main.ts` registers it.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import { DEV_PROFILE, isIn, knownProfiles, placeBelow, variablesOf } from "./wb-vault-profiles.ts";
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

export function wbVaultCommand() {
  return component([], {
    open: false,
    secrets: [] as Secret[],
    profile: DEV_PROFILE,
    place: { top: "0px", left: "0px" },
    error: "",

    // A second click on the button closes the panel.
    toggle(anchor: HTMLElement) {
      if (this.open) {
        this.close();
        return;
      }
      this.place = placeBelow(anchor);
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
    openConsole() {
      const command = shellCommand(this.profile);
      if (this.$store.tabs.active !== "consoles") this.$store.tabs.activate("consoles");
      if (!WBConsole.open({ repo: this.$store.vault.repo, plain: true, command })) return;
      this.close();
      sendWindow(window, "workbench:vault-dismiss");
    },
  });
}
