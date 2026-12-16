/* ---------------------------------------------------------------------------
   The vault profiles of the secrets section (ADR-0092 D17): the chips of a
   secret, the menu that changes them, and the line that names a variable two
   secrets of one profile give.

   The chips and the line are bindings of `wbVaultSecrets`, which owns the
   list; this module gives them their rules. The menu is one element for the
   whole list (ADR-0073, amendment 3): a chip sends
   `workbench:vault-profiles-open`, and each change of the menu sends
   `workbench:vault-profiles-save`, which the secrets section saves.
   `main.ts` registers `wbVaultProfiles`.
   --------------------------------------------------------------------------- */
import { component } from "./wb-alpine.ts";
import { sendWindow } from "./wb-events.ts";
import type { Secret, SecretField } from "./wb-vault-secrets.ts";

/** The profile every vault has; a command that names none gets it. */
export const DEV_PROFILE = "dev";

// `is_profile` in `vault/secrets.rs`: the daemon refuses any other name.
const PROFILE_NAME = /^[a-z0-9][a-z0-9_-]{0,31}$/u;

/** One chip of a secret; `none` is the chip of a secret in no profile. */
export type ProfileChip = { name: string; none: boolean };

/** Where a menu hangs, in the coordinates of the viewport. */
export type MenuPlace = { top: string; left: string };

/** What a chip sends to open the menu for its secret. */
export type ProfilesOpen = {
  secret: string;
  profiles: string[];
  /** The profiles the menu lists. */
  known: string[];
  anchor: HTMLElement;
};

/** What the menu sends: the secret is in exactly these profiles. */
export type ProfilesSave = { secret: string; profiles: string[] };

const NO_PROFILE: ProfileChip = { name: "No profile", none: true };

/** The profiles `secret` is in, as a new list. */
export const profilesOf = (secret: Secret): string[] => [...(secret.profiles ?? [])];

export const isIn = (secret: Secret, profile: string) => profilesOf(secret).includes(profile);

export function chipsOf(secret: Secret): ProfileChip[] {
  const profiles = profilesOf(secret);
  if (profiles.length === 0) return [NO_PROFILE];
  return profiles.map((name) => ({ name, none: false }));
}

/** `dev`, then every profile a secret is in, sorted. */
export function knownProfiles(secrets: readonly Secret[]): string[] {
  const used = new Set(secrets.flatMap((s) => profilesOf(s)));
  used.delete(DEV_PROFILE);
  return [DEV_PROFILE, ...[...used].toSorted()];
}

// `variable_name` in `vault/verbs/cli.rs`: the field's own variable, else
// `<SECRET>_<FIELD>` in upper case, each character not an ASCII letter or digit as `_`.
export function variableName(secret: Secret, field: SecretField): string {
  if (field.env !== null && field.env !== "") return field.env;
  const each = Array.from(`${secret.name}_${field.name}`);
  return each.map((c) => (/^[A-Za-z0-9]$/u.test(c) ? c.toUpperCase() : "_")).join("");
}

/** The variables a command gets from `secret`: one per field with a value. */
export function variablesOf(secret: Secret): string[] {
  return secret.fields.filter((f) => f.set).map((f) => variableName(secret, f));
}

// A variable of `secret` that an earlier secret of `profile` gives, as the line.
function clashIn(secrets: readonly Secret[], secret: Secret, profile: string): string {
  const earlier = secrets.slice(0, secrets.indexOf(secret));
  for (const name of variablesOf(secret)) {
    const key = name.toLowerCase();
    const first = earlier.find(
      (s) => isIn(s, profile) && variablesOf(s).some((v) => v.toLowerCase() === key),
    );
    if (first !== undefined) return `⚠ ${name} is also in "${first.name}" for ${profile}.`;
  }
  return "";
}

/** The line of the second of two secrets of one profile that give one variable; "" for
 *  none. Windows reads variable names without case, so the daemon compares them so. */
export function collisionLine(secrets: readonly Secret[], secret: Secret): string {
  for (const profile of profilesOf(secret)) {
    const line = clashIn(secrets, secret, profile);
    if (line !== "") return line;
  }
  return "";
}

/** Under `anchor`, its left edge on the anchor's. */
export function placeBelow(anchor: HTMLElement): MenuPlace {
  const r = anchor.getBoundingClientRect();
  return { top: `${r.bottom + 4}px`, left: `${r.left}px` };
}

export function wbVaultProfiles() {
  return component([], {
    open: false,
    secret: "",
    // The profiles the secret is in, as the menu shows them.
    chosen: [] as string[],
    names: [] as string[],
    place: { top: "0px", left: "0px" },
    adding: false,
    newName: "",

    show(detail: ProfilesOpen) {
      this.secret = detail.secret;
      this.chosen = [...detail.profiles];
      this.names = [...detail.known];
      this.place = placeBelow(detail.anchor);
      this.adding = false;
      this.newName = "";
      this.open = true;
    },
    close() {
      this.open = false;
      this.adding = false;
    },
    placeStyle() {
      return this.place;
    },
    isOn(name: string) {
      return this.chosen.includes(name);
    },
    toggle(name: string) {
      const on = this.chosen.includes(name);
      this.chosen = on ? this.chosen.filter((n) => n !== name) : [...this.chosen, name];
      this.save();
    },
    canStartNew() {
      return !this.adding;
    },
    startNew() {
      this.adding = true;
      this.newName = "";
    },
    nameBad() {
      return this.newName !== "" && !PROFILE_NAME.test(this.newName);
    },
    addBlocked() {
      return !PROFILE_NAME.test(this.newName);
    },
    // A new profile is listed and the secret is put in it.
    addNew() {
      if (this.addBlocked()) return;
      const name = this.newName;
      this.adding = false;
      this.newName = "";
      if (!this.names.includes(name)) this.names = [...this.names, name];
      if (this.chosen.includes(name)) return;
      this.chosen = [...this.chosen, name];
      this.save();
    },
    save() {
      const profiles = [...this.chosen];
      sendWindow(window, "workbench:vault-profiles-save", { secret: this.secret, profiles });
    },
  });
}
