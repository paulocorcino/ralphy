/* ---------------------------------------------------------------------------
   The account menu at the head of the rail: the daemon's mark, name and
   uptime, the release dot, and the security and log off entries.

   `wbAccount` is the Alpine component of the menu (#621; ADR-0073 D2, D4). It
   holds only whether the menu is open. The release dot and the What's new row
   read the Alpine store `release` (wb-release-store.ts); the mark, the uptime
   and log off are the store `connection`'s (wb-connection-store.ts). The
   entries open the dialogs with the `workbench:whats-new-open`,
   `workbench:security-open` and `workbench:about-open` events (ADR-0073 D5).

   `main.ts` registers it as `wbAccount`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import { sendWindow } from "./wb-events.ts";
import { readSetupStatus } from "./wb-setup-bar.ts";

export function wbAccount() {
  // It reads no `shell()` member.
  return component([], {
    avatarMenu: false,
    /** The daemon's fact: the first-run setup is not finished. */
    setupPending: false,

    init() {
      const reread = () => {
        void this.readSetup();
      };
      window.addEventListener("workbench:setup-reread", reread);
      window.addEventListener("workbench:logged-in", reread);
      void this.readSetup();
      window.addEventListener("workbench:menus-close", () => {
        this.closeAvatarMenu();
      });
      // Log off (the store `connection`) closes the menu it was chosen from.
      window.addEventListener("workbench:log-off", () => {
        this.closeAvatarMenu();
      });
    },

    // ONE dropdown at a time: the menu hears `workbench:menus-close` (sent by
    // every menu trigger, this one too) and closes here.
    closeAvatarMenu() {
      this.avatarMenu = false;
    },
    // A menu item closes the menu, then asks for its dialog.
    openFromAvatarMenu(
      dialog:
        | "workbench:whats-new-open"
        | "workbench:security-open"
        | "workbench:help-open"
        | "workbench:about-open"
        | "workbench:setup-open",
    ) {
      this.closeAvatarMenu();
      sendWindow(window, dialog);
    },
    async readSetup() {
      const status = await readSetupStatus();
      if (status !== null) this.setupPending = status.pending;
    },
    // The dismiss needs no setup cookie. A `409` says the setup is already done.
    async dismissSetup() {
      try {
        const r = await apiFetch("POST /api/setup/dismiss");
        if (!r.ok && r.status !== 409) return;
        this.setupPending = false;
        this.closeAvatarMenu();
        sendWindow(window, "workbench:setup-reread");
      } catch {
        // A daemon that does not answer: the item stays, and the person tries again.
      }
    },
    toggleAvatarMenu() {
      const was = this.avatarMenu;
      sendWindow(window, "workbench:menus-close");
      this.avatarMenu = !was;
    },
  });
}
