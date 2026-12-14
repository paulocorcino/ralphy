# Stage 2 — The Restore list and Restore from cloud in the ADE — Post-stage report

**Backlog items:** #1330
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-e.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-cloud-restore.ts` (new): `cloudRestore()`, the reply types
  `CloudCopy`, `CloudVersion`, `CloudCopiesReply`, `InstallReply`; `openList` reads
  `GET /api/cloud-storage/copies` and the vault id of each local project (`vault.state` →
  `cloud.vault_id`); `targets()` puts the projects with the copy's vault id first, or only the
  fixed one; `install()` asks through `$store.modals.askConfirm`, then `post()` sends
  `POST /api/cloud-storage/install` and words each refused status.
- `crates/ralphy-daemon/assets/ui/wb-cloud-restore.part.html` (new): the Restore modal.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts`: `canRestoreFromCloud()`,
  `restoreFromCloud()` (closes the vault modal, sends `workbench:cloud-restore-open` with the repo).
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`: "Restore from cloud" in the
  create (empty) section.
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: the two routes typed.
- `crates/ralphy-daemon/ui-tests/wb-cloud-restore.test.mjs` (new), imported by `ui-tests/index.mjs`.
- `tests/browser/cloud/wb_cloud_restore_1330.py` (new): scratch daemon, stubbed cloud routes.
- `docs/DESIGN-SYSTEM.md`: the Restore list paragraph (built from listed components; no new CSS).
- `changelog.d/1330.md`: `kind: feature`.

## Gate results
- `node --test crates/ralphy-daemon/ui-tests/wb-cloud-restore.test.mjs`: 7 pass.
- Browser check `wb_cloud_restore_1330.py`: 8/8.
- `changelog --check`: pass.
- A first `gate --fast` before the commit found three consequences, fixed: markdownlint (`<host>`
  read as HTML in DESIGN-SYSTEM.md), the modal UI tests (no `wbCloudRestore` in the harness) and
  the `SHELL_FAMILY` pin. The final run: see the verify script stamp.

## Acceptance criteria audit
- C2.1 `the restore list shows each cloud copy with its versions`: pass; red: `copyFrom` uses
  `c.created`.
- C2.2 `the checkout with the same vault id is chosen first`: pass; red: `targets()` returns the
  projects unsorted.
- C2.3 `an empty vault offers restore from cloud`: pass; red: `canRestoreFromCloud` returns false.
- C2.4 `install asks first and names the target`: pass; red: the message drops the folder.
- C2.5 `an older version can be installed`: pass; red: the post sends the newest version.
- C2.6 browser check: pass (list, confirmation, installed message).
- C2.7 changelog check: pass.

## Deviations from plan
Consequences outside the file list (no design choice):
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html`: the Restore entry button. The plan
  named `wb-cloud-storage.part.html`, which does not exist: the Cloud storage section lives in the
  settings part.
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts`: `openRestore()`, the one member the entry
  button calls (the section's binding pin reads only `cloudStorage()` names).
- `crates/ralphy-daemon/assets/ui/index.html`: the `<!-- part: wb-cloud-restore.part.html -->` line.
- `crates/ralphy-daemon/assets/ui/main.ts`: registers `wbCloudRestore`.
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: the `workbench:cloud-restore-open` event type.
- `crates/ralphy-daemon/ui-tests/harness-components.mjs`: `wbCloudRestore` in `MODULE_COMPONENTS`
  (the modal tests build every `x-data` of the page). The file comes from the split commit
  `refactor(ralphy-daemon): split harness.mjs by the component table`, made first because
  `crates/ralphy-daemon/ui-tests/harness.mjs` had 499 lines.
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: `wb-cloud-restore.ts` in `SHELL_FAMILY`
  (the pin `the_shell_family_lists_every_module_on_disk` lists every module `main.ts` registers).

## Decisions
- The targets are the projects of this daemon (not peers' projects, not agent worktrees): the
  install route takes only `repo` and writes its primary checkout. The vault id of each project is
  read with one `vault.state` per project when the list opens. Rejected: a vault id field in the
  project list — that changes a daemon reply outside this stage.

## Surprises / notes
- A long folder path does not wrap in the confirmation modal (it runs past the edge in the
  screenshot); the confirm dialog's CSS is shared and outside this stage.
