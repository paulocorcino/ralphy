/* ---------------------------------------------------------------------------
   The setup code of the first-run setup, on the page side (ADR-0102 D4, D5).

   The setup link carries the code in the URL fragment only. The page reads it
   once, removes it from the address, and keeps it in this module while the
   page is open: never in storage, a log line, an error text or a URL. The
   page trades it for a setup cookie, and trades it again when a setup route
   answers 401, because a change of the login ends the setup cookie and the
   code stays valid until the setup is done.

   With no code, a 401 asks `POST /api/setup/open` for the cookie: the daemon
   gives it to a page the bind policy admits, and refuses it on the setup gate
   (ADR-0102 D6, amendment of 2026-12-17).
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import type { ApiInit, ApiResponse } from "./wb-api.ts";

/** The routes of a pending setup that take the setup cookie. */
type SetupRoute =
  | "GET /api/setup"
  | "POST /api/setup/identity"
  | "POST /api/setup/step"
  | "POST /api/setup/finish";

// 16 random bytes as 32 lowercase hex (`setup/code.rs`).
const FRAGMENT = /^#setup=([0-9a-f]{32})$/u;
const ASKED = /^#setup(?:=|$)/u;

let held: string | null = null;

/** Whether the address asks for the setup, with or without a code. */
export function asksForSetup(hash: string): boolean {
  return ASKED.test(hash);
}

/** The setup code in the address, or `null`. An address that asks for the
 * setup loses its fragment, so the code stays out of the history. */
export function readSetupFragment(
  location: Pick<Location, "hash" | "pathname" | "search">,
  history: Pick<History, "state" | "replaceState">,
): string | null {
  if (!asksForSetup(location.hash)) return null;
  const code = FRAGMENT.exec(location.hash)?.[1] ?? null;
  history.replaceState(history.state, "", location.pathname + location.search);
  return code;
}

/** The text for a setup route the daemon did not answer. */
export const UNREACHABLE = "Cannot reach the daemon. Try again.";

/** The text for a trade of the setup code that the daemon refused. */
export function tradeRefusal(status: number) {
  if (status === 401) return "This setup code is not right.";
  if (status === 429) return "Too many tries. Wait a moment, then try again.";
  return "The daemon could not check the setup code. Try again.";
}

/** A `POST` of url-encoded `fields`. */
export function formInit(fields: Record<string, string>): ApiInit {
  return {
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams(fields).toString(),
  };
}

/** Trade `code` for a setup cookie. A code the daemon takes is kept for the
 * next trade. */
export async function tradeSetupCode(code: string): Promise<ApiResponse<"POST /api/setup/code">> {
  const r = await apiFetch("POST /api/setup/code", formInit({ code }));
  if (r.ok) held = code;
  else if (r.status === 401) held = null;
  return r;
}

/** A new setup cookie: from the kept code, else from the daemon with no code. */
async function renewSetupCookie() {
  const r = held === null ? await apiFetch("POST /api/setup/open") : await tradeSetupCode(held);
  return r.ok;
}

/** Call a setup route. A 401 asks for a new setup cookie, once, and sends the
 * request again when the daemon gives it. */
export async function setupFetch<K extends SetupRoute>(
  route: K,
  init: ApiInit = {},
): Promise<ApiResponse<K>> {
  const first = await apiFetch(route, init);
  if (first.status !== 401 || !(await renewSetupCookie())) return first;
  return apiFetch(route, init);
}

/** Drop the kept code: the setup is done, or the daemon refused it. */
export function forgetSetupCode() {
  held = null;
}
