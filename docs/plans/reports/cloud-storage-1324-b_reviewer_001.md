pass-with-fixes

## Reviewer verdict
pass-with-notes (reviewer: deep, opus). 30/30 checks have a located assertion that targets the value the check
names. Fault injection: 4 of 5 faults failed their proof; the fifth (the 401 retry dropped, `lib.rs` `with_drive`)
survived. No token leak, no SSRF through the peer relay; the four one-way doors hold; no new third-party package;
no Google URL outside `ralphy-storage-gdrive`; `release.yml` has no `pull_request` trigger and keeps the secrets in
the build step's env.

Findings:
- F1 `ralphy-storage-gdrive/src/lib.rs:261-265` medium: unset repository secrets reach `option_env!` as `Some("")`,
  so a release build claims Google Drive and its Connect always fails.
- F2 `ralphy-storage-gdrive/src/http.rs:61-70` low: `http://localhost:1@evil.example` passes the loopback rule.
- F3 `ralphy-storage-gdrive/src/lib.rs:384-395` low: no test covers the 401 renew-and-retry (surviving mutant).
- N1 `drive.rs:303-310`: the resumable session `Location` is checked for https, not for the API host.
- N2 `wb-cloud-storage.ts:76`: `window.open(verify_url)` checks no scheme.
- N3 `tests.rs:420`: C2.7 proves the read stops early, not exactly at the cap.
- N4 `api_cloud_storage/peer.rs`: a peer's 401 reaches the page with no wording of its own.
- N5 `release.yml:390-391`: the client values are visible to third-party build scripts (accepted by ADR-0103 D7).
- The 256-byte body limit of the POST routes has no test.

## Arbiter classification
| file:line | severity | class | defect? | mechanical + in scope? | reason |
|---|---|---|---|---|---|
| lib.rs:261 (F1) | medium | must-fix | yes | yes | true today: the secrets are not set yet |
| http.rs:61 (F2) | low | must-fix | yes | yes | the rule's own claim is false; one guard |
| lib.rs:384 (F3) | low | must-fix | yes | yes | a surviving mutant; one test with the fake |
| drive.rs:303 (N1) | note | nice-to-have | no | - | Google answers over https |
| wb-cloud-storage.ts:76 (N2) | note | nice-to-have | no | - | the URL comes from Google or a trusted peer |
| tests.rs:420 (N3) | note | nice-to-have | no | - | an exact bound cannot be measured through TCP buffers |
| peer.rs (N4) | note | nice-to-have | no | - | nothing breaks |
| release.yml (N5) | note | nice-to-have | no | - | accepted by the plan's Context (D7) |
| body limit | note | nice-to-have | no | - | the limit is in the code |

## Fixes applied
4dc605ef1 (fix subagent, opus):
- F1: `Client::from_build` with `non_blank`; test `a_blank_build_client_is_no_client`.
- F2: `check_base` refuses an authority with `@`; two cases added to `only_a_loopback_endpoint_may_be_plain_http`.
- F3: the fake refuses one Drive call with 401; test `a_refused_access_token_is_renewed_once` asserts the verb
  succeeds and one more `/token` request was made.
Each test seen red under its own mutation. `ralphy-storage-gdrive` 17/17, clippy clean, `gate --fast` green.
Re-review (the plan has critical stages): the parent read the fix diff; the fixes stay in the crate and match the
findings.

## Resolved by the parent
none

## Pending
none
