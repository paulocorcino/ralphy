/* ---------------------------------------------------------------------------
   The secrets section of the vault modal: the secrets of the open vault, each
   with its text and hidden fields (ADR-0092).

   A list reply never holds a hidden value: Show and Copy ask `vault.reveal`,
   and the value stays in `revealed` only while it is shown. The modal's close
   (`workbench:vault-close`) clears `revealed` and the form, and a reveal that
   answers after it is dropped. The form holds a typed value only until the
   save is sent; a field the form drops is removed after the save.
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import { sendWindow } from "./wb-events.ts";
import { WBFail } from "./wb-fail.ts";
import {
  chipsOf,
  collisionLine,
  knownProfiles,
  profilesOf,
  type ProfileChip,
  type ProfilesSave,
} from "./wb-vault-profiles.ts";

/** The kind of a field: its value is shown, or it is hidden until Show. */
export type SecretFieldKind = "text" | "hidden";

/** One field of a secret, as `vault.secrets` lists it. A hidden field has no value. */
export type SecretField = {
  name: string;
  kind: SecretFieldKind;
  env: string | null;
  /** The variable a command gets the field as; an older peer sends none. */
  variable?: string;
  set: boolean;
  value: string | null;
};

/** A secret as `vault.secrets` lists it, with the vault profiles it is in; an older
 *  peer sends no `profiles`. */
export type Secret = { name: string; fields: SecretField[]; profiles?: string[] };

/** One row of the form. `before` and `kindBefore` are what the row started with. */
export type FormRow = {
  /** Keeps the row's inputs when its name changes. */
  id: number;
  name: string;
  kind: SecretFieldKind;
  env: string;
  value: string;
  before: string;
  kindBefore: SecretFieldKind;
  /** The field is in the vault: its name is fixed, a rename is a drop and an add. */
  kept: boolean;
  /** The vault holds a hidden value for the field that the row has not loaded. */
  stored: boolean;
};

/** `fields` names the fields the secret had when the form opened. */
export type SecretForm = { name: string; isNew: boolean; rows: FormRow[]; fields: string[] };

/** The verbs of this section. */
type SecretVerb =
  | "vault.secrets"
  | "vault.reveal"
  | "vault.secret.save"
  | "vault.secret.remove"
  | "vault.field.remove";

const DOTS = "••••••••";
const COPY_FAILED = "The value could not be copied.";

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null;

function fieldOf(raw: unknown): SecretField | null {
  if (!isRecord(raw)) return null;
  const { name, kind, env, variable, set, value } = raw;
  if (typeof name !== "string" || (kind !== "text" && kind !== "hidden")) return null;
  return {
    name,
    kind,
    env: typeof env === "string" ? env : null,
    ...(typeof variable === "string" ? { variable } : {}),
    set: set === true,
    value: typeof value === "string" ? value : null,
  };
}

function secretOf(raw: unknown): Secret | null {
  if (!isRecord(raw)) return null;
  const { name, fields, profiles } = raw;
  if (typeof name !== "string" || !Array.isArray(fields)) return null;
  const listed: unknown[] = Array.isArray(profiles) ? profiles : [];
  return {
    name,
    fields: fields.flatMap((f: unknown) => fieldOf(f) ?? []),
    profiles: listed.filter((p): p is string => typeof p === "string"),
  };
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
  const env = field.env ?? "";
  const stored = kind === "hidden" && field.set;
  return {
    id: lastRowId,
    name,
    kind,
    env,
    value,
    before: value,
    kindBefore: kind,
    kept: true,
    stored,
  };
}

const newRow = (name: string, kind: SecretFieldKind): FormRow => ({
  id: (lastRowId += 1),
  name,
  kind,
  env: "",
  value: "",
  before: "",
  kindBefore: kind,
  kept: false,
  stored: false,
});

/** Whether the save sends the row's value: a new kind drops the values of the old one. */
const sendsValue = (row: FormRow) =>
  row.value !== row.before || (row.kind !== row.kindBefore && row.value !== "");

/** The payload field of a row: a value that did not change is left out. */
function payloadField(row: FormRow): CommandPayload {
  return {
    name: row.name,
    kind: row.kind,
    ...(row.env === "" ? {} : { env: row.env }),
    ...(sendsValue(row) ? { value: row.value } : {}),
  };
}

/** The fields of the secret that the form dropped. */
const droppedFields = (form: SecretForm) =>
  form.fields.filter((name) => !form.rows.some((row) => row.name === name));

/** Writes `text` to the clipboard; false when the browser refuses or has no clipboard. */
export async function copied(text: string): Promise<boolean> {
  // oxlint-disable-next-line typescript/no-unnecessary-condition -- absent when insecure
  if (navigator.clipboard === undefined) return false;
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

/** The pair of rows that name the same variable, as a sentence; "" for none. Windows reads
 *  variable names without case, so the daemon compares them without case. */
export function clashText(rows: readonly FormRow[]): string {
  const seen = new Map<string, string>();
  for (const row of rows) {
    if (row.env === "") continue;
    const key = row.env.toLowerCase();
    const first = seen.get(key);
    if (first !== undefined) {
      return `The fields ${first} and ${row.name} use the same variable name ${row.env}.`;
    }
    seen.set(key, row.name);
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
    // Counts the closes of the modal: a reveal sent before a close is not shown.
    shownGeneration: 0,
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
      this.shownGeneration += 1;
      this.revealed = {};
      this.form = null;
    },
    isEmpty() {
      return this.secrets.length === 0;
    },
    // The empty line goes while the form of a new secret is open.
    emptyShown() {
      return this.isEmpty() && !this.editing();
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

    chipsOf(secret: Secret) {
      return chipsOf(secret);
    },
    chipClass(chip: ProfileChip) {
      return { none: chip.none };
    },
    openProfiles(secret: Secret, anchor: HTMLElement) {
      const profiles = profilesOf(secret);
      const known = knownProfiles(this.secrets);
      sendWindow(window, "workbench:vault-profiles-open", {
        secret: secret.name,
        profiles,
        known,
        anchor,
      });
    },
    // The fields stay: a save with no `fields` changes only the profiles.
    async saveProfiles(change: ProfilesSave) {
      await this.request("vault.secret.save", change);
    },
    collisionOf(secret: Secret) {
      return collisionLine(this.secrets, secret);
    },
    hasCollision(secret: Secret) {
      return this.collisionOf(secret) !== "";
    },

    envText(field: SecretField) {
      return field.env ?? "";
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
      const generation = this.shownGeneration;
      const value = await this.currentValue(secret, field);
      if (value === null || generation !== this.shownGeneration) return;
      this.revealed = { ...this.revealed, [key]: value };
    },
    // `navigator.clipboard` is undefined on an insecure non-loopback origin, and
    // the call is the operator's own click (the clipboard contract of the guide).
    async copy(secret: Secret, field: SecretField) {
      const value = await this.currentValue(secret, field);
      if (value === null) return;
      if (!(await copied(value))) this.error = COPY_FAILED;
    },

    newSecret() {
      this.form = { name: "", isNew: true, rows: [newRow("value", "hidden")], fields: [] };
    },
    edit(secret: Secret) {
      const fields = secret.fields.map((f) => f.name);
      this.form = { name: secret.name, isNew: false, rows: secret.fields.map(rowOf), fields };
    },
    addField() {
      this.form?.rows.push(newRow("", "text"));
    },
    dropRow(row: FormRow) {
      if (this.form !== null) this.form.rows = this.form.rows.filter((r) => r !== row);
    },
    // A secret keeps at least one field, so the last row stays.
    dropBlocked() {
      return this.form === null || this.form.rows.length <= 1;
    },
    // A new secret with the name of a secret in the vault would change that secret.
    nameTaken() {
      const form = this.form;
      return form !== null && form.isNew && this.secrets.some((s) => s.name === form.name);
    },
    cancel() {
      this.form = null;
    },
    // A kept hidden field shows dots while its value is in the vault and not in the row.
    placeholderOf(row: FormRow) {
      return this.canLoad(row) ? DOTS : "Value";
    },
    canLoad(row: FormRow) {
      return row.stored && row.kind === row.kindBefore && row.value === "";
    },
    // Puts the stored value into the row; the save then sends it as an edited value.
    async load(row: FormRow) {
      const form = this.form;
      if (form === null) return;
      const generation = this.shownGeneration;
      const reply = await this.request("vault.reveal", { secret: form.name, field: row.name });
      const value = reply === null ? null : valueOfReveal(reply);
      if (value === null || generation !== this.shownGeneration || this.form !== form) return;
      row.value = value;
    },
    kindClass(row: FormRow, kind: SecretFieldKind) {
      return { on: row.kind === kind };
    },
    setKind(row: FormRow, kind: SecretFieldKind) {
      row.kind = kind;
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
      if (this.busy || form.name === "" || form.rows.length === 0) return true;
      return this.hasClash() || this.nameTaken();
    },
    async save() {
      const form = this.form;
      if (form === null || this.saveBlocked()) return;
      const fields = form.rows.map(payloadField);
      const reply = await this.request("vault.secret.save", { secret: form.name, fields });
      if (reply === null) return;
      this.form = null;
      this.revealed = {};
      await this.removeDropped(form);
    },
    // One removal after the other; the first refusal stops them and stays on show.
    async removeDropped(form: SecretForm) {
      for (const field of droppedFields(form)) {
        const removed = await this.request("vault.field.remove", { secret: form.name, field });
        if (removed === null) return;
      }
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
    // The vault keeps no secret without a field, so the last field goes with its secret.
    async removeField(secret: Secret, field: SecretField) {
      if (secret.fields.length === 1) return this.removeSecret(secret);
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
