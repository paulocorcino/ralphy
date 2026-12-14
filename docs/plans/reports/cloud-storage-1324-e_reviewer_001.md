pass-with-fixes

## Reviewer verdict
pass-with-notes (reviewer: light, opus). Every check C1.1–C1.7, C2.1–C2.7 has a located assertion that targets the
value the check names. The doors hold: both routes refuse a bearer; the bytes must be a vault; the backup is
`.ralphy.vault.bak-YYYYMMDD-HHMMSS` (UTC) made with `create_new`; temp file and rename; the kept identity is
forgotten; `last_version` is set; only a registered checkout is a target; the list groups by copy id with the oldest
`meta.json`, versions newest first, heads marked. 85056eb82 moves code only. Data safety: a crash leaves the old or
the new vault whole plus the backup; a backup name collision fails with nothing written; `copy` and `version` refuse
separators and a leading dot, `repo` is a registry lookup.

Findings:
1. `install.rs:79-81` low: a failure after the vault is written (forget identity, record version) answers 500 while
   the new vault is in place.
2. `install.rs:80-82` low: an unreadable vault id skips `record_version` with no log line.
3. `install.rs:78-79` low: `keep_backup` reads without the write lock and `write_whole` compares with a fresh read,
   so a write that lands between them is replaced with no backup.
4. `copies.rs:107` info: an unreadable `meta.json` falls back to a default label with a warning.
5. info: ADR numbers only in comments; file sizes and `unwrap` use within the rules.

## Arbiter classification
| file:line | severity | class | defect? | mechanical + in scope? | reason |
|---|---|---|---|---|---|
| install.rs:79 (1) | low | nice-to-have | no | - | no data lost; the wording only |
| install.rs:80 (2) | low | nice-to-have | no | - | the header check makes it unlikely |
| install.rs:78 (3) | low | must-fix | yes | yes | a vault version can be lost; compare with the backed-up bytes |
| copies.rs:107 (4) | info | nice-to-have | no | - | logged, readable fallback |

## Fixes applied
- Finding 3: e3a71b021. `keep_backup` returns the bytes it backed up, and the install replaces the vault through
  `capture::replace(path, backed_up, new)`, which fails when the file no longer holds those bytes. A checkout with no
  vault still goes through `write_whole`. `capture::replace` is no longer test-only. The 13 install tests, clippy and
  `gate --fast` are green. No new test: the race needs a write between two steps of one function, with no seam to
  place it.

## Resolved by the parent
none

## Pending
none
