/* ---------------------------------------------------------------------------
   The vault of the open checkout: the Alpine store `vault` (ADR-0092).

   The store is the one owner of this fact in the page. Its fields change only
   through its own methods. The vault modal (wb-vault-dialog.ts) calls
   `readOpenCheckout` when it opens, reads the fields and calls the verbs.
   The daemon holds the vault: the store sends `vault.state`, `vault.create`
   and `vault.open` and keeps what they answer. A password
   passes through `create` and `open` to the request and is never kept here.

   `main.ts` registers it as `vault`. `vaultStore` builds it without Alpine,
   so `node --test` can test it (ADR-0073 D3, D6).
   --------------------------------------------------------------------------- */
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import { parentRel } from "./wb-file-paths.ts";
import type { Messages } from "./wb-messages.ts";
import {
  droppedOfReply,
  entriesOfList,
  warningsOfReply,
  type VaultEntry,
  type VaultWarning,
} from "./wb-vault-entries.ts";
import { cloudOfReply, NO_CLOUD } from "./wb-vault-cloud.ts";
import { isRecord, readOfReply, type VaultRead } from "./wb-vault-view.ts";

/** Where the vault of the checkout is: `unknown` until the daemon answers.
 * `needs-password`: the vault of a project on another computer, open there,
 * which this page uses only after its password is given here. `changed` and
 * `gone`: the vault file changed or was deleted outside Ralphy. */
export type VaultState =
  | "unknown"
  | "none"
  | "closed"
  | "open"
  | "needs-password"
  | "changed"
  | "gone";

/** The verbs the store sends: the vault verbs, and the one that stops git
 * tracking a file of the vault. */
type VaultVerb =
  | "vault.state"
  | "vault.create"
  | "vault.open"
  | "vault.check"
  | "vault.password"
  | "vault.list"
  | "vault.add"
  | "vault.remove"
  | "vault.ignore"
  | "vault.read"
  | "vault.restore"
  | "vault.sides"
  | "vault.pick"
  | "vault.other"
  | "vault.copy"
  | "vault.discard"
  | "vault.cloud.send"
  | "vault.cloud.exclude"
  | "vault.cloud.pick"
  | "changes.untrack";

/** What `main.ts` gives the store. */
export type VaultStoreDeps = {
  /** The door for operator messages. */
  messages: Messages;
};

const STATES: readonly VaultState[] = ["none", "closed", "open", "changed", "gone"];

/** The vault file at the root of a checkout, which `Remove from git` untracks. */
const VAULT_FILE = ".ralphy.vault";

// The vault fields of a reply, narrowed where they enter: the shared reply
// types do not list the vault verbs. The daemon of another computer answers
// `granted: false` until the password is given from this one.
function stateOf(reply: DaemonReply): VaultState | null {
  const state = "state" in reply ? reply.state : undefined;
  const found = STATES.find((s) => s === state) ?? null;
  const granted = "granted" in reply ? reply.granted : undefined;
  return found === "open" && granted === false ? "needs-password" : found;
}

/** Whether a failed reply asks for the password of a vault on another computer. */
export function needsPassword(reply: DaemonReply | null) {
  const failure = reply !== null && "failure" in reply ? reply.failure : undefined;
  return isRecord(failure) && failure["code"] === "vault-password-again";
}

function rightOf(reply: DaemonReply): boolean | null {
  const value = "right" in reply ? reply.right : undefined;
  return typeof value === "boolean" ? value : null;
}

// The `tracked` of a reply: of the vault file in `vault.state`, of an entry in `vault.ignore`.
function trackedOf(reply: DaemonReply): boolean | null {
  const value = "tracked" in reply ? reply.tracked : undefined;
  return typeof value === "boolean" ? value : null;
}

function entriesOf(reply: DaemonReply): string[] {
  const value = "entries" in reply ? reply.entries : undefined;
  return Array.isArray(value) ? value.filter((e): e is string => typeof e === "string") : [];
}

// Sends one vault verb through the daemon door, read at the call: a test
// replaces the door's `observe`. No answer reads as a failure.
function send(verb: VaultVerb, payload: CommandPayload): Promise<DaemonReply | null> {
  return window.WBDaemon.observe(verb, payload).catch(() => null);
}

export function vaultStore(_deps: VaultStoreDeps) {
  return {
    // The checkout the modal shows: the project, and the agent worktree or "".
    repo: "",
    checkout: "",
    state: "unknown" as VaultState,
    // Whether git tracks the vault file, and whether this modal stopped it.
    tracked: false,
    removedFromGit: false,
    // The paths of the vault entries, while the vault is open.
    entries: [] as string[],
    // The facts of each entry, the earlier versions let go and the warnings
    // of the last `vault.list`, `vault.add`, `vault.remove` or `vault.ignore`.
    list: [] as VaultEntry[],
    dropped: 0,
    warnings: [] as VaultWarning[],
    // The entry the modal shows, at the version it shows; null when none.
    viewed: null as VaultRead | null,
    // The cloud copy of the vault, from the last reply that told it.
    cloud: NO_CLOUD,
    busy: false,
    // Whether the last `vault.check` answer was the password; null before and after others.
    right: null as boolean | null,
    // Why the last request failed, as a sentence; "" when it did not.
    error: "",

    // Reads the vault of the open project's selected checkout. False when no
    // project is open.
    readOpenCheckout() {
      const repo = window.Alpine.store("projects").openSlug;
      if (repo === null) return false;
      this.readCheckout(repo, window.Alpine.store("checkouts").checkoutOf(repo) ?? "");
      return true;
    },

    // Reads the vault of `repo` and its agent worktree `checkout` ("" for the primary).
    readCheckout(repo: string, checkout: string) {
      this.repo = repo;
      this.checkout = checkout;
      this.state = "unknown";
      this.tracked = false;
      this.removedFromGit = false;
      this.entries = [];
      this.list = [];
      this.dropped = 0;
      this.warnings = [];
      this.viewed = null;
      void this.load();
    },

    // Points the store at the open project's selected checkout, keeping what
    // it knows when that is the checkout it already shows. False when no
    // project is open.
    pointAtOpenCheckout() {
      const repo = window.Alpine.store("projects").openSlug;
      if (repo === null) return false;
      const checkout = window.Alpine.store("checkouts").checkoutOf(repo) ?? "";
      if (repo === this.repo && checkout === this.checkout) return true;
      return this.readOpenCheckout();
    },

    // Whether the open checkout's vault keeps the file at `rel`, as far as
    // the store knows: the tree marks such a row.
    holds(rel: string) {
      const repo = window.Alpine.store("projects").openSlug;
      if (repo === null || repo !== this.repo) return false;
      const checkout = window.Alpine.store("checkouts").checkoutOf(repo) ?? "";
      return checkout === this.checkout && this.entries.includes(rel);
    },

    payload(extra: CommandPayload = {}): CommandPayload {
      const where = window.WBDaemon.withCheckout({ repo: this.repo }, this.checkout);
      return { ...where, ...extra };
    },

    // Sends `verb` for this checkout and gives back its reply, which the store
    // keeps nowhere; null when no reply came.
    call(verb: VaultVerb, extra?: CommandPayload) {
      return send(verb, this.payload(extra));
    },

    // Sends `verb`; on success keeps the fields of the reply and returns true,
    // on a failure keeps its reason in `error`.
    async request(verb: VaultVerb, extra?: CommandPayload) {
      return (await this.requestReply(verb, extra)) !== null;
    },

    // `request`, which gives back the reply of a success and null on a failure.
    async requestReply(verb: VaultVerb, extra?: CommandPayload) {
      this.busy = true;
      this.error = "";
      const reply = await send(verb, this.payload(extra));
      this.busy = false;
      if (reply === null || WBFail.isError(reply)) {
        this.error = WBFail.cause(reply, "The daemon did not answer.");
        if (needsPassword(reply)) this.state = "needs-password";
        return null;
      }
      this.keep(reply);
      return reply;
    },

    keep(reply: DaemonReply) {
      const state = stateOf(reply);
      if (state !== null) this.keepState(state, reply);
      this.right = rightOf(reply);
      this.cloud = cloudOfReply(reply) ?? this.cloud;
      this.keepList(reply);
      const read = readOfReply(reply);
      if (read !== null) this.viewed = read;
    },

    keepState(state: VaultState, reply: DaemonReply) {
      this.state = state;
      this.entries = entriesOf(reply);
      this.tracked = trackedOf(reply) ?? this.tracked;
    },

    // Shows the entry at `path`, at the version `hash` or the current one.
    view(path: string, hash?: string) {
      return this.request("vault.read", hash === undefined ? { path } : { path, hash });
    },

    closeView() {
      this.viewed = null;
    },

    // The entries with their facts, from a reply that lists them.
    keepList(reply: DaemonReply) {
      const list = entriesOfList(reply);
      if (list === null) return;
      this.list = list;
      this.entries = list.map((entry) => entry.path);
      this.dropped = droppedOfReply(reply) ?? 0;
      this.warnings = warningsOfReply(reply) ?? [];
    },

    // Asks for the entries with their facts once the vault is open.
    async listWhenOpen(ok: boolean) {
      if (ok && this.state === "open") await this.request("vault.list");
      return ok;
    },

    // Reads the state, and the entries when the vault is open.
    async load() {
      return this.listWhenOpen(await this.request("vault.state"));
    },

    async create(password: string, confirm: string) {
      return this.listWhenOpen(await this.request("vault.create", { password, confirm }));
    },

    async open(password: string) {
      return this.listWhenOpen(await this.request("vault.open", { password }));
    },

    // Adds the file at `path` of the open checkout to the vault.
    async add(path: string) {
      if (!this.pointAtOpenCheckout()) return false;
      return this.repaintTree(path, await this.request("vault.add", { path }));
    },

    async remove(path: string) {
      return this.repaintTree(path, await this.request("vault.remove", { path }));
    },

    // After an add or a remove the level of the file is read again, which
    // puts the mark on its row or takes it off.
    repaintTree(path: string, ok: boolean) {
      if (ok) sendWindow(window, "workbench:tree-dirty", { rel: parentRel(path) });
      return ok;
    },

    // Writes the entry's path into `.gitignore`. True when git still tracks
    // the file, which `.gitignore` does not change; null on a failure.
    async ignore(path: string) {
      const reply = await this.requestReply("vault.ignore", { path });
      return reply === null ? null : trackedOf(reply) === true;
    },

    // Stops git tracking the file at `path`: it leaves the index and stays on
    // disk. Then reads the list again, whose warnings change.
    async untrack(path: string) {
      const ok = await this.request("changes.untrack", { paths: [path] });
      return ok && (await this.request("vault.list"));
    },

    // Sends the answer to the password check: true when it opens the vault, null on a failure.
    async check(password: string) {
      const sent = await this.request("vault.check", { password });
      return sent ? this.right : null;
    },

    // Locks the open vault with a new password. It needs no old password.
    changePassword(password: string, confirm: string) {
      return this.request("vault.password", { password, confirm });
    },

    // Stops git tracking the vault file; the operator commits the removal.
    async removeFromGit() {
      if (!(await this.request("changes.untrack", { paths: [VAULT_FILE] }))) return false;
      this.tracked = false;
      this.removedFromGit = true;
      return true;
    },
  };
}

/** The Alpine store `vault`. */
export type VaultStore = ReturnType<typeof vaultStore>;
