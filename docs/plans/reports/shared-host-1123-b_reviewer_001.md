pass-with-fixes

## Reviewer verdict
First pass (deep, diff 25f7e301..7515387c): pass-with-notes.

| Check | Evidence | Result |
|---|---|---|
| C1.1 | `crates/ralphy-daemon/tests/cookie_names.rs:148` `assert_eq!(name, format!("ralphy_session_{}", a.id()))` | proven |
| C1.2 | `cookie_names.rs:161-163` a `Set-Cookie` starts with `ralphy_device_<id>=` | proven |
| C1.3 | `cookie_names.rs:172-173` A and B both `OK` on one `Cookie` header holding both cookies | proven |
| C1.4 | `cookie_names.rs:181` B `UNAUTHORIZED` on A's cookie (same token, `TOKEN` line 26) | proven |
| C1.5 | `cookie_names.rs:189-190` bare `ralphy_session=<value>` `UNAUTHORIZED` | proven |
| C1.6 | `cookie_names.rs:205-208` logout clears `ralphy_session_<id>` with `Max-Age=0` | proven |
| C1.7 | `cookie_names.rs:216-217` `CookieNames::for_daemon(None)` gives the bare names | proven |
| C1.8 | grep: no cookie name in `crates/ralphy-daemon/assets/ui` | proven |
| C1.9 | `changelog.d/1125.md`, `kind: feature` | proven |

Fault injection (first pass):

| Fault | Result |
|---|---|
| F1 `for_daemon` ignores the id | killed (C1.1, C1.2, C1.4, C1.5, C1.6) |
| F2 guard reads the bare session name | killed (C1.3, C1.5, C1.6) |
| F3 logout clears the bare name | killed (C1.6) |
| F4 audit layer reads the bare device name | **survived** (1478/1478) |
| F5 `for_daemon(None)` gives a suffixed name | killed (C1.7) |

Findings (first pass):
1. `routes/audit_layer.rs:264` (medium, test gap): F4 survived; a bare-name read would mint a new device on every visit.
2. `routes/api_security/session.rs:163` (low, test gap): no test sends the named session cookie to `GET /api/session`.
3. `auth/boot.rs:33,94` (low): `daemon_id: Option<&str>` accepts any text; a ULID type would make an unsafe cookie
   name impossible. Today the only source is a ULID (`serve.rs:110`).
4. `routes.rs:244,294` (low): the identity and the `AuthState` reach `router()` separately; consistent today.
5. `serve.rs:80` (low, note): a daemon whose identity file cannot be read serves with the bare names.

Points judged: the changed public cookie signatures have no caller outside `ralphy-daemon` and the plan's file list
asked for them; `AuthState::fixed_for_daemon` is a small test-driven constructor; f3bed589 changes no behavior.

Re-review (deep, fix commit 6a0953c7): pass. Both faults re-injected and killed, each by only its new test.
Note: the session test matches `"authed":true` by text; parsing the JSON would be stronger (optional).

## Arbiter classification
| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `routes/audit_layer.rs:264` | medium | must-fix | yes (unguarded contract) | yes | one test in the stage's test file |
| `routes/api_security/session.rs:163` | low | must-fix | yes (unguarded contract) | yes | one test in the stage's test file |
| `auth/boot.rs:33,94` | low | nice-to-have | no | - | the only source is a ULID |
| `routes.rs:244,294` | low | nice-to-have | no | - | `serve.rs` builds both from one id |
| `serve.rs:80` | low | nice-to-have | no | - | follows the plan's decision for a daemon with no identity |

## Fixes applied
- Finding 1: `the_named_device_cookie_is_read_back_and_not_minted_again` in `tests/cookie_names.rs` (commit
  6a0953c7). Red: `audit_layer.rs` reads `device::COOKIE_NAME`.
- Finding 2: `the_named_session_cookie_signs_in_and_the_bare_name_does_not` in the same file. Red: `session.rs`
  reads `cookie::COOKIE_NAME`.
Gates after the fix: stage verify 17/17, workspace suite 4011/4011, doctests, `changelog --check`, `verify-all`.

## Resolved by the parent
None open.

## Pending
None.
