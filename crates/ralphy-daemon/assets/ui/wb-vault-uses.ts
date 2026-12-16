/* ---------------------------------------------------------------------------
   The record of uses of the vault modal: each `ralphy vault run`, `shell` and
   `set` of the open vault, the newest first, with its secret, its program, its
   profile, its time and where it came from (ADR-0092 D13, D17).

   The daemon sends the record with the reply of `vault.secrets`; a record never
   holds a value or a variable. `main.ts` registers the component.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { WBFail } from "./wb-fail.ts";
import { formatModified } from "./wb-properties-format.ts";

/** The command of the CLI that used the vault. */
export type VaultUseVerb = "run" | "shell" | "set";

/** One line of the record of uses. */
export type VaultUse = {
  verb: VaultUseVerb;
  secret: string;
  program: string;
  args: string[];
  /** RFC 3339. */
  time: string;
  /** The console or run the command ran in, or `terminal`. */
  origin: string;
  /** The vault profile the command used. */
  profile?: string;
};

const TERMINAL = "terminal";

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null;

const isText = (value: unknown): value is string => typeof value === "string";

const isVerb = (value: unknown): value is VaultUseVerb =>
  value === "run" || value === "shell" || value === "set";

function useOf(raw: unknown): VaultUse | null {
  if (!isRecord(raw)) return null;
  const { verb, secret, program, args, time, origin, profile } = raw;
  if (!isVerb(verb)) return null;
  if (!isText(secret) || !isText(program) || !isText(time) || !isText(origin)) return null;
  if (!Array.isArray(args) || !args.every((arg) => isText(arg))) return null;
  const use: VaultUse = { verb, secret, program, args, time, origin };
  if (isText(profile)) use.profile = profile;
  return use;
}

/** The record of uses of a `vault.secrets` reply; null for another reply. */
export function usesOfReply(reply: DaemonReply): VaultUse[] | null {
  const value = "uses" in reply ? reply.uses : undefined;
  if (!Array.isArray(value)) return null;
  return value.flatMap((raw: unknown) => useOf(raw) ?? []);
}

/** The command line of a use, or the command of the CLI, and the profile it used. */
export function programText(use: VaultUse): string {
  const line = [use.program, ...use.args].join(" ").trim();
  const command = line === "" ? verbText(use.verb) : line;
  return use.profile === undefined ? command : `${command} · profile ${use.profile}`;
}

function verbText(verb: VaultUseVerb): string {
  switch (verb) {
    case "run":
      return "Run from the command line";
    case "shell":
      return "Shell from the command line";
    case "set":
      return "Set from the command line";
    default:
      return verb satisfies never;
  }
}

export function originText(use: VaultUse): string {
  return use.origin === TERMINAL ? "From a terminal" : `From ${use.origin}`;
}

export function wbVaultUses() {
  return component([], {
    records: [] as VaultUse[],
    // The checkout whose record `records` holds: "" before the first read.
    loadedFor: "",

    shown() {
      return this.$store.vault.state === "open";
    },
    // Reads the record when the vault turns open for a checkout not read yet.
    sync() {
      const vault = this.$store.vault;
      const key = `${vault.repo}\u0000${vault.checkout}`;
      if (vault.state !== "open" || this.loadedFor === key) return;
      this.loadedFor = key;
      void this.load();
    },
    reset() {
      this.records = [];
      this.loadedFor = "";
    },
    // A failed read leaves the record empty: the secrets section shows the reason.
    async load() {
      const payload = this.$store.vault.payload();
      const reply = await window.WBDaemon.observe("vault.secrets", payload).catch(() => null);
      if (reply === null || WBFail.isError(reply)) return;
      this.records = usesOfReply(reply) ?? [];
    },
    hasRecords() {
      return this.records.length > 0;
    },
    isEmpty() {
      return this.records.length === 0;
    },
    recordKey(record: VaultUse) {
      return `${record.time}\u0000${record.secret}\u0000${this.records.indexOf(record)}`;
    },
    commandText(record: VaultUse) {
      return programText(record);
    },
    timeText(record: VaultUse) {
      return formatModified(Date.parse(record.time));
    },
    fromText(record: VaultUse) {
      return originText(record);
    },
  });
}
