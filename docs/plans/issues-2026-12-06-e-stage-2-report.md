# Stage 2 — The doctor reports the Cursor login — Post-stage report

**Backlog items:** #1176
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-e.md

## Files changed
- crates/ralphy-cli/src/doctor.rs: `MachineFacts.cursor_login`, `cursor_login_line` (name "cursor login", Tool::SignIn, required false, fix `agent login`), `mod tests_cursor`.
- crates/ralphy-cli/src/doctor/probe.rs: parallel probe of `probe_cursor_login_state` when `cursor-agent` is found.
- crates/ralphy-cli/src/doctor/tests_cursor.rs: new; C2.1, C2.2, logged-out and absent cases.
- crates/ralphy-cli/src/doctor/tests.rs: one line, `cursor_login: None` in `all_found` (the struct literal needs every field).

## Gate results
build ok; gate --fast rows ok (editorconfig fixed after CRLF from my edit, rerun ok); nextest -p ralphy-cli 865 passed.

## Acceptance criteria audit
- C2.1, C2.2 pass (named tests ran).
- red: doctor.rs cursor_login_line fix None fails doctor_warns_on_a_cursor_login_not_accepted.

## Deviations from plan
tests.rs touched by one line (compile need), outside the declared list.

## Surprises / notes
Line sits in doctor.rs, not sign_in.rs (not in the file list).
