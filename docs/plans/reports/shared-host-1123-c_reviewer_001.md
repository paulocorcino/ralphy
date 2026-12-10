pass-with-notes

## Reviewer verdict
Verdict: pass-with-notes (reviewer: light, diff range 25f7e301..0a8cfc7e).

| Check | Proof run | Evidence | Result |
|---|---|---|---|
| C1.1 | grep | `docs/DESIGN-SYSTEM.md` row "Plain-http warning line" (`.help-text`, 1 part) and the paragraph with both texts | proven |
| C1.2 | nextest (stamp) | `crates/ralphy-daemon/tests/plain_http_login.rs:153` `assert!(plain_http(NETWORK, None).await)` | proven |
| C1.3 | nextest (stamp) | `plain_http_login.rs:158` `assert!(!plain_http(NETWORK, Some("https")).await)` | proven |
| C1.4 | nextest (stamp) | `plain_http_login.rs:163` `assert!(!plain_http(LOOPBACK, None).await)` | proven |
| C1.5 | nextest (stamp) | `plain_http_login.rs:168-171` max-age == `SESSION_IDLE_TTL_SECS` | proven |
| C1.6 | nextest (stamp) | `plain_http_login.rs:176-179` max-age == `REMEMBERED_IDLE_TTL_SECS` | proven |
| C1.7 | UI suite (stamp) | `ui-tests/wb-login.test.mjs` "a plain http login sends no remember": `loginBody() == "code=123456"` | proven |
| C1.8 | UI suite (stamp) | same file, "a loopback login still sends remember": `loginBody() == "code=123456&remember=true"` | proven |
| C1.9 | changelog --check | `changelog.d/1126.md`, `kind: security` | proven |

Findings:
1. `crates/ralphy-daemon/src/routes/guard.rs:44` (low): a network client that sends `X-Forwarded-Proto: https`
   over plain http gets a remembered session. This is the trust of the existing `request_may_carry_a_secret` rule,
   which the plan says to reuse; not a regression; the cookie at risk is the liar's own.
2. Plan text, C1.5/C1.6 (info): the plan says a 30-day `Max-Age`; the code uses 7 days (remembered) and
   30 minutes (standard). The tests assert the real constants; the plan text was wrong, not the code.
3. `plain_http_login.rs:39-51` (info): five tests in one file set `RALPHY_DAEMON_DIR` to the same value through a
   `OnceLock`; safe under nextest and under `cargo test`.
4. `plain_http_login.rs:78-96` (info): the test computes a TOTP from the clock; the ±1-step window makes a flake
   unlikely.
5. `wb-login.part.html` (info): the markup is covered only by the manual check the plan lists.

## Arbiter classification
| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `routes/guard.rs:44` | low | nice-to-have | no | - | the existing, reused rule; stricter proxy trust is an ADR choice |
| plan C1.5/C1.6 | info | nice-to-have | no | - | plan text only; code and tests agree |
| `plain_http_login.rs:39-51` | info | nice-to-have | no | - | no race: one value, set once |
| `plain_http_login.rs:78-96` | info | nice-to-have | no | - | flake risk covered by the skew window |
| `wb-login.part.html` | info | nice-to-have | no | - | manual check by design |

## Fixes applied
None.

## Resolved by the parent
None open.

## Pending
None.
