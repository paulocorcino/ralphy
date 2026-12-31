// The events section of the Settings dialog. A saved token belongs to one server: the CLI
// removes it when the address names another one (ADR-0019 §10), and the page asks first.
import { removesKey } from "./wb-settings-fields.ts";

export const EVENTS_URL = "events.url";
export const EVENTS_TOKEN = "events.token";
const TOKEN_COMMAND = "ralphy config set events.token <token>";
const LOCAL_HOSTS = new Set(["localhost", "[::1]"]);

function parsed(address: unknown): URL | null {
  try {
    return new URL(String(address));
  } catch {
    return null;
  }
}

/**
 * Whether the save of `next` removes the token. `token` is the state the page shows. An
 * address that is not one is refused by the daemon, so it removes nothing.
 */
export function losesToken(stored: unknown, next: unknown, token: unknown): boolean {
  if (token !== "Set") return false;
  if (removesKey(next)) return true;
  const server = parsed(next);
  return server !== null && server.origin !== parsed(stored)?.origin;
}

/** What the page asks before a save that removes the token; `machine` sends the events. */
export function tokenQuestion(next: unknown, machine: string) {
  const again =
    `To save the token of the new server, run in the project folder on ${machine}: ` +
    TOKEN_COMMAND;
  return {
    title: removesKey(next) ? "Turn the events off?" : "Send the events to another server?",
    message: "The saved token will be removed." + (removesKey(next) ? "" : ` ${again}`),
    confirmLabel: removesKey(next) ? "Turn off" : "Change server",
  };
}

function isClearText(address: unknown): boolean {
  const url = parsed(address);
  if (url === null || url.protocol !== "http:") return false;
  return !LOCAL_HOSTS.has(url.hostname) && !/^127(\.\d+){3}$/u.test(url.hostname);
}

/** The daemon still has the token after a save that removes it: its version has no such rule. */
export function tokenStayed(machine: string): string {
  return (
    `The saved token was not removed, and the new server can receive it. Update Ralphy on ` +
    `${machine}, or remove the token there.`
  );
}

/** The lines below the fields: who sends, how to save the token, and a warning. */
export function eventsNotes(address: unknown, machine: string): string[] {
  if (removesKey(address)) return ["No events are sent. Save an address first, then the token."];
  const notes = [
    `The runs of this project send their events from ${machine}.`,
    `To save a token, run in the project folder on ${machine}: ${TOKEN_COMMAND}`,
  ];
  if (isClearText(address)) {
    notes.push(
      "This address is not https: the events, and the token if one is saved, are sent without " +
        "encryption.",
    );
  }
  return notes;
}
