fail-then-fixed

# V3 (#1000) reviewer gate, run 001

## Reviewer verdict

Level: light (security: owner-only restore and the choice of one side). Verdict: fail, on one high finding with a
small fix. Every check C1.1-C3.9 has a located assertion (C1.5 is weak on unix: the 0700/0600 body passed in WSL but
was not seen red there). Both split commits are pure moves. A pick saves the other side owner-only before it writes
the vault, the kept identity is deleted only after the new password opens the side and the other side is re-sealed,
a second pick is refused, and restore writes only after `confirm` (and `overwrite` over a file), owner-only.

Findings:

- `vault/access.rs:93-110`, `verbs/restore.rs:72-75,135` - high - `vault.restore` is not under the clear-text rule; a
  `confirm: true` request to an existing target replies the file text and the entry's text without writing, so a
  plain-http or forwarded request reads any text entry in clear.
- `vault/conflict.rs:240-255` - medium - `copy_secret` checks no limit; the vault can pass 20 MB.
- `vault/conflict.rs:112,129` - medium - D16's unreadable vault without a git conflict gets `conflict: false`.
- `verbs/entries.rs:161` - low - the vault file is blocked by an exact, case-sensitive name; on Windows
  `.RALPHY.VAULT` or `.ralphy.vault.` is the vault file, and restore now writes there.
- `vault/conflict.rs:145,350-355` - low - `pick` writes the vault file outside the `WRITES` lock; a plain
  `std::fs::write` when the file is missing.
- `vault/conflict.rs:135` - low - no test of the refusal of a second pick.
- `conflict.rs:157` + `wb-vault-conflict.ts:88-101` - low - `vault.other` on a closed vault replies `vault-closed`
  and the ADE drops it: Discard hidden, pick buttons back, no note; `check()` ignores a `vault.sides` failure.
- `wb-vault-dialog.ts:91-94` - low - closing the modal keeps the viewed entry's content in page memory.
- `verbs/restore.rs:67` - info - the execute bit comes from the entry, not the version.
- `vault/restore.rs:77` - info - no test of a symlink at the restore target (the write replaces a link).

## Arbiter classification

- restore in clear - high - must-fix - defect: yes (D14).
- copy without limit - medium - must-fix - defect: yes (earlier versions dropped across the vault).
- unreadable vault without a conflict - medium - open - not mechanical: the sides of a vault that git merged as text
  are not in the index. V1 writes the `.gitattributes` binary line, which makes git stop with a conflict instead; the
  case left is a repo without that line. Carried to the program summary as an ADR-0092 D16 follow-up.
- vault file name forms - low - must-fix - defect: yes (restore could overwrite the vault file on Windows).
- pick outside the lock - low - must-fix - the plan's rule since V2.
- second pick test - low - must-fix - mechanical.
- `vault.other` on a closed vault - low - must-fix - defect: yes (the operator loses Discard and gets a refused pick).
- viewed content after close - low - must-fix - same rule as V4's shown values.
- execute bit per version - info - nice-to-have.
- symlink target test - info - nice-to-have.

## Fixes applied

Commit `5f455b5d fix(vault): restore and copy keep the vault's own rules`: `Restore` under the clear-text rule;
`entries::add_secret` with the one limit rule; `opens_as` compares `.git` and the vault file without case and trailing
dots or spaces; `capture::write_whole` writes a pick under `WRITES`; a test of the second pick; `vault.other` answers a
closed vault with `opens: false` (fixture `vault.other--closed.json`; the reply keeps its key `other`, the parent
accepted it over `kept`) and the ADE shows refusals; closing the modal disposes the view. After the fix: `gate
--fast` ok, daemon + git-read 1550 passed, browser check 9/9.

## Pending

D16's unreadable vault without a git conflict (program summary).
