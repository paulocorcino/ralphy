# Stage 3 — The vault that is only on this computer raises an attention request — Post-stage report

**Backlog items:** #1409
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** vault-1405.md

## Files changed
- `src/vault/cloud.rs`: `Problem::OnlyHere`; `send_problems_with` adds `pending::only_here`.
- `src/vault/cloud/pending.rs`: `only_here` (vaults of the registry with no cloud copy: space off, excluded, or no `last_version`), `file_time` for a stable `since`.
- `src/vault/cloud/for_main.rs`: `outcome_of` arm for the new problem (consequence of the exhaustive match).
- `src/vault/cloud/pending/only_here_tests.rs` (new): C3.1-C3.5 and the golden fixture.
- `src/vault/cloud/pending/tests.rs`: four helpers made `pub(super)` for the new sibling file.
- `src/attention.rs`: `Kind::VaultOnlyHere` (dismissable), id doc.
- `src/attention/cloud.rs`: `only_here_request` (id `vault-only-here:<vault_id>`, detail = checkout, none for the primary).
- `src/attention/telegram.rs` and `telegram/tests.rs`: no message; C3.6 sits in the telegram test module because `what` is private.
- `assets/ui/wb-attention-kinds.ts`: the kind; text `This vault is only on this computer.`; action `vault` (opens the vault modal).
- `ui-tests/wb-attention-cloud.test.mjs` (C3.7) and `fixtures/api-attention--vault-only-here.json`.
- `changelog.d/1409.md`: internal.

## Gate results
Daemon suite: 2026 passed (5 leaky), `--retries 2`. Verify script result is in its stamp.

## Acceptance criteria audit
C3.1-C3.6 pass (cargo nextest), C3.7 passes (node --test).
Red: the new tests could not compile before the code; after it, two mutations were run
(see commit body).

## Deviations from plan
- `crates/ralphy-daemon/src/attention/telegram/tests.rs`: holds C3.6, because `what` is private to the telegram module.
- `crates/ralphy-daemon/src/vault/cloud/for_main.rs`: the exhaustive match on `Problem` needs the new arm.
- `crates/ralphy-daemon/src/vault/cloud/pending/tests.rs`: four helpers made `pub(super)` for the new sibling test file.
- C3.6 lives in `attention/telegram/tests.rs`, not `only_here_tests.rs`.
- `pending/tests.rs` helpers made `pub(super)`.

## Surprises / notes
- A fresh vault with the space on raises the request until its first send.
- The tooltip of the row still reads "Open the vault password check" (`wb-attention.ts`, not in scope).
