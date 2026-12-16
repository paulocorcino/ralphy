# Stage 5 — The ADE picks a side in two boxes, restores a deleted vault, and removes the vault from git — Post-stage report

**Backlog items:** #1406 (ADE), #1407 (ADE: no `.gitattributes`), #1408 (ADE)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** vault-1405.md

## Files changed
- `docs/DESIGN-SYSTEM.md` — two entries after the Cloud storage row: the side choice
  (`.vault-choice`, `.vault-choice-box`: title, two boxes, time, counts, Keep this) and the vault
  notice (`.vault-notice`, `.vault-notice.done`).
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` — `.vault-choice-*` and `.vault-notice*`
  after `.vault-side-name`; the boxes stack below 520px.
- `crates/ralphy-daemon/assets/ui/wb-vault-conflict.ts` — `VaultSide.side` is `MergeSide | KeptSide`
  (`ours`/`theirs`, `disk`/`saved`) with `modified: string | null`; a kept side's counts are numbers,
  a merge side's are lists. Labels `This branch`, `Merged branch`, `File on disk`, `Last saved by
  Ralphy`. `choosing()` (replaces `unmerged()`), `restoreShown()` (store state `gone`),
  `timeText`, `countText` (`2 files · 3 secrets`), `pick` asks `Keep this` and sends the side;
  `restore()` sends `saved`; one `keep(side)` sends `vault.pick`.
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts` — `VaultState` gains `changed` and `gone`;
  `tracked` (from `vault.state`) and `removedFromGit`; `removeFromGit()` sends `changes.untrack`
  with `paths: [".ralphy.vault"]`. `vault.attributes`, `gitattributes`, `attributesOf` and
  `addAttributes` removed; `trackedOf` answers `boolean | null` and serves both readers.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts` — `attributesMissing`/`addAttributes`
  removed; `gitShown`, `gitText`, `gitClass`, `canRemoveFromGit`, `removeFromGit`.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` — the `.gitattributes` banner became
  the `vault-git` notice; the conflict card is the `.vault-choice` card with `Keep this` boxes; the
  deleted notice with Restore.
- UI tests: `wb-vault-conflict.test.mjs` (C5.1–C5.3; the old pick test reads the new labels and
  counts), `wb-vault-dialog.test.mjs` (C5.4, C5.5; the `.gitattributes` test removed),
  `wb-vault-replies.test.mjs` (the `vault.attributes` test removed; the `vault.state` tests read
  `tracked`, not `gitattributes`). `vault-page.mjs` needed no change: the new replies come from the
  existing fixtures (`vault.state--changed`, `vault.state--gone`, `vault.sides--changed`) and inline
  `vault.pick`/`changes.untrack` replies.
- Fixtures: `vault.attributes.json` deleted; `vault.state.json`, `vault.state--none.json` without
  `gitattributes`.
- Daemon: `vault/verbs/open.rs` (`attributes`, `read_attributes`, `has_attributes_line`, the two
  constants and the `gitattributes` field removed), `vault/verbs.rs` (`VaultVerb::Attributes`, its
  registry pair and dispatch arm), `vault/access.rs` (three arms), `dispatch/verb.rs`,
  `verb/all.rs`, `verb/class.rs`, `argv.rs` (`Verb::VaultAttributes`), `dispatch/tests.rs` (87 → 86
  verbs in two pins; the vault class table; its comment now says nineteen writes),
  `tests/vault_access.rs` (27 names), `vault/tests/keystore.rs`
  (`attributes_appends_the_binary_line_once` became `a_checkout_with_no_vault_states_none`, which
  still pins `vault.state--none.json`).
- `crates/xtask/tests/ui_contract/reply_fields.rs` — the `vault.attributes` row removed.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` — `KeptSide` and `MergeSide` listed (the ratchet
  asks for every type a listed type names); hash `0x6ce1_8b21_29f7_816c`, version 7, one comment line.
- `changelog.d/1408.md` — `kind: internal`.

## Gate results
- `gate --fast` before the commit: every row ok but `oversized` (line 1 of `open.rs`),
  `oxlint-types` and `lint-added` (one unnecessary `as` in `wb-vault-conflict.ts`); both fixed, the
  two steps re-run green alone. The verify script runs the gate again after the commit.
- `node --test crates/ralphy-daemon/ui-tests`: 2098 passed.
- `cargo nextest run -p ralphy-daemon --locked --retries 2`: 2037 passed, 2 skipped, none only on
  a retry. `cargo nextest run -p xtask --locked --retries 2`: 298 passed.
- Manual verification: a throwaway Playwright script (not committed) over a daemon with a scratch
  `RALPHY_DAEMON_DIR`: a `git add -f` vault showed the git line, Remove from git emptied
  `git ls-files .ralphy.vault` and showed `Commit to finish`; a vault file written from outside
  showed the two boxes, and Keep this on the saved copy put it back; a deleted file showed Restore,
  which put it back. Screenshots: `.ralphy/screenshots/vault_1405_s5_{git_before,git_after,changed,gone}.png`
  in the stage worktree.

## Acceptance criteria audit
- [x] C5.1 `a changed vault shows two boxes, and Keep this sends the side`
- [x] C5.2 `a deleted vault shows Restore, which sends the saved side`
- [x] C5.3 `a merge conflict shows the same two boxes`
- [x] C5.4 `a vault git tracks shows Remove from git, and after it Commit to finish`
- [x] C5.5 `a vault git does not track shows no git line`
- [x] C5.6 no `VaultAttributes`, `vault.attributes`, `attributesMissing` under `crates/ralphy-daemon`
  and `crates/xtask/tests`
- [x] C5.7 `vault-choice` in `docs/DESIGN-SYSTEM.md`
- Red runs: each new test failed alone under its mutation, the whole UI suite run each time (the
  lines are in the commit body).

## Decisions
- **One title for both cases.** The card says `⚠ The vault file changed. Which one do you keep?`
  for a merge too; the box names (`This branch`, `Merged branch`) tell the case. Rejected: a second
  title for a merge: one more line of UI text that says the same thing.
- **`modified: string | null`** in `VaultSide`, null when the reply has none (a merge side, or an
  older peer). The peer pin keeps version 7 under the rule "the new field is optional".
- **A pick of `disk` or `saved` asks a confirmation** (`Keep this`, danger): the other file is lost.
  Restore asks none: it loses nothing.
- **Remove from git does not read `vault.state` again**: git no longer tracks the file, so a new
  read would hide the `Commit to finish` line; the store sets `tracked: false` itself.

## Deviations from plan
- `crates/ralphy-daemon/src/vault/verbs/open/tests.rs` — consequence: the test module of a listed
  file; its `.gitattributes` test tested the removed `attributes`.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state--changed.json` — consequence: a
  `golden::check` fixture of `vault.state` loses `gitattributes` with the field.
- `crates/ralphy-daemon/ui-tests/fixtures/vault.state--gone.json` — consequence: the same.
- `crates/ralphy-daemon/ui-tests/wb-vault-outside.test.mjs` — consequence: the `gitattributes`
  grep; its inline `vault.state` reply lost the field.
- `crates/ralphy-daemon/ui-tests/wb-vault-password.test.mjs` — consequence: the same.
- `docs/design-system/modal.md` — consequence: it described the removed `.gitattributes` banner.
- `tests/browser/files/wb_vault_create_998.py` — consequence: its step 3 clicked the removed
  `.vault-attributes` banner; the step is removed and `EXPECTED` is 7.
- `crates/ralphy-daemon/ui-tests/vault-page.mjs` is listed but not changed (see Files changed).

## Surprises / notes
- The peer pin fails on a type a listed type names; the two side unions had to join the list.

## Noticed, not touched
- `crates/ralphy-daemon/assets/ui/wb-vault-entries.ts` still handles the `vault-ignored` warning,
  which the daemon no longer sends since Stage 2.
- `crates/ralphy-daemon/src/tests/vault_access.rs` still asserts that no `.gitattributes` is
  written; harmless, now always true.
