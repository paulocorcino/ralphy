# Stage 3 — The vault button and the vault modal: create and open — Post-stage report

**Backlog items:** #998
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-v1.md

## Files changed

- `crates/ralphy-daemon/assets/ui/wb-files.part.html`: a `.head-act` button with the Lucide
  `vault` icon, before the search button; `@click.stop="$dispatch('workbench:vault-open')"`.
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts` (new): the store `vault`: `repo`,
  `checkout`, `state` (`unknown` / `none` / `closed` / `open`), `gitattributes`, `entries`,
  `busy`, `error`; `readOpenCheckout`, `load`, `create`, `open`, `addAttributes` over one
  `request`, which sends the verb through `WBDaemon.observe` and narrows the reply fields
  (`stateOf`, `attributesOf`, `entriesOf`). A failure is kept as `WBFail.cause` text. No
  password is kept in the store.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.ts` (new): the component `wbVaultDialog`:
  the open flag `vaultOpen`, the typed `password` and `confirm` (cleared when a request is
  sent and when the modal closes), `createBlocked` (15 code points, both equal), `openBlocked`,
  and one `show*` member per section.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` (new): the modal: head (Lucide
  `vault`, "Vault", the project and worktree), sections `vault-create` (two password fields,
  the rule, the two warnings), `vault-open` (one password field), `vault-list` (the entries or
  "The vault has no files yet."), `vault-attributes` (the warning and "Add the line"), a
  `.side-error` line, and the foot (Cancel or Close, Create, Open). Password fields use
  `.set-input`, `type="password"`, `autocomplete="new-password"`, inside `x-if="vaultOpen"`.
- `crates/ralphy-daemon/assets/ui/index.html`: the part line after the move dialog.
- `crates/ralphy-daemon/ui-tests/wb-vault-dialog.test.mjs` (new): C3.1–C3.7.
- `crates/ralphy-daemon/ui-tests/index.mjs`: imports the new test file.
- `docs/vault.md` (new): the user guide: what the password protects (D1, both limits), the
  15-character rule, unlimited guessing, "A lost password loses the content", create, open,
  and the `.gitattributes` line.
- `docs/README.md`: a row that links `vault.md`.
- `tests/browser/files/wb_vault_create_998.py` (new): the browser check, 8 checks.
- `changelog.d/998.md` (new): `kind: feature`, `topic: vault`, with a headline.

## Gate results

- UI suite: `node --test crates/ralphy-daemon/ui-tests` 1799/1799 before the event-map line;
  tsc, oxlint, oxlint type-aware and oxfmt pass on the UI.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297/297.
- `cargo nextest run -p ralphy-daemon --locked`: 1497/1498 at first run; the one failure
  (`every_workbench_event_name_is_in_the_typed_list`) was fixed by the event-map line in
  `globals.d.ts`, then the module-graph, shell-family and page-wiring tests passed (16/16).
- `gate --fast`: see the verify script stamp.

## Acceptance criteria audit

- C3.1–C3.7: the seven named UI tests pass, each seen red alone under its own mutation (the
  `red:` lines of the commit).
- C3.8: `docs/vault.md` line 29: "A lost password loses the content."
- C3.9: `python tests/browser/files/wb_vault_create_998.py`: 8/8 on a scratch daemon (a fresh
  `RALPHY_DAEMON_DIR`, free ports, stopped by its own handle). Screenshot of the create form:
  `.ralphy/screenshots/wb_vault_create_998.png`.
- C3.10: `cargo run -q -p xtask -- changelog --check`: 14 fragments parse.

## Deviations from plan

Consequences outside the file list:

- `crates/ralphy-daemon/assets/ui/main.ts`: registers the store `vault` and the component
  `wbVaultDialog`; `main.ts` is the module that registers stores (the brief names "another
  registering module" as a consequence). `app.ts` registers nothing and is not changed.
- `crates/ralphy-daemon/assets/ui/wb-alpine.ts`: `vault: VaultStore` in the `$store` type of
  `AlpineMagics`, so a component reads `this.$store.vault` typed.
- `crates/ralphy-daemon/assets/ui/globals.d.ts`: `store(name: "vault")` on the Alpine type, and
  `"workbench:vault-open"` in `WindowEventMap`
  (`every_workbench_event_name_is_in_the_typed_list` requires it).
- `crates/ralphy-daemon/assets/ui/styles/08-modals.css`: `.vault-modal` joins the
  `.security-modal` width rule (560px, as `modal.md` records).
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: `wb-vault-dialog.ts` and
  `wb-vault-store.ts` in `SHELL_FAMILY` (`the_shell_family_lists_every_module_on_disk`).
- `crates/ralphy-daemon/ui-tests/harness.mjs`: the store in `STORES` and the component in
  `MODULE_COMPONENTS`, so `loadShell` and `loadComponent` build them.

Other:

- The open flag lives in the component (`vaultOpen`), not in the store. Two existing tests
  require it: `Escape closes every modal` (a scrim's flag belongs to its component) and
  `each modal's password fields render when THAT modal is open` (the `x-if` is the scrim's
  flag). So the button sends `workbench:vault-open` with `$dispatch`, as the Spend, Hosts and
  Add a project buttons do, and the modal calls `$store.vault.readOpenCheckout()` when it opens.
- The open form's password field also uses `autocomplete="new-password"`, as the plan says, so
  the browser does not fill in the ADE login password.
- The close button of the head uses the Lucide `x` icon (a new icon is Lucide), not `bi-x-lg`.
- The foot button reads "Close" when the vault is open (no Create or Open there), "Cancel"
  otherwise.

## Decisions

- The vault reply fields are narrowed in `wb-vault-store.ts` (`"state" in reply`, a type
  check), not added to `DaemonReplies` in `globals.d.ts`: that type is hashed by
  `peer_reply_types_are_pinned_to_the_protocol_version`, and a vault verb is never relayed to
  a peer, so a protocol version bump would pay for nothing.

## Surprises / notes

- The first `gate --fast` failed only on `ui-copy`: the warning quoted the line
  `.ralphy.vault binary`, and the copy rules ban the lowercase product name in UI text. The
  warning now says that `.gitattributes` "does not mark the vault file as binary"; the user
  guide still names the exact line. The stage commit was amended.

- The fixture `vault.state` has `gitattributes: false`; a test that needs the line present
  spreads it with `gitattributes: true`.
- `docs/design-system/icon.md` says Lucide has 55 uses in parts; the parts held 44 before this
  stage and 47 after it (index.html is not a part). Not changed here.
