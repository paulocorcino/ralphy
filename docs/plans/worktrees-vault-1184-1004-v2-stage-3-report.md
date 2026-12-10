# Stage 3 — The ADE: Add to vault, the tree mark and the entry list — Post-stage report

**Backlog items:** #999
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v2.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-files-menu.ts` — `vaultRow` ("Add to vault" on a file, not under `.git` or `.ralphy`) and `addToVault`.
- `crates/ralphy-daemon/assets/ui/wb-files-levels.ts` — `rowMarks` gives a file the store holds the class `wb-vault`; `levelShows` compares it.
- `crates/ralphy-daemon/assets/ui/wb-vault-entries.ts` — new: reply narrowing, texts, the component `wbVaultEntries`.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` — the entry list section at the end of the body; the path-only list is gone.
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts` — `list`, `dropped`, `warnings`, `holds`, `add`, `remove`, `ignore`; `load`, `create` and `open` read `vault.list` when the vault is open; add and remove ask the tree to re-read the level.
- `crates/ralphy-daemon/ui-tests/wb-vault-entries.test.mjs`, `ui-tests/index.mjs` — C3.1 to C3.7.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.list--three.json`, `src/vault/tests/capture.rs` — the three-state fixture and the daemon test that produces it.
- `docs/DESIGN-SYSTEM.md` — the vault mark and the entry list.
- `tests/browser/files/wb_vault_entries_999.py` — C3.8 (7/7 checks).
- `changelog.d/999.md`.

## Gate results
- `gate --fast` (first run): all rows ok except tsc, oxlint, oxlint-types, lint-added, source-pins; each fixed (below) and re-run alone: tsc, oxlint, type-aware oxlint, oxfmt of the `.ts` files, `shell_modules` tests pass. The verify script runs the gate once more after the commit.
- `node --test crates/ralphy-daemon/ui-tests`: all pass.
- `python tests/browser/files/wb_vault_entries_999.py`: 7/7.
- `cargo run -q -p xtask -- changelog --check`: pass.

## Acceptance criteria audit
Each mutation was applied alone and failed only its test.
- C3.1 pass (red: menu `vaultRow` without the folder check).
- C3.2 pass (red: `holds(path + "x")`).
- C3.3 pass (red: `lastText` without the time).
- C3.4 pass (red: the `missing` text equal to the `over-limit` text).
- C3.5 pass (red: `isTracked` always false).
- C3.6 pass (red: `hasDropped` always false).
- C3.7 pass (red: the confirmation text without "The file stays on disk.").
- Fixture test `the_list_reply_of_every_state_is_a_shared_fixture` pass (red: `listing` writes `"state": "current"`; `vault::tests::entries` tests fail under mutations of `entries.rs`, so the mutation is in `verbs/entries.rs`).
- C3.8, C3.9 pass.

## Deviations from plan
Consequences outside the file list, each with its cause:
- `crates/ralphy-daemon/assets/ui/main.ts` — registers `wbVaultEntries`.
- `crates/ralphy-daemon/ui-tests/harness.mjs` — registers `wbVaultEntries` for the UI tests.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts` — `hasEntries` removed (its list is gone).
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css` — the tree mark style.
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` — the entry list style.
- `crates/ralphy-daemon/src/tests/shell_modules.rs` — `SHELL_FAMILY` lists the new module.
- `crates/ralphy-daemon/src/vault/tests/capture.rs` — the daemon test that produces the fixture (ruling).
- `crates/ralphy-daemon/ui-tests/fixtures/vault.list--three.json` — new shared reply (ruling).

## Surprises / notes
- The mark shows for files the store knows: the store reads `vault.list` when the modal opens or a file is added. A project opened later shows no mark until then (noticed, not changed).
- Removing an entry re-reads its folder; the mark goes at once.
- The `vault.add` reply replaces the list, so a tracked-file warning shows in the modal after an add.
