/* ---------------------------------------------------------------------------
   The opened copy of the Restore list (ADR-0103 D13): a cloud copy read with
   its password and never installed. The list shows each file the vault keeps,
   read only, and Restore writes one file into the chosen checkout. The daemon
   keeps the opened copy for a while: the page has nothing to close.
   `wb-cloud-restore.ts` holds the state and calls these.
   --------------------------------------------------------------------------- */
import { apiFetch } from "./wb-api.ts";
import { formatModified, formatSize } from "./wb-properties-format.ts";
import type { VaultEntry } from "./wb-vault-entries.ts";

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
  target: string;
};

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
    case 502:
      return "Google Drive did not answer. Try again.";
    default:
      return `The daemon answered ${status}. The copy was not opened.`;
  }
}

/** The date and size of an entry, for its row. */
export function entryMeta(entry: VaultEntry) {
  return `${formatModified(Date.parse(entry.last))} · ${formatSize(entry.size)}`;
}

/** The text of a refused restore of one file, by its status. */
function entryRefusal(status: number) {
  return status === 404
    ? "The opened copy was closed after a while. Open it again."
    : `The daemon answered ${status}. Nothing was written.`;
}

/** One restore of a file; null when the daemon refused (the note says why). */
export async function sendEntry(host: OpenedHost, entry: string, overwrite: boolean) {
  try {
    const body = { copy: host.chosen, version: host.version, entry, repo: host.target };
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
