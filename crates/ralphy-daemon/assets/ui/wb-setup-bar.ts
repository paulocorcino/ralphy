/* ---------------------------------------------------------------------------
   The setup bar: the first-run setup is pending and this page holds no setup
   cookie, so the bar says how to get the setup link. The daemon owns the fact
   (`GET /api/setup/status`, no cookie needed); the page keeps no copy. The
   bar reads it again on `workbench:setup-reread` (the store `connection`
   sends it on a `setup.dirty` push) and on `workbench:logged-in`.

   `main.ts` registers it as `wbSetupBar`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";
import type { SetupStatus } from "./wb-api.ts";

/** The daemon's setup status, or `null` while it does not answer. */
export async function readSetupStatus(): Promise<SetupStatus | null> {
  try {
    const r = await apiFetch("GET /api/setup/status");
    return r.ok ? await r.json() : null;
  } catch {
    // A daemon that does not answer: the caller keeps what it knew.
    return null;
  }
}

export function wbSetupBar() {
  // It reads no `shell()` member.
  return component([], {
    pending: false,
    thisPageHasSetup: false,

    init() {
      const reread = () => {
        void this.read();
      };
      window.addEventListener("workbench:setup-reread", reread);
      window.addEventListener("workbench:logged-in", reread);
      void this.read();
    },

    async read() {
      const status = await readSetupStatus();
      if (status === null) return;
      this.pending = status.pending;
      this.thisPageHasSetup = status.this_page_has_setup;
    },

    shown() {
      return this.pending && !this.thisPageHasSetup;
    },

    openSetup() {
      window.dispatchEvent(new CustomEvent("workbench:setup-open"));
    },
  });
}
