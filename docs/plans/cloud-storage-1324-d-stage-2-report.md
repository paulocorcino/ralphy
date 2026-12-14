# Stage 2 — Pick a version to resolve a conflict, in the ADE — Post-stage report

**Backlog items:** #1329
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-d.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts` - `CloudVersion`, `conflict` in `VaultCloud`, and `conflicted`, `versions`, `versionText`, `keep` (asks, then sends `vault.cloud.pick`).
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html` - the `vault-cloud-conflict` block in the cloud row.
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts` - `cloud-conflict` in the type and the three switches.
- `crates/ralphy-daemon/ui-tests/wb-vault-cloud.test.mjs` - two conflict tests.
- `crates/ralphy-daemon/ui-tests/wb-attention-cloud.test.mjs` - the kind test.
- `changelog.d/1329.md` - feature fragment.

## Gate results
Named UI tests pass; the verify script holds the gate result.

## Acceptance criteria audit
- C2.1, C2.2, C2.3: pass (node --test of the two files). C2.4: run by the verify script.

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts`: `vault.cloud.pick` added to the `VaultVerb` union (consequence: the store sends the verb).

## Surprises / notes
- The conflict block sits after the Send now button, so the existing test that takes the first button of the row still finds it.
