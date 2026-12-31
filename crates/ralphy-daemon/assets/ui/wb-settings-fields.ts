// What a field of the Settings dialog shows and sends: the choices of a list, the value of a
// control, and the values `config.get` answered.
import { WB_SETTINGS } from "./wb-settings.ts";
import type { Item, Scope, Section } from "./wb-settings.ts";

/** The choice of a list that removes the key. */
const UNSET = "unset";
/** A form control that a setting is changed with. */
export type Control = HTMLInputElement | HTMLSelectElement;
/** One choice of a list. */
export type Choice = { value: string; label: string };

/** Where the values of a section are saved; `scope` alone is its place in the list. */
export function savedScope(sec: Section): Scope {
  return sec.perProject === true ? "project" : sec.scope;
}

/** The value a field shows while nothing is stored. */
export function emptyValue(it: Item): unknown {
  return it.type === "select" ? UNSET : it.default;
}

/** Whether `value` removes the key instead of storing it. */
export function removesKey(value: unknown): boolean {
  return value === "" || value === UNSET || value == null;
}

/** A flat map of each key to the value it shows while nothing is stored. */
export function emptyValues(): Record<string, unknown> {
  const items = WB_SETTINGS.flatMap((sec) => sec.items);
  return Object.fromEntries(items.map((it) => [it.key, emptyValue(it)]));
}

/** The keys of one store: this browser's, or the open project's. */
export function keysSavedIn(scope: Scope): Set<string> {
  const sections = WB_SETTINGS.filter((sec) => savedScope(sec) === scope);
  return new Set(sections.flatMap((sec) => sec.items.map((it) => it.key)));
}

/**
 * The choices of a list: the default first, which removes the key, then the schema's, then a
 * stored value that is not one of them, so the list never shows another value in its place.
 */
export function listChoices(it: Item, stored: unknown): Choice[] {
  const named = typeof it.default === "string" && it.default !== "";
  const first = { value: UNSET, label: `Default (${named ? it.default : "not set"})` };
  const values = [...(it.options ?? [])];
  if (typeof stored === "string" && !removesKey(stored) && !values.includes(stored)) {
    values.push(stored);
  }
  return [first, ...values.map((value) => ({ value, label: value }))];
}

const isCheckbox = (el: Control): el is HTMLInputElement => el.type === "checkbox";

/** What the operator put in a control. */
export function controlValue(el: Control): string | boolean {
  return isCheckbox(el) ? el.checked : el.value;
}

/**
 * Put `value` in a control. Alpine writes a bound control only when the bound value changes, so
 * a refused edit would stay on the screen.
 */
export function showInControl(el: Control, value: unknown) {
  if (isCheckbox(el)) el.checked = value === true;
  else el.value = typeof value === "string" || typeof value === "number" ? String(value) : "";
}

/**
 * The controls that hold an edit newer than the stored value: the page writes no value over them.
 * `value` is the last one that was sent, or the stored one once that save ended.
 */
export type Edits = Map<Control, { key: string; value: unknown }>;

/** The value a text or number field shows: its own while it holds an edit. */
export function valueShown(edits: Edits, el: Control, stored: unknown): unknown {
  return edits.has(el) ? el.value : stored;
}

/** Whether a check box shows on. */
export function onShown(edits: Edits, el: HTMLInputElement, stored: unknown): boolean {
  return edits.has(el) ? el.checked : stored === true;
}

/** Whether `option` is the one its list shows. */
export function choiceShown(edits: Edits, option: HTMLOptionElement, stored: unknown): boolean {
  const list = option.closest("select");
  return list !== null && edits.has(list) ? list.value === option.value : option.value === stored;
}

/** Whether a number field holds text that is no number; its `value` is "" then. */
export function isUnreadable(el: { validity?: { badInput: boolean } }): boolean {
  return el.validity?.badInput === true;
}

/** What the page says about a secret it never receives: `reply` is its mask, or why no read. */
function secretState(reply: unknown): string {
  if (typeof reply !== "string" || reply === "") return "Not set";
  return reply.startsWith("(") ? "Could not be read" : "Set";
}

/**
 * The project's values from a `config.get` reply over `settings`. A key the page does not have
 * is left out, and the mask of a secret never reaches the page's values.
 */
export function copyProjectConfig(
  settings: Record<string, unknown>,
  cfg: { [key: string]: JsonValue | undefined },
) {
  const items = WB_SETTINGS.flatMap((sec) => sec.items);
  for (const it of items) {
    if (!(it.key in cfg)) continue;
    const value = cfg[it.key];
    settings[it.key] = it.type === "secret" ? secretState(value) : (value ?? emptyValue(it));
  }
}
