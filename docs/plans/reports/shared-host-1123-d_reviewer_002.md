pass-with-fixes

## Reviewer verdict
No new review pass. This file records how the `Pending` item of `shared-host-1123-d_reviewer_001.md` (F1) was
settled by the person, and the fix that followed.

## Arbiter classification
| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `crates/ralphy-cli/src/daemon/shared_host.rs` `person_profiles` (F1) | medium | must-fix (after the person's decision) | yes | yes, once decided | the rule is now fixed by the person |

## Fixes applied
Commit fbc48c38 `fix(cli): an account hidden from the sign-in screen is not a person`:
- `shared_host.rs:90` `person_profiles(profiles: &[(String, String)], hidden: &[(String, u32)])`: a profile counts
  when its SID starts with `S-1-5-21-` and no `UserList` value of 0 names its account (`is_hidden`, line 97,
  case-insensitive). An unreadable `UserList` hides nothing and is logged.
- `shared_host/profile_list.rs` (new): the registry reads. The account name comes from the profile's `Sid` value
  through `LookupAccountSidW`; `hidden_accounts` reads `Winlogon\SpecialAccounts\UserList`.
- `crates/ralphy-cli/Cargo.toml`: the `Win32_Security` feature of the existing `windows-sys` dependency.
- Test `an_account_hidden_from_the_sign_in_screen_is_not_a_person` (the measured case: Corcino, Ale,
  CodexSandboxOffline with `UserList` 0 gives 2; the value 1 gives 3). Red: the hidden list is ignored.
- Live read on this machine (a temporary test, then deleted): hidden `CodexSandboxOffline=0`,
  `CodexSandboxOnline=0`; count 2.
Gates after the fix: stage verify 19/19, workspace suite 4037/4037, doctests, `changelog --check`, `verify-all`.

## Resolved by the parent
- F1 decision, by the person on 2026-12-09: "Ale is a real person; a tool's account should not count." Ale counts,
  so this computer is a shared host, which is correct. The rule for a tool's account is the standard Windows signal
  that the tool itself set: the account is hidden from the sign-in screen.

## Pending
None.
