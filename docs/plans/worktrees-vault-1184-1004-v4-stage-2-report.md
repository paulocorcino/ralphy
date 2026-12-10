# Stage 2 — The ADE: the secrets list, Show and Copy — Post-stage report

**Backlog items:** #1001
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v4.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts` (new): the `wbVaultSecrets` component. It lists the
  secrets, masks hidden fields until Show (`vault.reveal`), copies a field, and edits, adds and removes secrets
  and fields. `revealed` and the form are cleared on `workbench:vault-close`.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`: the secrets section block, last in the body.
- `crates/ralphy-daemon/ui-tests/wb-vault-secrets.test.mjs` (new): seven tests, the five checks C2.1-C2.5 and two more.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports the new test file.
- `tests/browser/files/wb_vault_secrets_1001.py` (new): browser check of add, masked list, Show, close, Copy.
- `changelog.d/1001.md`: one fragment, kind feature, topic vault.

## Gate results
- UI tests of the new file: 7/7 pass. Each test was seen red alone under one mutation (see the commit body).
- Browser check `wb_vault_secrets_1001.py`: 8/8 pass, on a scratch daemon over a temp `RALPHY_DAEMON_DIR`.
- `changelog --check`: pass.
- `gate --fast` and the verify script: see the verify stamp.

## Acceptance criteria audit
- C2.1 hidden field masked until Show: test `a hidden field is masked until show`.
- C2.2 text field shows its value: test `a text field shows its value`.
- C2.3 Copy writes to the clipboard stub: test `copy puts the field value on the clipboard`.
- C2.4 new secret has one hidden field `value`: test `a new secret starts with one hidden field named value`.
- C2.5 same variable twice is refused: test `a variable name used twice in one secret is refused in the form`.
- C2.6 browser check passes. C2.7 changelog check passes.

## Deviations from plan
Files outside the list, each a consequence:
- `crates/ralphy-daemon/assets/ui/main.ts`: registers `wbVaultSecrets`.
- `crates/ralphy-daemon/ui-tests/harness.mjs`: `MODULE_COMPONENTS` entry.
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: `SHELL_FAMILY` entry.
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: typed event `workbench:vault-close`.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts`: `close()` sends `workbench:vault-close`, so the section
  clears a shown value when the modal closes (the stage block requires it).
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css`: styles of the new section (a new part needs them).

## Surprises / notes
- The section reads the vault through the existing store (`$store.vault.payload`, `repo`, `checkout`, `state`)
  and keeps its own list, so `wb-vault-store.ts` is unchanged.
- A component method named `valueOf` breaks the test scope (a Promise resolved with the scope proxy reads
  `then`); the method is `currentValue`.
- Copy of a hidden field asks `vault.reveal` and writes the value without showing it.
- `docs/DESIGN-SYSTEM.md` has no entry for the secrets rows; they reuse `.btn`, `.set-input` and the entry-list
  layout. Noticed, not touched.
