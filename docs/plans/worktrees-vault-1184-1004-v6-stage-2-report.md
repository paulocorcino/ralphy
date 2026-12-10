# Stage 2 — The ADE: add a file from this computer, and the peer message — Post-stage report

**Backlog items:** #1003
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v6.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-vault-outside.ts` (new): the Alpine component `wbVaultOutside`. `begin` sends
  `dir.list` with `files: true`; `rows` lists the folder above, the folders and the files; `pick` walks into a folder
  or names a file; `add` sends `vault.add` with the absolute path through `$store.vault.request`. It reads the
  path helpers of `wb-add-project-path.ts`.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`: the section `vault-outside` at the end of the body. It
  shows only when the vault is open, so the modal of a peer's checkout (state stays unknown) has no form.
- `crates/ralphy-daemon/ui-tests/wb-vault-outside.test.mjs` (new): C2.1, C2.2, C2.3.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports the new test file.
- `tests/browser/files/wb_vault_outside_1003.py` (new): C2.4, 7 checks, scratch daemon, temp files only.
- `changelog.d/1003.md` (new): one sentence, kind feature.

## Gate results
- UI tests of the new file: 3 of 3 pass. Browser check: 7/7 pass.
- `gate --fast`, the daemon suite and `changelog --check`: run by the verify script after the commit.

## Acceptance criteria audit
- [x] C2.1 `add a file from this computer lists files and folders`: red when the payload sends `files: false`.
- [x] C2.2 `picking a file adds it with its absolute path`: red when `add` sends only the file name.
- [x] C2.3 `the vault of a project on another computer is not available there yet`: red when the section shows in
  every state. The message is the existing `vault-on-a-peer` text, shown by the modal's error line; no new text.
- [x] C2.4 browser check passes. C2.5 is run by the verify script.

## Deviations from plan
Consequences outside the file list, one per line:
- `crates/ralphy-daemon/assets/ui/main.ts` — registers `wbVaultOutside`.
- `crates/ralphy-daemon/ui-tests/harness.mjs` — `wbVaultOutside` in `MODULE_COMPONENTS`.
- `crates/ralphy-daemon/src/tests/shell_modules.rs` — the new module in the module list.

## Surprises / notes
- The peer message needed no new markup: the daemon already refuses `vault.state` for a peer's project with
  `vault-on-a-peer`, the store keeps its cause in `error`, and the modal shows it. The test pins that no form shows.
- The outside entry is told by its absolute path; the list does not mark outside entries apart.
- The `dir.list` shared reply fixture does not carry `files`; the tests build their own listing.
