# Stage 1 — The Cursor login probe asks the server with cursor-agent models — Post-stage report

**Backlog items:** #1176
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-e.md

## Files changed
- `crates/ralphy-agent-cursor/src/auth.rs`: `CURSOR_LOGIN_NOT_ACCEPTED_MSG`, `enum CursorLogin`, `models_verdict`, `login_state`, `isolated_command` (shared cwd/env isolation for both calls), `MODELS_ARGS = ["models"]`, `probe_output`, `probe_cursor_login_state()`; `probe_cursor_login()` is now `state == LoggedIn`. Tests C1.1–C1.4, C1.6 inline (file 324 lines).
- `crates/ralphy-agent-cursor/src/lib.rs`: re-export of `probe_cursor_login_state`, `CursorLogin`, `CURSOR_LOGIN_NOT_ACCEPTED_MSG` (451 lines).
- `crates/ralphy-agent-cursor/fixtures/models-ok.txt`, `models-invalid-key.txt`: measured on 2026-12-06 with the local cursor-agent (listing exit 0; `CURSOR_API_KEY=bogus` warning exit 1).
- `crates/ralphy-cli/src/init/gate.rs`: `EnvFindings.cursor_not_accepted`; `findings_from` probes the Cursor state once; `notes` prints `note: <not-accepted text>`; `cursor_logged_in(CursorLogin)`.
- `crates/ralphy-cli/src/init/gate/tests.rs`: C1.5 test; two explicit `EnvFindings` gain the new field.

## Gate results
- `gate --fast`: passed (all rows ok). Crate suites: 948 passed. Verify script: 18/18.

## Acceptance criteria audit
- C1.1–C1.7 pass. Red seen for each by one mutation (see commit body).

## Deviations from plan
- `pins.rs` not changed: the helper takes `&TempDir` so the literal `current_dir(scratch.path())` pin still holds.
- The `models` call runs only when `status` says authenticated (no server call for a logged-out operator).

## Surprises / notes
- C1.1's mutation (header text) also fails `the_login_state_needs_both_checks`, which uses the same fixture; the named test is the one that states the claim.
- The stale-token text of `models` stays unmeasured; any text without the header is `NotAccepted`.
