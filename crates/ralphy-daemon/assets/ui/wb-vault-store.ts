/* ---------------------------------------------------------------------------
   The vault of the open checkout: the Alpine store `vault` (ADR-0092).

   The store is the one owner of this fact in the page. Its fields change only
   through its own methods. The vault modal (wb-vault-dialog.ts) calls
   `readOpenCheckout` when it opens, reads the fields and calls the verbs.
   The daemon holds the vault: the store sends `vault.state`, `vault.create`,
   `vault.open` and `vault.attributes` and keeps what they answer. A password
   passes through `create` and `open` to the request and is never kept here.

   `main.ts` registers it as `vault`. `vaultStore` builds it without Alpine,
   so `node --test` can test it (ADR-0073 D3, D6).
   --------------------------------------------------------------------------- */
import { WBFail } from "./wb-fail.ts";
import type { Messages } from "./wb-messages.ts";

/** Where the vault of the checkout is: `unknown` until the daemon answers. */
export type VaultState = "unknown" | "none" | "closed" | "open";

/** The vault verbs the store sends. */
type VaultVerb =
  | "vault.state"
  | "vault.create"
  | "vault.open"
  | "vault.attributes"
  | "vault.check"
  | "vault.password";

/** What `main.ts` gives the store. */
export type VaultStoreDeps = {
  /** The door for operator messages. */
  messages: Messages;
};

const STATES: readonly VaultState[] = ["none", "closed", "open"];

// The vault fields of a reply, narrowed where they enter: the shared reply
// types do not list the vault verbs, which no peer answers.
function stateOf(reply: DaemonReply): VaultState | null {
  const state = "state" in reply ? reply.state : undefined;
  return STATES.find((s) => s === state) ?? null;
}

function attributesOf(reply: DaemonReply): boolean | null {
  const value = "gitattributes" in reply ? reply.gitattributes : undefined;
  return typeof value === "boolean" ? value : null;
}

function rightOf(reply: DaemonReply): boolean | null {
  const value = "right" in reply ? reply.right : undefined;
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
    // Whether `.gitattributes` marks the vault file as binary.
    gitattributes: true,
    // The paths of the vault entries, while the vault is open.
    entries: [] as string[],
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
      this.entries = [];
      void this.load();
    },

    payload(extra: CommandPayload = {}): CommandPayload {
      const where = window.WBDaemon.withCheckout({ repo: this.repo }, this.checkout);
      return { ...where, ...extra };
    },

    // Sends `verb`; on success keeps the fields of the reply and returns true,
    // on a failure keeps its reason in `error`.
    async request(verb: VaultVerb, extra?: CommandPayload) {
      this.busy = true;
      this.error = "";
      const reply = await send(verb, this.payload(extra));
      this.busy = false;
      if (reply === null || WBFail.isError(reply)) {
        this.error = WBFail.cause(reply, "The daemon did not answer.");
        return false;
      }
      this.keep(reply);
      return true;
    },

    keep(reply: DaemonReply) {
      const state = stateOf(reply);
      if (state !== null) {
        this.state = state;
        this.entries = entriesOf(reply);
      }
      this.right = rightOf(reply);
      const attributes = attributesOf(reply);
      if (attributes !== null) this.gitattributes = attributes;
    },

    load() {
      return this.request("vault.state");
    },

    create(password: string, confirm: string) {
      return this.request("vault.create", { password, confirm });
    },

    open(password: string) {
      return this.request("vault.open", { password });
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

    // Writes the `.ralphy.vault binary` line into `.gitattributes`.
    addAttributes() {
      return this.request("vault.attributes");
    },
  };
}

/** The Alpine store `vault`. */
export type VaultStore = ReturnType<typeof vaultStore>;
