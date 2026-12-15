# peer-cloud-1378 — reviewer gate (deep)

Diff range `2c14d2cd0..HEAD`. Three passes: the first review at `28ab1f6f7`, a re-review of the fix round at
`d66eee371`, and the fixes of the re-review's findings (`97bf6fb6e`, `fc2c11b95`, `411736d94`).

## Verdicts
- Review 1 at `28ab1f6f7`: **pass-with-notes**. Every check C1.1–C5.10 has a located assertion; 4 of 5 injected
  faults were caught; one survived (the excluded-vault consent rule had no test).
- Re-review at `d66eee371`: **pass-with-notes**. All eight must-fix fixes judged correct; 4 of 4 injected faults
  were caught; 3 new low findings (N1–N3), all fixed below.

## Findings and their outcome
| Finding | Severity | Outcome | Commit |
|---|---|---|---|
| F1 excluded vault gives bytes: no test | medium | test added | 2fcaa6a4d |
| F2 body caps sized from the content limit, not the sealed file | medium | `SEALED_VAULT_LIMIT`, test at the limit | 610d04a75, 4e90fa442 |
| F3 a long send lets the claim lapse before the result | medium | claim renewed before the result POST | c19dcf72a |
| F4 page deadline 20 s, relay 30 s | low | 60 s for install and restore-entry | 56a0321fc |
| F5 old `pending_since` after a daemon gets its own connection | low | open: follow-up | — |
| F6 `status()` called twice per send | low | open: follow-up | — |
| F7 fallback host written twice | low | one `vault::NO_IDENTITY_HOST` | a767045aa |
| F8 install race into a checkout with no vault | low | create-new write, refused with a status | f081b5dc3, fc2c11b95 |
| F9 one 403 for two refusals | low | open: follow-up | — |
| F10 bare `.ok()` on new lines | low | errors logged at debug | 6748acc7d |
| F11 C2.1 fixed sleep; C2.3 no positive control | medium/low | wait for the nudge; control added | 82b7d6cd8 |
| C1.11 claim text out of date | — | plan text updated | d66eee371 |
| Holder check is coordination, not authentication | — | one comment | c8b703a92 |
| N1 `SEALED_VAULT_LIMIT` is not a true bound | low | doc comment says so | 411736d94 |
| N2 refused renewal still stamps the hash | low | warn log, no stamp | 97bf6fb6e |
| N3 page read the install race as "cannot read Google Drive" | low | own status 412 and text | fc2c11b95 |

## Fault injection
| Fault | Proof | Caught |
|---|---|---|
| excluded check removed (`for_main.rs`) | review 1: none; after F1: `the_bytes_of_an_excluded_vault_are_refused` | after fix |
| holder check removed (`main_side.rs`) | `the_vault_bytes_go_only_to_the_holder_of_the_claim` | yes |
| claim hold + 2 s (`main_claim.rs`) | `a_claim_that_was_not_renewed_ends_after_three_minutes` | yes |
| no grant needed over a vault (`access.rs`) | `a_token_without_a_grant_cannot_replace_a_peer_vault` | yes |
| pending filter flipped (`state.rs`) | C3.4 and C3.5 tests | yes |
| `SEALED_VAULT_LIMIT = VAULT_LIMIT` | `a_vault_at_its_size_limit_fits_the_largest_sealed_file` | yes |
| no claim renewal before the result | `a_send_that_outlasts_the_claim_is_still_recorded_on_the_peer` | yes |
| `Existing::Refuse` ignored | `an_install_that_expects_no_vault_leaves_a_vault_that_is_there` | yes |

## Left open (follow-up, not defects of this change's checks)
- F5: skip `cloud-no-sender` while the daemon sends by itself, or send waiting vaults when the connection comes.
- F6: pass the first `sends_by_itself` result into the send.
- F9: a distinct status for a restore-entry refused because the link carries no secret safely.
- `vault/cloud.rs` `file_vault_id` (older than this branch) drops errors with bare `.ok()`.
- A long send still holds up the claim round of other peers; only the result POST is protected.
- Test weaknesses: C2.17 and C2.19 are held by the peer guard; C4.11 does not prove the peer was asked;
  C5.7 checks a detail string the test wrote; the targets fixture has label == repo.
