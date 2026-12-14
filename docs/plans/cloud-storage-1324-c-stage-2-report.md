# Stage 2 — The switch, the exclusion and the send attention requests in the ADE — Post-stage report

**Backlog items:** #1328
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** cloud-storage-1324-c.md

## Files changed
- `crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts`: `vault_space` in the reply type; `spaceShown`, `vaultSpace`, `spaceNote` (one line: the encrypted vault file and the folder name leave the machine) and `toggleSpace`, which posts `{"vaults": bool}` and shows the state the reply gives.
- `crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts`: `excluded` in `VaultCloud`; `isExcluded`, `toggleExcluded` (`vault.cloud.exclude`); the row says "This vault is not sent." when excluded.
- `crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html`: the checkbox "Do not send this vault".
- `crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts`: `cloud-send-failed` and `cloud-quota-full` in every exhaustive switch.
- `crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs`, `wb-vault-cloud.test.mjs`: the C2.1 and C2.2 tests.
- `crates/ralphy-daemon/ui-tests/wb-attention-cloud.test.mjs` (new), `ui-tests/index.mjs`: the C2.3 test and its import.
- `changelog.d/1328.md`: feature fragment.

## Gate results
See the verify script stamp. `node --test crates/ralphy-daemon/ui-tests`: 2032 pass, 0 fail. `changelog --check`: ok.

## Acceptance criteria audit
- [x] C2.1 the vault space switch turns sending on
- [x] C2.2 the vault modal excludes its checkout from sending
- [x] C2.3 the attention list shows a failed send and a full drive
- [x] C2.4 changelog check

## Deviations from plan
- `crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html`: holds the switch binding, because the listed `wb-cloud-storage.part.html` does not exist (the Cloud storage markup lives here).
- `crates/ralphy-daemon/assets/ui/wb-api.ts`: route type of `POST /api/cloud-storage/space`, so `apiFetch` types the reply.
- `crates/ralphy-daemon/assets/ui/wb-vault-store.ts`: `vault.cloud.exclude` added to `VaultVerb`.

## Surprises / notes
- The switch shows only while this daemon is connected. A peer has no switch.
- red (seen before the code): each of the three new tests failed alone with the production code absent.
