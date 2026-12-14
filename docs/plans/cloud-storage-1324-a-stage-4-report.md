# Stage 4 — Send now and the cloud state in the vault modal — Post-stage report

**Backlog items:** #1326
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-a.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts`: new `wbVaultCloud` component, the `cloud` reply parser, the "N minutes ago" text.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`: the cloud row (a `sec-card` with a note and a Send now button), bindings only.
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts`: `cloud` field, kept from any reply that holds it; verb `vault.cloud.send`.
- `crates/ralphy-daemon/ui-tests/wb-vault-cloud.test.mjs`: tests C4.1 to C4.4; `ui-tests/index.mjs` imports it.
- `changelog.d/1326.md`: `kind: internal`.

## Gate results
- UI tests of the new file: 4 of 4 pass. Changelog check: pass.
- The verify script runs the fast gate and the UI suite; its stamp is the proof.

## Acceptance criteria audit
- C4.1 to C4.4: pass (named tests). C4.5: pass.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/main.ts` instead of `wb-app.ts`: components are registered there.
- `crates/ralphy-daemon/ui-tests/harness.mjs`: the test loader lists each component by name.
- `crates/ralphy-daemon/src/tests/shell_modules.rs`: the pin lists every UI module.
- `docs/DESIGN-SYSTEM.md` not changed: the row uses Card, Status text and Button as listed.

## Surprises / notes
- The row shows only when the vault exists and `cloud.available` is true.
- The new files are not in the verify script's file list (`main.ts`, `harness.mjs`, `shell_modules.rs`): the scope check reads Deviations.
