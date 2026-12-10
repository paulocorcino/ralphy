# Stage 1 — Plain-http warning line and no remembered session — Post-stage report

**Backlog items:** #1126
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-c.md

## Files changed

- `docs/DESIGN-SYSTEM.md` — catalog row "Plain-http warning line" (`.help-text`, 1 part) and a paragraph with
  its two texts and its place (own commit `docs(design-system): add the plain-http warning line`).
- `crates/ralphy-daemon/src/routes/api_security/session.rs` — `SessionState.plain_http` =
  `!request_may_carry_a_secret(headers)`; `login_submit` mints `Remembered` only when `form.remember` and the
  request may carry a secret.
- `crates/ralphy-daemon/assets/ui/wb-api.ts` — `plain_http: boolean` in the `GET /api/session` reply.
- `crates/ralphy-daemon/assets/ui/wb-connection-store.ts` — `workbench:auth-read` carries `plainHttp`.
- `crates/ralphy-daemon/assets/ui/wb-login.ts` — `plainHttp` state set from `workbench:auth-read`;
  `loginBody()` sends `remember` only when checked and not `plainHttp`.
- `crates/ralphy-daemon/assets/ui/wb-login.part.html` — the warning line (above the button) and the text in place
  of the checkbox, both `.help-text`, bound to `plainHttp`.
- `crates/ralphy-daemon/ui-tests/wb-login.test.mjs` — C1.7, C1.8.
- `crates/ralphy-daemon/tests/plain_http_login.rs` — new: C1.2–C1.6 through `oneshot` on a `0.0.0.0` bind with
  `10.1.1.50` declared and the RFC seed armed in a temp `RALPHY_DAEMON_DIR`.
- `changelog.d/1126.md` — `kind: security`.

## Gate results

- `gate --fast`: pass. `cargo nextest run -p ralphy-daemon --locked`: pass. UI suite: pass.
- `changelog --check`: pass.

## Acceptance criteria audit

- [x] C1.1 design-system entry
- [x] C1.2–C1.6 router tests, each seen red alone under its own mutation
- [x] C1.7–C1.8 UI tests, each seen red alone
- [x] C1.9 changelog fragment

## Deviations from plan

- `crates/ralphy-daemon/assets/ui/globals.d.ts` — consequence: the typed `workbench:auth-read` event detail
  gains `plainHttp`, or `wb-connection-store.ts` and `wb-login.ts` do not type-check.
- `crates/ralphy-daemon/src/tests.rs` — consequence: `login_set_cookie` sent no `Host`, which now counts as
  plain http, so `remember_me_mints_a_week_long_cookie_that_authorizes` got the standard session. The helper
  now sends a loopback `Host: 127.0.0.1:7257`, as a loopback browser does.
- C1.5/C1.6 say "30-day `Max-Age`". `cookie.rs` sets `Max-Age` to the kind's idle window: 7 days for a
  remembered session (`REMEMBERED_IDLE_TTL_SECS`), 30 minutes for a standard one. The tests assert those
  constants; the claim (remembered vs standard) is unchanged.
- The five router tests share one file and each sets `RALPHY_DAEMON_DIR` to the same per-process directory
  (a `OnceLock`); nextest runs each test in its own process, so no two values race.

## Surprises / notes

- `AuthState::fixed` binds 127.0.0.1 and refuses a `10.1.1.50` `Host`, so the network case needs
  `AuthState::boot` with a declared host and a seed on disk.
