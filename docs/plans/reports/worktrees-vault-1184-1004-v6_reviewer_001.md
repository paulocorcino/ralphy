pass-with-fixes

# V6 (#1003) reviewer gate, run 001

## Reviewer verdict

Level: light. Verdict: pass-with-notes. Every check C1.1-C1.6 and C2.1-C2.5 has a located assertion and a green stamp
(C1.5 weak: it did not tell `vault.add` from `vault.add.outside`). The parent ruling holds: an `absolute` entry from
another host's vault is never read, watched or written. A bearer reaches no vault verb that adds an outside file. The
`.git` folder and the vault file stay refused. The rename retry is Windows only, bounded to 5 tries (about 300 ms).

Findings:

- `vault/outside.rs:79-82`, `vault/capture.rs:92-98` - medium - capture follows a link swapped in after the add, so
  another file's content can reach the vault; `restore.rs:155-169` reads through it for the overwrite prompt.
- `dir_list.rs:233-254` - low - `dir.list` with `files: true` now lists file names in any local folder to every
  token holder (before: folder names only). No content leaks.
- `dir_list.rs:214-216` - info - `files` is cut at `LIMIT` but `more` counts only folders.
- `vault/tests/outside.rs:193-197` - low - C1.5 passes under a mutation of `of_command`.
- `vault/outside.rs:73` - low - `canonicalize(checkout).ok()?` drops the error.
- `vault/restore.rs:97-102` - low - `restore_outside` writes through a parent folder swapped for a link or junction.
- `vault/outside.rs:210-228` - info - a watch on a folder that does not exist yet is set again only on the next follow.

## Arbiter classification

- link swapped in - medium - must-fix - a file outside the vault reaches its recipients.
- `dir.list` files to a bearer - low - must-fix (operator ruling 2026-12-10) - only the operator gets file names.
- `more` counts folders only - info - nice-to-have.
- C1.5 weak - low - must-fix - mechanical.
- bare `.ok()` - low - must-fix - repo rule.
- parent folder swapped - low - must-fix - same cause as the first finding, fixed with it.
- late watch - info - nice-to-have.

## Fixes applied

Fix `eb959432 fix(vault): do not follow a link swapped in for an outside entry`: capture reads an outside file only
when its path resolves to itself, else it logs a warning and makes no version; restore checks the file (or its folder)
resolves to itself before it reads or writes, else `vault-bad-target`; `outside::inside` returns its error; C1.5 also
asserts `VaultVerb::AddOutside`. Two new tests, each red under its own mutation. Open gap: a missing folder is created
before the check, so empty folders can be made through a swapped folder higher up; no file is written there. After the
fix: `gate --fast` ok, daemon 1553 passed, `verify-all` green.

Fix `fix(daemon): dir.list lists files only for the operator`: `dir.list` adds `files` only when the caller is the
operator; a bearer (the CLI, or a peer through `/api/peer/command`) that asks for them gets folder names only, as
before (`files` is ignored, not refused). New test `dir_list_gives_a_bearer_folders_only`, red alone under its
mutation.

## Pending

None in this phase.
