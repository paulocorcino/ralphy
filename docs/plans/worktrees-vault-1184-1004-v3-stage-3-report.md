# Stage 3 — The ADE: view, compare, restore and the conflict choice — Post-stage report

**Backlog items:** #1000
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v3.md

## Files changed

- `crates/ralphy-daemon/assets/ui/wb-vault-view.ts` (new): narrows `vault.read` (`readOfReply`, `VaultRead`); the
  component `wbVaultView` shows the entry read-only (`WBMonaco.create` with `readOnly: true`), lists versions, opens
  one, compares two in `WBMonaco.createDiff` (older on the left), and downloads a binary entry. The editor is a
  module variable, not component data.
- `crates/ralphy-daemon/assets/ui/wb-vault-restore.ts` (new): `wbVaultRestore`. Restore and Restore to send
  `vault.restore` without `confirm`, ask with the target the reply names, send `confirm: true`, and on
  `ask: overwrite` ask again with the difference (changed lines, or size and hash) before `overwrite: true`.
- `crates/ralphy-daemon/assets/ui/wb-vault-conflict.ts` (new): `wbVaultConflict`. `vault.sides` on modal open
  (`workbench:vault-open`), Ours and Theirs with a pick confirmation, `vault.other` items each with a Copy button
  (`vault.copy` with `path` or `secret`), Discard, and a pick that waits while an other side is kept.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`: the three section blocks, and the View button per entry.
- `crates/ralphy-daemon/ui-tests/wb-vault-restore.test.mjs` (new): the restore tests (C3.4, C3.5 and two more). The
  view tests (C3.1–C3.3) are in `wb-vault-view.test.mjs` and the conflict tests (C3.6, C3.7 and three more) in
  `wb-vault-conflict.test.mjs`.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports the new test file.
- `tests/browser/files/wb_vault_restore_1000.py` (new): view, restore, second confirmation, Cancel and Replace in
  Chromium over a scratch daemon.
- `changelog.d/1000.md`: the fragment.

## Gate results

- `node --test crates/ralphy-daemon/ui-tests`: 1832 pass, 0 fail.
- The first verify run failed `source-pins` (a test file for each component module); fixed by the split above.
- tsc, oxlint, oxlint (type-aware), oxfmt on `*.ts`, `oversized --check`, `complexity --check --base main`: pass.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297 passed.
- `changelog --check`: pass.
- Browser check `wb_vault_restore_1000.py` on a scratch daemon: 9/9.
- The verify script runs `gate --fast` and the proofs after the commit.

## Acceptance criteria audit

- [x] C3.1 `a text entry opens read-only`: red when `readOnly: true` is removed from the view.
- [x] C3.2 `two versions of a text entry show as a diff`: red when the two texts are swapped.
- [x] C3.3 `a binary entry shows size hash and dates with restore and download and no compare`: red when the
  Compare button shows for every entry.
- [x] C3.4 `restore shows its target and asks first`: red when the confirmation names the entry path, not the target.
- [x] C3.5 `restore over an existing file shows the difference and asks again`: red when the difference is dropped
  from the second message.
- [x] C3.6 `an unmerged vault asks to pick one side`: red when `sideLabel` gives the raw side name.
- [x] C3.7 `an item only in the other side has copy into the vault`: red when a secret is copied by `path`.
- [x] C3.8 browser check: 9/9.
- [x] C3.9 changelog check passes.
- Each mutation failed only its own test in `wb-vault-restore.test.mjs`.

## Deviations from plan

Consequences outside the file list, one per line:

- `crates/ralphy-daemon/ui-tests/wb-vault-view.test.mjs` — new: the pin `every_alpine_component_can_be_built_and_has_a_test`
  needs one `<module>.test.mjs` for each component module.
- `crates/ralphy-daemon/ui-tests/wb-vault-conflict.test.mjs` — new: the same pin, for `wb-vault-conflict.ts`.
- `crates/ralphy-daemon/ui-tests/vault-page.mjs` — new: the page, the editor fake and the helpers the three test files share.
- `crates/ralphy-daemon/assets/ui/main.ts` — registers the three components with `Alpine.data`.
- `crates/ralphy-daemon/ui-tests/harness.mjs` — the three components in `MODULE_COMPONENTS` (485 lines).
- `crates/ralphy-daemon/src/tests/shell_modules.rs` — the three modules in `SHELL_FAMILY`.
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts` — `viewed`, `view`, `closeView` and `call`: the view and the
  restore share the shown entry through the store, since components may not write each other's data.
- `crates/ralphy-daemon/assets/ui/wb-vault-entries.ts` — `view(entry)`, the View button's call.
- `crates/ralphy-daemon/assets/ui/wb-monaco.ts` — `create` takes `readOnly` (only `true` is passed on).
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` — styles of the new blocks; `.vault-entry-acts` replaces the
  rule of a single button; `.confirm-body` gets `white-space: pre-line` so the difference shows on lines.

## Decisions

- The restore asks the daemon first (no `confirm`) and uses the target and the difference the reply names, so the
  page never guesses a target. Rejected: sending `confirm: true` at once, because the operator would confirm a path
  the daemon had not named.
- The difference is a list of changed lines (`-` lost, `+` from the version, at most 12); it does not use the
  editor's diff. Rejected: a diff editor inside the confirmation, because a modal over a modal needs a Monaco model
  for text that is not an entry.
- The conflict section reads `vault.sides` and `vault.other` on `workbench:vault-open`, the event the dialog already
  hears. After a pick the section says to mark the file resolved with git, because git still reports the file as
  unmerged until the operator stages it.

## Surprises / notes

- Another test file replaces members of `WBMonaco` and puts them back only at the end of the whole run
  (`index.mjs` runs every file in one process); the new tests set the real builders themselves.
- A `vault.read` text shows in the page, so the page holds a secret value while the view is open; the verb is
  operator-only and refused where a secret may not travel.

## Noticed, not touched

- `workbench:vault-open` is the only way the conflict section learns of a new checkout; a checkout switch while the
  modal stays open does not re-read the sides.
