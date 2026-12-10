# Stage 1 — Session and device cookies named per daemon — Post-stage report

**Backlog items:** #1125
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** shared-host-1123-b.md

## Files changed

- `crates/ralphy-daemon/src/auth.rs` — split first (commit f3bed589, no behavior
  change); then `AuthState` holds `cookie_names` and exposes `cookie_names()`.
- `crates/ralphy-daemon/src/auth/boot.rs` — new: `boot`, `localhost`, `fixed`,
  `rebuild` and the detached-path helpers. `boot` takes `daemon_id: Option<&str>`;
  new `fixed_for_daemon(policy, epoch, daemon_id)` (`fixed` delegates with `None`).
- `crates/ralphy-daemon/src/cookie.rs` — `CookieNames { session, device }` with
  `for_daemon`; `set_cookie_value[_with]`, `clear_cookie_value[_with]` and
  `from_cookie_header` take the name first. `COOKIE_NAME` stays the bare name.
- `crates/ralphy-daemon/src/cookie/tests.rs` — the helpers' tests pass `COOKIE_NAME`.
- `crates/ralphy-daemon/src/device.rs` — `id_in_cookie_header(name, header)` and
  `set_cookie_value(name, value, secure)`.
- `crates/ralphy-daemon/src/auth/session.rs` — `cookie_valid`, `cookie_login`,
  `slide_cookie` take the cookie name.
- `crates/ralphy-daemon/src/routes/guard.rs` — `require_auth` and
  `run_with_slid_cookie` use `state.cookie_names().session`.
- `crates/ralphy-daemon/src/routes/api_security/session.rs` — login, logout and
  `/api/session` use the session name of the `AuthState`.
- `crates/ralphy-daemon/src/routes/audit_layer.rs` — new `AuditLayerState { audit,
  device_cookie }`; the layer reads and mints the device cookie under that name.
- `crates/ralphy-daemon/src/routes.rs` — builds `AuditLayerState` with
  `auth.cookie_names().device`.
- `crates/ralphy-daemon/src/serve.rs` — computes `daemon_id` once and passes it to
  `AuthState::boot` and `spawn_peer_tasks`.
- `crates/ralphy-daemon/tests/cookie_names.rs` — new: C1.1–C1.7. Both daemons
  share one token, so only the cookie name tells their cookies apart.
- `tests/browser/console/wb_console_audit.py`,
  `tests/browser/security/wb_device_audit.py` — find the device cookie by the
  prefix `ralphy_device`.
- `changelog.d/1125.md` — `kind: feature`.

## Gate results

- `cargo run -q -p xtask -- gate --fast`: every row ok, exit 0.
- `cargo nextest run --workspace --locked`: 4009 passed, 14 skipped.
- `cargo test --doc --workspace --locked`: exit 0.
- Browser checks, run by hand one at a time: `wb_device_audit.py` 14/14,
  `wb_console_audit.py` 8/8.

## Acceptance criteria audit

- [x] C1.1–C1.7: each named test passes in `cargo nextest run -p ralphy-daemon`.
- [x] C1.8: no `ralphy_session` or `ralphy_device` in `crates/ralphy-daemon/assets/ui`.
- [x] C1.9: `changelog.d/1125.md` exists, the changelog step of the gate passes.

Red runs (one mutation each, whole daemon suite):
- login sets `cookie::COOKIE_NAME`: fails C1.1, and also C1.3 and C1.6 (they sign in).
- `routes.rs` device name `"ralphy_device"`: fails only C1.2.
- guard reads only the first pair of `Cookie`: fails only C1.3.
- guard also accepts any `ralphy_session_*` cookie: fails only C1.4.
- guard falls back to the bare name: fails only C1.5.
- logout clears the bare name: fails only C1.6.
- `for_daemon(None)` device name `ralphy_device_`: fails C1.7 and older device
  audit tests (any change of a bare name breaks them; no mutation isolates C1.7).

## Deviations from plan

- `crates/ralphy-daemon/src/auth/tests.rs` — test module of `auth.rs`: imports after
  the split, the new `cookie_names` field, the name argument of the session methods.
- `crates/ralphy-daemon/src/audit/tests.rs` — builds the audit layer with `AuditLayerState`.
- `crates/ralphy-daemon/src/tests/auth_cookie.rs` — `from_cookie_header` takes the name.
- `crates/ralphy-daemon/tests/mux/auth.rs` — `cookie_login` takes the name.
- `crates/ralphy-daemon/tests/command_http.rs` — `AuthState::boot` takes the daemon id.
- `crates/ralphy-daemon/tests/network_bind_gate.rs` — `AuthState::boot` takes the daemon id.
- `crates/ralphy-daemon/tests/require_token_loopback.rs` — `AuthState::boot` takes the daemon id.
- `crates/ralphy-daemon/tests/security_logins.rs` — `AuthState::boot` takes the daemon id.
- `serve.rs` grew from 447 to 454 lines: rustfmt wraps the `boot` call with five
  arguments. Still under the 500-line cap.

## Decisions

- `AuthState::fixed_for_daemon(policy, epoch, Option<&str>)`, a new public
  constructor, so a test can build a `Session` daemon with an id without the
  global store. Rejected: driving `boot` with `RALPHY_DAEMON_DIR`, which forces
  one test per file and one shared store for both daemons.
- The public functions `cookie::{set,clear}_cookie_value[_with]`,
  `from_cookie_header` and `SessionAuth::{cookie_valid,cookie_login,slide_cookie}`
  take the name as a new parameter, as the plan's `Files:` says. This changes
  their signatures; no caller outside `ralphy-daemon` uses them.

## Surprises / notes

- The old bare name never matches the new one by prefix: `named_value` needs `=`
  right after the name, so `ralphy_session_<id>=` does not match `ralphy_session`.
