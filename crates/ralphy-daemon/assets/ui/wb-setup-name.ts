/* ---------------------------------------------------------------------------
   The daemon name of setup step 1 (ADR-0102 D7): the rule the page shows
   under the field, and the problem it shows while the operator types. The
   rule is `validate_name` in `crates/ralphy-daemon/src/identity.rs`, which
   stays the authority: it also refuses a reserved word.
   --------------------------------------------------------------------------- */

/** The most characters a daemon name has: `NAME_MAX` in `identity.rs`. */
export const NAME_MAX = 32;

/** The rule, shown under the name field. */
export const NAME_RULE = `Lowercase letters, digits and hyphens. At most ${NAME_MAX} characters.`;

/** What is wrong with `raw` as a daemon name, or "" when nothing is. The
 * daemon lowercases the name, so a capital letter is not a problem. */
export function nameProblem(raw: string): string {
  const name = raw.trim().toLowerCase();
  if (name === "") return "Type a name.";
  if (!/^[a-z0-9-]+$/u.test(name)) return "Use only letters, digits and hyphens, with no spaces.";
  if (name.length > NAME_MAX) return `Use at most ${NAME_MAX} characters.`;
  if (name.startsWith("-") || name.endsWith("-") || name.includes("--")) {
    return "Put a hyphen only between two letters or digits.";
  }
  return "";
}
