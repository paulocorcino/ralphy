# Reviewer 002: issues-2026-12-06-a (#1169), fix round 6efef865

**Verdict: pass-with-notes**

## Reviewer verdict

F1 is closed. F2 is closed. One new note (N1, low).

### F1: closed

- `register_or_migrate` reaches `store.upsert(&key, ...)` with one of three keys:
  1. `kept_key`: a key that already names this path. The upsert rewrites the same path. It cannot move another entry.
  2. `key_for_new_path` -> `same_project_elsewhere`: the entry whose project is `derived` and whose path is gone. This is the moved-repo case, and the parent's decision keeps it.
  3. `key_for_new_path` -> `untaken_key`: `derived` only when no entry has that key. Otherwise the registration is refused.
- So a new path can no longer take the key of another live entry. When the key is not taken, `previous` is `None`, `migrated_from` is empty, and no ledger or events sink moves.
- A renamed entry (key `o/r`, project `o/s`) whose path is gone, plus a new clone of `o/r`, is refused. That matches the decision: the entry's project is not the derived identity.
- No regression:
  - A plain first registration takes `derived`.
  - A re-registration of the same path takes path 1.
  - The moved-repo case (`register_or_migrate_updates_a_slug_whose_path_is_gone`) still passes, and mutant M3 shows it guards path 2.
  - Self-heal: `claim_candidates` (crates/ralphy-daemon/src/rekey.rs:69-87) tests only `is_hash_key(project)`. The fix does not touch it. A self-heal runs on a path that already has an entry, so it takes path 1.

### Tests

- `a_new_clone_never_takes_the_key_of_a_renamed_project` checks behavior: the exact error, a registry file that did not change, the `o/s` ledger file that is still there, and the `o/s` events sink that is still there.
- `a_second_registered_clone_cannot_take_the_same_project` checks the error and a registry file that did not change. It covers the post-choice check that F2 named (red mutation in the commit body).

### Fault injection (scratch worktree at 6efef865, removed after; `-E 'test(/register::tests/)'`)

| Mutant | Change | Result |
|---|---|---|
| M1 | `untaken_key` never refuses | killed by a_new_clone_never_takes_the_key_of_a_renamed_project |
| M2 | refuse only when the entry's project equals `derived` | killed by the same test |
| M3 | moved-repo key goes through `untaken_key` | killed by register_or_migrate_updates_a_slug_whose_path_is_gone |
| M4 | the error prints `derived` in place of the entry's project | killed by a_new_clone_never_takes_the_key_of_a_renamed_project |

0 of 4 survived.

### Error text

`"{derived} is the key of the project {project} at {path}"` is lowercase, has no final punctuation, does not cite an ADR, and uses plain words.

### Findings

- **N1**: crates/ralphy-cli/src/daemon/register.rs:91-95. **Severity: low (operator guidance).** The message says what blocks the registration, but not what to do next. Examples of a next step: remove that entry with `ralphy daemon remove <key>`, or register the clone from its new URL. The sibling message at :80 ("is already added from") has the same gap, so this is a style note, not a defect. The parent decides.
