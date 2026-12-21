/* ---------------------------------------------------------------------------
   The opened copy of the Restore list (ADR-0103 D13): a cloud copy read with
   its password and never installed. The list shows each file the vault keeps,
   read only, and Restore writes one file into the chosen checkout. The daemon
   keeps the opened copy for a while: the page has nothing to close.
   `wb-cloud-restore.ts` holds the state and calls these.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import { formatSize } from "./wb-properties-format.ts";
import type { RestoreTarget } from "./wb-cloud-restore.ts";
import type { VaultEntry } from "./wb-vault-entries.ts";
import { longDateTime } from "./wb-time.ts";

/** The reply of `POST /api/cloud-storage/open`. */
export type OpenReply = { entries: VaultEntry[] };

/** The reply of `POST /api/cloud-storage/restore-entry`. */
export type RestoreEntryReply = {
  restored: boolean;
  /** `overwrite`: the file exists; confirm, then send again with `overwrite`. */
  ask: "overwrite" | null;
  target: string;
};

/** The reply of `POST /api/cloud-storage/delete`: the number of objects deleted. */
export type DeleteReply = { deleted: number };

/** What a restore of one file reads and writes of the Restore list. */
export type OpenedHost = {
  note: string;
  chosen: string;
  version: string;
};

/** The text of a write a peer refused: the main daemon holds no grant of that vault yet. */
export const NO_GRANT_TEXT =
  "Open the vault of this project on its peer first, then try again. Nothing was written.";

/** The start of the text of a secret refused on a link that may carry it in clear text. */
const NOT_SAFE_TEXT =
  "This link is not safe for a secret. Use Ralphy on this computer or over https.";

export const JSON_HEADERS = { "Content-Type": "application/json" };

/** The text of a refused open, by its status. */
export function openRefusal(status: number) {
  switch (status) {
    case 401:
      return "That is not the password of this copy.";
    case 404:
      return "That copy or version is gone. Read the list again.";
    case 422:
      return "That version is not a vault file.";
    case 426:
      return `${NOT_SAFE_TEXT} The copy was not opened.`;
    case 502:
      return "Google Drive did not answer. Try again.";
    default:
      return `The daemon answered ${status}. The copy was not opened.`;
  }
}

/** The date and size of an entry, for its row. */
export function entryMeta(entry: VaultEntry) {
  return `${longDateTime(entry.last)} · ${formatSize(entry.size)}`;
}

/** The text of a refused restore of one file, by its status. */
function entryRefusal(status: number) {
  if (status === 404) return "The opened copy was closed after a while. Open it again.";
  if (status === 403) return NO_GRANT_TEXT;
  if (status === 426) return `${NOT_SAFE_TEXT} Nothing was written.`;
  return `The daemon answered ${status}. Nothing was written.`;
}

/** The body fields that name `to`: `daemon_id` only for a checkout of a peer. */
export function targetFields(to: RestoreTarget) {
  return to.daemon_id === null ? { repo: to.repo } : { repo: to.repo, daemon_id: to.daemon_id };
}

/** One restore of a file into `to`; null when the daemon refused (the note says why). */
export async function sendEntry(
  host: OpenedHost,
  to: RestoreTarget,
  entry: string,
  overwrite: boolean,
) {
  try {
    const body = { copy: host.chosen, version: host.version, entry, ...targetFields(to) };
    const res = await apiFetch("POST /api/cloud-storage/restore-entry", {
      headers: JSON_HEADERS,
      body: JSON.stringify(overwrite ? { ...body, overwrite } : body),
    });
    if (res.ok) return await res.json();
    host.note = entryRefusal(res.status);
  } catch {
    host.note = "The daemon did not answer.";
  }
  return null;
}
