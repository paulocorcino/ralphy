/* ---------------------------------------------------------------------------
   The secrets section of the vault modal: the secrets of the open vault, each
   with its text and hidden fields (ADR-0092).

   A list reply never holds a hidden value: Show and Copy ask `vault.reveal`,
   and the value stays in `revealed` only while it is shown. The modal's close
   (`workbench:vault-close`) clears `revealed` and the form. The form holds a
   typed value only until the save is sent.
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import { WBFail } from "./wb-fail.ts";

/** The kind of a field: its value is shown, or it is hidden until Show. */
export type SecretFieldKind = "text" | "hidden";

/** One field of a secret, as `vault.secrets` lists it. A hidden field has no value. */
export type SecretField = {
  name: string;
  kind: SecretFieldKind;
  env: string | null;
  set: boolean;
  value: string | null;
};

export type Secret = { name: string; fields: SecretField[] };

/** One row of the form. `before` is the value the row started with. */
export type FormRow = {
  /** Keeps the row's inputs when its name changes. */
  id: number;
  name: string;
  kind: SecretFieldKind;
  env: string;
  value: string;
  before: string;
};

export type SecretForm = { name: string; isNew: boolean; rows: FormRow[] };

/** The verbs of this section. */
type SecretVerb =
  | "vault.secrets"
  | "vault.reveal"
  | "vault.secret.save"
  | "vault.secret.remove"
  | "vault.field.remove";

const DOTS = "••••••••";

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null;

function fieldOf(raw: unknown): SecretField | null {
  if (!isRecord(raw)) return null;
  const { name, kind, env, set, value } = raw;
  if (typeof name !== "string" || (kind !== "text" && kind !== "hidden")) return null;
  return {
    name,
    kind,
    env: typeof env === "string" ? env : null,
    set: set === true,
    value: typeof value === "string" ? value : null,
  };
}

function secretOf(raw: unknown): Secret | null {
  if (!isRecord(raw)) return null;
  const { name, fields } = raw;
  if (typeof name !== "string" || !Array.isArray(fields)) return null;
  return { name, fields: fields.flatMap((f: unknown) => fieldOf(f) ?? []) };
}

/** The secrets of a reply of one of this section's verbs; null for another reply. */
export function secretsOfReply(reply: DaemonReply): Secret[] | null {
  const value = "secrets" in reply ? reply.secrets : undefined;
  if (!Array.isArray(value)) return null;
  return value.flatMap((raw: unknown) => secretOf(raw) ?? []);
}

/** The hidden value of a `vault.reveal` reply; null when the field has none. */
function valueOfReveal(reply: DaemonReply): string | null {
  const value = "value" in reply ? reply.value : undefined;
  return typeof value === "string" ? value : null;
}

const keyOf = (secret: Secret, field: SecretField) => `${secret.name}\u0000${field.name}`;

let lastRowId = 0;

function rowOf(field: SecretField): FormRow {
  const value = field.kind === "text" ? (field.value ?? "") : "";
  lastRowId += 1;
  const { name, kind } = field;
  return { id: lastRowId, name, kind, env: field.env ?? "", value, before: value };
}

const newRow = (name: string, kind: SecretFieldKind): FormRow => ({
  id: (lastRowId += 1),
  name,
  kind,
  env: "",
  value: "",
  before: "",
});

/** The payload field of a row: a value that did not change is left out. */
function payloadField(row: FormRow): CommandPayload {
  return {
    name: row.name,
    kind: row.kind,
    ...(row.env === "" ? {} : { env: row.env }),
    ...(row.value === row.before ? {} : { value: row.value }),
  };
}

/** The pair of rows that name the same variable, as a sentence; "" for none. */
export function clashText(rows: readonly FormRow[]): string {
  const seen = new Map<string, string>();
  for (const row of rows) {
    if (row.env === "") continue;
    const first = seen.get(row.env);
    if (first !== undefined) {
      return `The fields ${first} and ${row.name} use the same variable name ${row.env}.`;
    }
    seen.set(row.env, row.name);
  }
  return "";
}

export function wbVaultSecrets() {
  return component([], {
    secrets: [] as Secret[],
    // The hidden values on show, by secret and field.
    revealed: emptyRecord<string>(),
    form: null as SecretForm | null,
    // The checkout whose secrets `secrets` holds: "" before the first read.
    loadedFor: "",
    busy: false,
    error: "",

    shown() {
      return this.$store.vault.state === "open";
    },
    // Reads the secrets when the vault turns open for a checkout not read yet.
    sync() {
      const vault = this.$store.vault;
      const key = `${vault.repo}\u0000${vault.checkout}`;
      if (vault.state !== "open" || this.loadedFor === key) return;
      this.loadedFor = key;
      void this.request("vault.secrets");
    },
    reset() {
      this.secrets = [];
      this.loadedFor = "";
      this.hideAll();
    },
    hideAll() {
      this.revealed = {};
      this.form = null;
    },
    isEmpty() {
      return this.secrets.length === 0;
    },
    editing() {
      return this.form !== null;
    },

    // Sends `verb`; on success returns the reply, on a failure keeps its reason.
    async request(verb: SecretVerb, extra?: CommandPayload) {
      this.busy = true;
      this.error = "";
      const payload = this.$store.vault.payload(extra);
      const reply = await window.WBDaemon.observe(verb, payload).catch(() => null);
      this.busy = false;
      if (reply === null || WBFail.isError(reply)) {
        this.error = WBFail.cause(reply, "The daemon did not answer.");
        return null;
      }
      const list = secretsOfReply(reply);
      if (list !== null) this.secrets = list;
      return reply;
    },

    envText(field: SecretField) {
      return field.env === null ? "" : `Variable ${field.env}`;
    },
    isHidden(field: SecretField) {
      return field.kind === "hidden";
    },
    canShow(secret: Secret, field: SecretField) {
      return field.kind === "hidden" && field.set && !(keyOf(secret, field) in this.revealed);
    },
    canHide(secret: Secret, field: SecretField) {
      return keyOf(secret, field) in this.revealed;
    },
    valueText(secret: Secret, field: SecretField) {
      if (field.kind === "text") return field.value ?? "";
      if (!field.set) return "Not set";
      return this.revealed[keyOf(secret, field)] ?? DOTS;
    },

    // The current value of a field: a text field has it, a hidden one is asked for.
    async currentValue(secret: Secret, field: SecretField) {
      if (field.kind === "text") return field.value ?? "";
      const shown = this.revealed[keyOf(secret, field)];
      if (shown !== undefined) return shown;
      const reply = await this.request("vault.reveal", { secret: secret.name, field: field.name });
      return reply === null ? null : valueOfReveal(reply);
    },
    async toggle(secret: Secret, field: SecretField) {
      const key = keyOf(secret, field);
      if (key in this.revealed) {
        const kept = Object.entries(this.revealed).filter(([k]) => k !== key);
        this.revealed = Object.fromEntries(kept);
        return;
      }
      const value = await this.currentValue(secret, field);
      if (value !== null) this.revealed = { ...this.revealed, [key]: value };
    },
    // `navigator.clipboard` is undefined on an insecure non-loopback origin, and
    // the call is the operator's own click (the clipboard contract of the guide).
    async copy(secret: Secret, field: SecretField) {
      const value = await this.currentValue(secret, field);
      if (value === null) return;
      // oxlint-disable-next-line typescript/no-unnecessary-condition -- absent when insecure
      navigator.clipboard?.writeText(value).catch(() => {});
    },

    newSecret() {
      this.form = { name: "", isNew: true, rows: [newRow("value", "hidden")] };
    },
    edit(secret: Secret) {
      this.form = { name: secret.name, isNew: false, rows: secret.fields.map(rowOf) };
    },
    addField() {
      this.form?.rows.push(newRow("", "text"));
    },
    dropRow(row: FormRow) {
      if (this.form !== null) this.form.rows = this.form.rows.filter((r) => r !== row);
    },
    cancel() {
      this.form = null;
    },
    inputType(row: FormRow) {
      return row.kind === "hidden" ? "password" : "text";
    },
    clash() {
      return this.form === null ? "" : clashText(this.form.rows);
    },
    hasClash() {
      return this.clash() !== "";
    },
    saveBlocked() {
      const form = this.form;
      if (form === null) return true;
      return this.busy || form.name === "" || form.rows.length === 0 || this.hasClash();
    },
    async save() {
      const form = this.form;
      if (form === null || this.saveBlocked()) return;
      const fields = form.rows.map(payloadField);
      const reply = await this.request("vault.secret.save", { secret: form.name, fields });
      if (reply === null) return;
      this.form = null;
      this.revealed = {};
    },

    async removeSecret(secret: Secret) {
      const ok = await this.$store.modals.askConfirm({
        title: "Remove secret",
        message: `Remove the secret “${secret.name}” and all of its fields from the vault?`,
        confirmLabel: "Remove",
        danger: true,
      });
      if (!ok) return;
      await this.request("vault.secret.remove", { secret: secret.name });
      this.revealed = {};
    },
    async removeField(secret: Secret, field: SecretField) {
      const ok = await this.$store.modals.askConfirm({
        title: "Remove field",
        message: `Remove the field “${field.name}” of the secret “${secret.name}”?`,
        confirmLabel: "Remove",
        danger: true,
      });
      if (!ok) return;
      await this.request("vault.field.remove", { secret: secret.name, field: field.name });
      this.revealed = {};
    },
  });
}
