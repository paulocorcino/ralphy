pass-with-fixes

## Reviewer verdict
pass-with-notes (reviewer: light, opus). Every check C1.1–C4.5 (24) has a located assertion that targets the
value the check names; scope matches the file lists plus each report's Deviations; the one-way doors hold as
written; the parent fixes c618912c9, dfc0611f6, 0264f1f53 and 3d3150d9a are sound.

Findings:
1. `crates/ralphy-daemon/src/vault/cloud.rs:193` medium (security): `meta.json` stored the raw
   `git remote get-url origin`; an origin `https://user:TOKEN@host/...` would send the token in plain text, and
   `meta.json` is create-only.
2. `cloud.rs:97` low: with no provider the `cloud` object still fills `vault_id` and `state`; the plan said null.
3. `cloud.rs:71` low: `pending` is written before the provider call; a daemon that dies mid-send leaves it.
4. `format.rs` info: an older daemon reads a version 2 file as not a vault (accepted by the door).
5. `wb-vault-store.ts:211` low: a reply with no `cloud` object keeps the previous checkout's cloud state.
6. info: `dispatch/argv.rs` 496, `routes/ws_command.rs` 492, `ui-tests/harness.mjs` 499 lines.
7. `docs/plans/_verify.py` ~290 low: the pass match is loose (name and a pass word on one line).

## Arbiter classification
| file:line | severity | class | defect? | mechanical + in scope? | reason |
|---|---|---|---|---|---|
| cloud.rs:193 | medium | must-fix | yes | yes | a credential leaves the host; one function in a listed file |
| cloud.rs:97 | low | nice-to-have | no | - | the UI hides the row when `available` is false |
| cloud.rs:71 | low | nice-to-have | no | - | the next send overwrites it; phase C owns stale pending |
| format.rs | info | nice-to-have | no | - | accepted by the header door |
| wb-vault-store.ts:211 | low | nice-to-have | no | - | only with a peer older than this phase |
| argv.rs, ws_command.rs, harness.mjs | info | nice-to-have | no | - | the size gate forces the split in the stage that grows them |
| _verify.py:290 | low | nice-to-have | no | - | fits the nextest and node output it reads |

## Fixes applied
- Finding 1: 32b90900e. `without_credentials` removes the user and password of the URL authority before the label
  is written; test `the_label_never_carries_a_credential_of_the_origin`, seen red with the user part kept.
  `gate --fast` green after the fix (`docs/plans/logs/cloud-storage-1324-a-fix-gate.log`).

## Resolved by the parent
none

## Pending
none
