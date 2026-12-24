/* The kinds of an attention request and what each one says, opens and shows
   (wb-attention.ts). */

/** The kind of a request (`attention::Kind`). */
export type AttentionKind =
  | "console-waiting"
  | "console-silent"
  | "console-done"
  | "run-waiting"
  | "run-finished"
  | "vault-password-check"
  | "vault-full"
  | "worktree-outside"
  | "worktree-kept"
  | "cloud-send-failed"
  | "cloud-quota-full"
  | "cloud-conflict"
  | "cloud-no-sender"
  | "vault-only-here"
  | "memory-short"
  | "disk-nearly-full"
  | "secret-closed";

/** What a row's one action opens: "none" for a finished run, which is no
 * longer in the Runs panel, for a vault-full notice, a cloud send notice, a secret that does
 * not open, and for a worktree notice, whose console ended; "vault" for the vault's password
 * check; "machine" for the load summary of the machine. */
export type AttentionAction = "console" | "run" | "vault" | "machine" | "none";

/** What a row says the request is. */
export function kindText(kind: AttentionKind) {
  switch (kind) {
    case "console-waiting":
    case "run-waiting":
      return "Waits for you";
    case "console-silent":
      return "Silent";
    case "console-done":
      return "Done";
    case "run-finished":
      return "Run stopped on this issue";
    case "vault-password-check":
      return "Check the vault password";
    case "vault-full":
      return "The vault is full";
    case "worktree-outside":
      return "Agent worktree outside the project";
    case "worktree-kept":
      return "Agent worktree kept";
    case "cloud-send-failed":
      return "A vault was not sent";
    case "cloud-quota-full":
      return "The Google Drive is full";
    case "cloud-conflict":
      return "A vault has two versions in conflict";
    case "cloud-no-sender":
      return "A vault waits to be sent";
    case "vault-only-here":
      return "This vault is only on this computer";
    case "memory-short":
      return "Short of memory";
    case "disk-nearly-full":
      return "A disk is nearly full";
    case "secret-closed":
      return "A secret does not open";
    default: {
      const unknown: never = kind;
      return unknown;
    }
  }
}

/** What the row of a request of `kind` opens. */
export function actionOf(kind: AttentionKind): AttentionAction {
  switch (kind) {
    case "console-waiting":
    case "console-silent":
    case "console-done":
      return "console";
    case "run-waiting":
      return "run";
    case "run-finished":
    case "vault-full":
    case "worktree-outside":
    case "worktree-kept":
    case "cloud-send-failed":
    case "cloud-quota-full":
    case "cloud-conflict":
    case "cloud-no-sender":
    case "secret-closed":
      return "none";
    case "vault-password-check":
    case "vault-only-here":
      return "vault";
    case "memory-short":
    case "disk-nearly-full":
      return "machine";
    default: {
      const unknown: never = kind;
      return unknown;
    }
  }
}

/** The class of a row's state dot (`.dot` in 02-rail-sidebar.css). */
export function dotOf(kind: AttentionKind) {
  switch (kind) {
    case "console-waiting":
    case "run-waiting":
      return "waiting";
    case "console-silent":
      return "silent";
    case "console-done":
      return "done";
    case "run-finished":
    case "vault-password-check":
    case "vault-full":
    case "worktree-outside":
    case "worktree-kept":
    case "cloud-send-failed":
    case "cloud-quota-full":
    case "cloud-conflict":
    case "cloud-no-sender":
    case "vault-only-here":
    case "memory-short":
    case "disk-nearly-full":
    case "secret-closed":
      return "";
    default: {
      const unknown: never = kind;
      return unknown;
    }
  }
}
