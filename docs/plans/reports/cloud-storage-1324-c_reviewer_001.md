pass-with-notes

## Reviewer verdict
pass-with-notes (reviewer: light, opus). 12/12 checks have a located assertion that targets the value the check
names. The doors hold: `cloud-vaults.json` `vault_space` (absent = off) and `excluded` by vault id with serde
defaults; one 60 s timer per vault id restarted by each capture; turning the switch on sends nothing at once; the two
attention kinds are not dismissable and clear on the next good send; `POST /api/cloud-storage/space {"vaults": bool}`
with `deny_unknown_fields`; `vault.cloud.exclude` refused to a bearer. No consent defect: the switch and the
exclusion are read when the timer fires, before any read or upload; an unreadable state file counts as off.

Findings:
- F1 `vault/cloud.rs:578-586` low: a send already running (or started in the gap after its check) completes after
  the switch goes off; at most one send per vault.
- F2 `vault/cloud.rs:509` low: a restart drops the in-memory failed-send request until the next failure (known
  decision; the modal still shows `failed`).
- F3 `ui-tests/wb-attention-cloud.test.mjs` low: the detail assertion checks the test's own input; the Rust C1.4
  assertion is the real proof.
- F4 `vault/cloud/tests.rs:344` low: C1.1 does not show the timer fired; C1.2 shows it does with the same setup.
- F5 `schedule.rs:110` info: two checkouts with the same vault id captured within 60 s send only the last one.
- `dispatch/argv.rs` has 497 lines: the next verb needs a split first.

## Arbiter classification
| file:line | severity | class | defect? | mechanical + in scope? | reason |
|---|---|---|---|---|---|
| cloud.rs:578 (F1) | low | open | yes | no | narrowing it needs a lock design choice |
| cloud.rs:509 (F2) | low | nice-to-have | no | - | a decision of Stage 1, the modal keeps the state |
| wb-attention-cloud.test.mjs (F3) | low | nice-to-have | no | - | the Rust test proves the check |
| tests.rs:344 (F4) | low | nice-to-have | no | - | C1.2 covers the timer firing |
| schedule.rs:110 (F5) | info | nice-to-have | no | - | the plan's own rule |

## Fixes applied
none

## Resolved by the parent
- F1: is a send that finishes after the switch goes off a consent breach? No. The send began while the operator's
  consent stood (the switch was read on at the start of that send, `cloud.rs:571-587`), every later timer re-reads
  the switch, and the leak is bounded to one send per vault that is already running. Nothing changes; the PR body
  states that a send already running finishes.

## Pending
none
