/* ---------------------------------------------------------------------------
   The password section of the vault modal: the answer to the password
   reminder, the warning of a wrong answer, and the password change
   (ADR-0092 D7).

   The reminder item of the attention list sends `workbench:vault-check`: the
   section then asks for the password. A wrong answer says so and offers the
   change, which needs no old password. The section holds the typed passwords
   only, and clears them once a request is sent. It reads no `shell()` member.
   `main.ts` registers it as `wbVaultPassword`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";

// `MIN_PASSWORD_CHARS` in `vault/format.rs`, counted in code points.
const MIN_PASSWORD = 15;

const length = (text: string) => Array.from(text).length;

/** What the section shows: nothing, the check, a wrong answer, the change, or its result. */
type Mode = "off" | "check" | "wrong" | "change" | "right" | "changed";

const OFF: Mode = "off";

export function wbVaultPassword() {
  return component([], {
    mode: OFF,
    password: "",
    next: "",
    confirm: "",

    // The vault is open: the check needs the vault open.
    isShown() {
      return this.mode !== "off" && this.$store.vault.state === "open";
    },
    reset() {
      this.mode = OFF;
      this.clearPasswords();
    },
    start() {
      this.reset();
      this.mode = "check";
    },
    startChange() {
      this.clearPasswords();
      this.mode = "change";
    },
    passwordsDiffer() {
      return this.confirm !== "" && this.next !== this.confirm;
    },
    checkBlocked() {
      return this.$store.vault.busy || this.password === "";
    },
    changeBlocked() {
      return (
        this.$store.vault.busy || length(this.next) < MIN_PASSWORD || this.next !== this.confirm
      );
    },

    clearPasswords() {
      this.password = "";
      this.next = "";
      this.confirm = "";
    },
    async submitCheck() {
      if (this.checkBlocked()) return;
      const { password } = this;
      this.clearPasswords();
      const right = await this.$store.vault.check(password);
      if (right !== null) this.mode = right ? "right" : "wrong";
    },
    async submitChange() {
      if (this.changeBlocked()) return;
      const { next, confirm } = this;
      this.clearPasswords();
      if (await this.$store.vault.changePassword(next, confirm)) this.mode = "changed";
    },
  });
}
