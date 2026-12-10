/* ---------------------------------------------------------------------------
   The neighbor list of the login page: the daemons of the other accounts on
   this computer, each one a link to the same host on its own port. The
   daemon owns the list (`GET /api/neighbors`); the page reads it once, when
   the session read says this browser is not signed in, and never after
   login (ADR-0032 amendment 2026-11-30, S7).

   `main.ts` registers it as `wbLoginNeighbors`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { apiFetch } from "./wb-api.ts";

/** A neighbor of `GET /api/neighbors`. */
export type Neighbor = { name: string; avatar: string; port: number };

/** The link to `neighbor`: this page's scheme and host name, its port. */
export function neighborHref(location: Pick<Location, "protocol" | "hostname">, port: number) {
  return `${location.protocol}//${location.hostname}:${port}/`;
}

export function wbLoginNeighbors() {
  // It reads no `shell()` member.
  return component([], {
    neighbors: [] as Neighbor[],
    open: false,
    _asked: false,

    init() {
      window.addEventListener("workbench:auth-read", (e) => {
        if (!e.detail.authed) void this.read();
      });
      window.addEventListener("workbench:log-off", () => {
        void this.read();
      });
    },

    // One read per page; a failed read shows no list.
    async read() {
      if (this._asked) return;
      this._asked = true;
      try {
        const r = await apiFetch("GET /api/neighbors");
        if (r.ok) this.neighbors = (await r.json()).neighbors;
      } catch {
        // No answer: the login page shows no list.
      }
    },

    hasNeighbors() {
      return this.neighbors.length > 0;
    },
    hrefFor(neighbor: Neighbor) {
      return neighborHref(window.location, neighbor.port);
    },
    keyOf(neighbor: Neighbor) {
      return neighbor.port;
    },
    toggle() {
      this.open = !this.open;
    },
    close() {
      this.open = false;
    },
  });
}
