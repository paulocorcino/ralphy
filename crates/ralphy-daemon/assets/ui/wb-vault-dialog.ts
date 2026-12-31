/* ---------------------------------------------------------------------------
   The vault modal: an Alpine component around the store `vault`
   (wb-vault-store.ts). It shows one section per state of the checkout's
   vault: create (no vault), open (closed), the entries (open), and the line
   that offers to remove the vault file from git while git tracks it.

   The component holds only the typed passwords, and clears them once a
   request is sent and when the modal closes. Closing the modal also lets go
   of the entry the modal showed. It reads no `shell()` member.
   `main.ts` registers it (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { sendWindow } from "./wb-events.ts";

// The shortest password the daemon takes (ADR-0092 D5): `MIN_PASSWORD_CHARS`
// in `vault/format.rs`, counted in code points as Rust's `chars()` counts.
const MIN_PASSWORD = 15;

/** The tabs of an open vault. */
type VaultTab = "files" | "secrets" | "uses";

const length = (text: string) => Array.from(text).length;

export function wbVaultDialog() {
  return component([], {
    // The modal's open flag. The vault button sends `workbench:vault-open`.
    vaultOpen: false,
    password: "",
    confirm: "",
    tab: "files",

    openVault() {
      this.clearPasswords();
      this.tab = "files";
      this.vaultOpen = this.$store.vault.readOpenCheckout();
    },

    // The reminder's click: the modal for the vault of `detail.repo`.
    openCheck(detail: { repo: string; checkout: string }) {
      this.clearPasswords();
      this.$store.vault.readCheckout(detail.repo, detail.checkout);
      this.vaultOpen = true;
    },

    // The project and the checkout the modal shows.
    subtitle() {
      const vault = this.$store.vault;
      const project = this.$store.projects.projectLabel(vault.repo);
      return vault.checkout === "" ? project : `${project} · ${vault.checkout}`;
    },
    /** The user name a browser saves the vault password under: one per project. */
    account() {
      return `Ralphy vault · ${this.$store.projects.projectLabel(this.$store.vault.repo)}`;
    },
    isReading() {
      return this.$store.vault.state === "unknown" && this.$store.vault.error === "";
    },
    showCreate() {
      return this.$store.vault.state === "none";
    },
    showOpen() {
      const state = this.$store.vault.state;
      return state === "closed" || state === "needs-password";
    },
    // The vault of a project on another computer is open there: the password
    // is given again from this one.
    openNote() {
      if (this.$store.vault.state !== "needs-password") {
        return "The vault of this checkout is closed. Enter its password to open it.";
      }
      const env = this.$store.projects.envOf(this.$store.vault.repo) || "the other computer";
      return `The vault is open on ${env}. Enter its password to use it from this computer.`;
    },
    tabIs(tab: VaultTab) {
      return this.tab === tab;
    },
    tabClass(tab: VaultTab) {
      return { on: this.tab === tab };
    },
    showTab(tab: VaultTab) {
      this.tab = tab;
    },
    // The vault keeps one height from the first read, so the modal does not jump.
    modalClass() {
      return this.isReading() || this.showList() ? "vault-full" : "";
    },
    // An open file fills the panel, and its editor scrolls, not the modal.
    filesClass() {
      return { "vault-viewing": this.$store.vault.viewed !== null };
    },
    // The icon of the tab bar: the file view hides it, as it hides the list.
    canAddFile() {
      return this.tab === "files" && this.$store.vault.viewed === null;
    },
    addFile() {
      sendWindow(window, "workbench:vault-add-file");
    },
    newSecret() {
      sendWindow(window, "workbench:vault-new-secret");
    },
    showList() {
      return this.$store.vault.state === "open";
    },
    listEmpty() {
      return this.showList() && this.tab === "files" && this.$store.vault.entries.length === 0;
    },
    // The vault file stays out of git (ADR-0092 D2): one line while git tracks it.
    gitShown() {
      return this.$store.vault.tracked || this.$store.vault.removedFromGit;
    },
    gitText() {
      return this.$store.vault.removedFromGit
        ? "✓ Removed from git. Commit to finish."
        : "⚠ This vault is saved in git.";
    },
    gitClass() {
      return { done: this.$store.vault.removedFromGit };
    },
    canRemoveFromGit() {
      return this.$store.vault.tracked;
    },
    lengthOk() {
      return length(this.password) >= MIN_PASSWORD;
    },
    matchOk() {
      return this.password !== "" && this.password === this.confirm;
    },
    lengthClass() {
      return { met: this.lengthOk() };
    },
    matchClass() {
      return { met: this.matchOk() };
    },
    lengthIcon() {
      return this.lengthOk() ? "circle-check" : "circle";
    },
    matchIcon() {
      return this.matchOk() ? "circle-check" : "circle";
    },
    createBlocked() {
      return (
        this.$store.vault.busy ||
        length(this.password) < MIN_PASSWORD ||
        this.password !== this.confirm
      );
    },
    // An empty checkout can take a cloud copy instead of a new vault.
    canRestoreFromCloud() {
      return this.showCreate() && this.$store.vault.cloud.available;
    },
    restoreFromCloud() {
      const repo = this.$store.vault.repo;
      this.close();
      sendWindow(window, "workbench:cloud-restore-open", { repo });
    },
    openBlocked() {
      return this.$store.vault.busy || this.password === "";
    },
    closeLabel() {
      return this.showList() ? "Close" : "Cancel";
    },

    clearPasswords() {
      this.password = "";
      this.confirm = "";
    },
    async submitCreate() {
      if (this.createBlocked()) return;
      const { password, confirm } = this;
      this.clearPasswords();
      await this.$store.vault.create(password, confirm);
    },
    async submitOpen() {
      if (this.openBlocked()) return;
      const { password } = this;
      this.clearPasswords();
      if (await this.$store.vault.open(password)) sendWindow(window, "workbench:vault-unlocked");
    },
    removeFromGit() {
      void this.$store.vault.removeFromGit();
    },
    close() {
      this.clearPasswords();
      this.$store.vault.closeView();
      this.vaultOpen = false;
      // The secrets section clears the values it shows.
      sendWindow(window, "workbench:vault-close");
    },
  });
}
