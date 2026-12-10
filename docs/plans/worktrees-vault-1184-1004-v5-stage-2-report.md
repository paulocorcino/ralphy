# Stage 2 — The ADE: the reminder answer and the change dialog — Post-stage report

**Backlog items:** #1002
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v5.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-vault-password.ts`: new component `wbVaultPassword` (check, wrong answer, change, results).
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`: the `vault-password` section block; the root listens to `workbench:vault-check`.
- `crates/ralphy-daemon/assets/ui/wb-attention.ts`: the `vault` action sends `workbench:vault-check` with the repo and the worktree.
- `crates/ralphy-daemon/ui-tests/wb-vault-password.test.mjs`: four tests (C2.1 to C2.3 and a right answer).
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports the new test file.
- `docs/vault.md`: the check, the change, and the limit on earlier commits.
- `changelog.d/1002.md`: the fragment.

## Gate results
Run by the verify script after the commit.

## Acceptance criteria audit
- C2.1 to C2.3: the named tests pass. C2.4: docs/vault.md says "Earlier commits". C2.5: changelog check passes.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts`: `readCheckout`, `check` and `changePassword`, and the `right` field; the section calls the store, not the daemon.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts`: `openCheck` opens the modal for the vault the reminder names.
- `crates/ralphy-daemon/assets/ui/main.ts`: registers `wbVaultPassword`.
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: the new event `workbench:vault-check`.
- `crates/ralphy-daemon/ui-tests/harness.mjs`: `wbVaultPassword` in `MODULE_COMPONENTS`.

- `crates/ralphy-daemon/src/tests/shell_modules.rs`: `SHELL_FAMILY` lists the new module (the pin `the_shell_family_lists_every_module_on_disk` demands it).

## Surprises / notes
- A reminder from a peer carries a repo prefixed with the peer id; no peer answers the vault verbs, so that case is not handled.
