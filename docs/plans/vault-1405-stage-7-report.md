# Stage 7 — The ADE shows profile chips, the collision line and the Command panel — Post-stage report

**Backlog items:** #1410 (ADE), #1411 (ADE), #1412 (ADE)
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** vault-1405.md

## Files changed

- `docs/DESIGN-SYSTEM.md` — entries for the profile chips and menu (`.vault-profile-chip`,
  `.vault-profile-menu`, `.vault-profile-clash`) and the Command button and panel
  (`.vault-command`, `.vault-command-panel`, `.vault-command-line`); a key-table row for Enter
  in the profile name field; the Add a file row now cites line 201 (it cited 185, stale).
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css` — the chip, menu, line and panel
  styles, after `.vault-fields`.
- `crates/ralphy-daemon/assets/ui/wb-vault-profiles.ts` — new: `chipsOf`, `knownProfiles`
  (`dev` first, then each used profile, sorted), `variableName`, `variablesOf`,
  `collisionLine`, `placeBelow`, and the `wbVaultProfiles` menu component.
- `crates/ralphy-daemon/assets/ui/wb-vault-command.ts` — new: `runCommand`, `shellCommand`
  and the `wbVaultCommand` panel (own `vault.secrets` read on open, profile selector, copy,
  variable line, console row through `WBConsole.open({ repo, plain: true, command })`).
- `crates/ralphy-daemon/assets/ui/wb-vault-secrets.ts` — `Secret.profiles?` read from
  `vault.secrets`; `chipsOf`, `chipClass`, `openProfiles`, `saveProfiles` (sends
  `vault.secret.save` with `{ secret, profiles }` and no `fields`), `collisionOf`,
  `hasCollision`; `copied` is exported for the panel.
- `crates/ralphy-daemon/assets/ui/main.ts` — registers `wbVaultProfiles` and `wbVaultCommand`.
- `crates/ralphy-daemon/src/tests/shell_modules.rs` — the two modules in `SHELL_FAMILY`.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` — the Command panel in the tab
  bar, the chips in each secret head, the collision line under the fields, the one profile
  menu after the list, `@workbench:vault-dismiss.window` on the dialog root and
  `@workbench:vault-profiles-save.window` on the secrets section.
- `crates/ralphy-daemon/ui-tests/wb-vault-profiles.test.mjs` — new: C7.1–C7.4.
- `crates/ralphy-daemon/ui-tests/wb-vault-command.test.mjs` — new: C7.5–C7.7.
- `crates/ralphy-daemon/ui-tests/index.mjs` — imports the two tests.
- `changelog.d/1411.md` — new, `kind: internal`.

## Gate results

- C7.1–C7.7: each named test ran and passed in `node --test` of the two files; each was seen
  red alone under one production mutation (lines in the commit body).
- `gate --fast` before the commit: every lint row green after the fixes listed under
  Surprises; the verify script runs the gate again after the commit.
- `cargo nextest run -p ralphy-daemon -p xtask --locked --retries 2` before the commit:
  2336 tests run, 2336 passed, 2 skipped, none on a retry.

## Acceptance criteria audit

- [x] A secret in `dev` and `prod` shows two chips; a secret with none one dashed `No profile`.
- [x] The menu saves `profiles` with `vault.secret.save`; `+ New profile…` adds a profile.
- [x] `dev` is always in the menu; a profile no secret uses is not listed; no rename.
- [x] The collision line `⚠ <NAME> is also in "<secret>" for PROFILE.` on the second secret only.
- [x] The panel: `dev` first, `ralphy vault run -- ` / `ralphy vault run --profile <name> -- `,
  copy, the variable names of the profile on one line, and `>_ Open a console with PROFILE`,
  which opens a plain console with `ralphy vault shell` (`--profile <name>` when not `dev`).
- [x] DESIGN-SYSTEM entries (C7.8).

## Deviations from plan

Consequences outside the file list, no design choice:
- `crates/ralphy-daemon/assets/ui/globals.d.ts` — the three new window events
  (`workbench:vault-profiles-open`, `workbench:vault-profiles-save`, `workbench:vault-dismiss`)
  in `WindowEventMap`: `sendWindow` refuses an unlisted name at type-check.
- `crates/ralphy-daemon/ui-tests/harness-components.mjs` — `wbVaultProfiles` and
  `wbVaultCommand` in `MODULE_COMPONENTS`, so `loadComponent` can build them.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs` — `Secret` is a pinned page type; its new
  optional `profiles` moves the hash. Protocol 7 stays, one comment line added (the rule the
  brief's Known traps gives).

Not done as planned: the form save of an edited secret does not send `profiles`. The daemon
keeps a secret's own profiles when the payload has none, so a resend changes nothing; the
profile save itself goes through the secrets section (`saveProfiles`).

## Decisions

- The menu is one element for the whole list (ADR-0073 amendment 3), not one per row. A chip
  sends `workbench:vault-profiles-open` with the secret, its profiles, the known profiles and
  the anchor; each menu change sends `workbench:vault-profiles-save`, which `wbVaultSecrets`
  saves, so the list has one owner. Rejected: a nested `x-data` per row that reads the outer
  `secrets` and `request`: ADR-0073 D4 forbids reading the outer scope.
- The variable rule is written in TypeScript (`variableName`, pointing at `variable_name` in
  `vault/verbs/cli.rs`): the `vault.secrets` reply gives `env` but not the variable a field
  without one gets. Rejected for this stage: a `variable` field in the `vault.secrets` reply,
  which changes a daemon file, its golden fixture and the `reply_fields` list, all outside
  the file list. Only fields with a value count (`set`), as the daemon gives only those.
- `Secret.profiles` is optional in the page type (peer pin rule); `profilesOf` reads it.
- Both dropdowns are `position: fixed` under their anchor (`placeBelow`): the modal body
  scrolls (`overflow: auto`) and would clip an absolute one.
- The console row also activates the Consoles tab and closes the modal
  (`workbench:vault-dismiss`), so the operator sees the new console.

## Surprises / notes

- The first `gate --fast` failed on: the fragment over 140 characters; markdownlint MD037 on
  `">_ Command"` (now in backticks); oxlint `no-array-sort`, `no-array-callback-reference`,
  `consistent-function-scoping` (test) and two unneeded `as MenuPlace`; oxfmt on
  `wb-vault-command.ts`; the `peer_reply_pin` ratchet. All fixed.
- Manual verification (live check of #1410 in a scratch store, browser check and screenshots)
  is not run in this stage: it belongs to the End-to-end summary.

## Noticed, not touched

- The `vault.secrets` reply could carry the `variable` of each field (as `vault.show` does
  through `cli.rs`), so the ADE would read the variable rule instead of repeating it.
