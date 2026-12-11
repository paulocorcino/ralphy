/* ---------------------------------------------------------------------------
   The reads of the page that many triggers ask for: `/api/repos`,
   `/api/fleet`, `/api/sessions` and `/api/attention`.

   Per route there is one read in flight and at most one read after it. A
   trigger that comes while a read runs waits for the read after it, which
   starts when the first ends: it answers a fact that changed after the read
   in flight began. A burst of triggers is two requests, not one per trigger.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import type { ApiResponse } from "./wb-api.ts";

const ignore = () => {};

/** A share for one route: `start` runs the read when no read is in flight, or
 * when the read after the one in flight is not yet asked. */
export function readShare<T>() {
  let running: Promise<T> | null = null;
  let trailing: Promise<T> | null = null;
  const begin = (start: () => Promise<T>): Promise<T> => {
    const mine = start();
    running = mine;
    const release = () => {
      if (running === mine && trailing === null) running = null;
    };
    mine.then(release, release);
    return mine;
  };
  return (start: () => Promise<T>): Promise<T> => {
    if (running === null) return begin(start);
    trailing ??= running.then(ignore, ignore).then(() => {
      trailing = null;
      return begin(start);
    });
    return trailing;
  };
}

// Every caller of a share reads the same reply: its body is read once.
function oneBody<R extends Response>(reply: Promise<R>): Promise<R> {
  return reply.then((res) => {
    // oxlint-disable-next-line typescript/no-unnecessary-condition -- a test double may lack it
    const read = res.json?.bind(res);
    if (typeof read !== "function") return res;
    let body: Promise<unknown> | undefined;
    Object.defineProperty(res, "json", { configurable: true, value: () => (body ??= read()) });
    return res;
  });
}

function newShares() {
  return {
    repos: readShare<ApiResponse<"GET /api/repos">>(),
    fleet: readShare<ApiResponse<"GET /api/fleet">>(),
    sessions: readShare<ApiResponse<"GET /api/sessions">>(),
    attention: readShare<ApiResponse<"GET /api/attention">>(),
  };
}

// One set per page, so a test page never waits for the read of another.
const pages = new WeakMap<Window, ReturnType<typeof newShares>>();

function shares() {
  let own = pages.get(window);
  if (own === undefined) {
    own = newShares();
    pages.set(window, own);
  }
  return own;
}

export const readRepos = () => shares().repos(() => oneBody(apiFetch("GET /api/repos")));
export const readFleetRoute = () => shares().fleet(() => oneBody(apiFetch("GET /api/fleet")));
export const readSessions = () => shares().sessions(() => oneBody(apiFetch("GET /api/sessions")));
export const readAttention = () =>
  shares().attention(() => oneBody(apiFetch("GET /api/attention")));
