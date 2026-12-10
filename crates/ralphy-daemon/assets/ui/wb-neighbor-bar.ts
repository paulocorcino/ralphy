/* ---------------------------------------------------------------------------
   The neighbor bar: another account on this computer uses Ralphy while the
   login of this daemon is off. The daemon owns the fact: it reports
   `neighbor_warning` in `GET /api/security/state`, and the page keeps no
   copy of its own. The bar hides once the login is on, by the reply or by
   the security fact of the page, which the Security dialog changes.

   `main.ts` registers it as `wbNeighborBar`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";

export function wbNeighborBar() {
  // It reads no `shell()` member.
  return component([], {
    neighborWarning: false,
    requireLogin: false,

    init() {
      void this.read();
    },

    async read() {
      try {
        const r = await apiFetch("GET /api/security/state");
        if (!r.ok) return;
        const state = await r.json();
        this.neighborWarning = state.neighbor_warning;
        this.requireLogin = state.require_login;
      } catch {
        // A daemon that does not answer: the bar keeps what it knew.
      }
    },

    shown() {
      return (
        this.neighborWarning && !this.requireLogin && !this.$store.connection.security.requireLogin
      );
    },

    openSetup() {
      window.dispatchEvent(new CustomEvent("workbench:security-open"));
    },
  });
}
