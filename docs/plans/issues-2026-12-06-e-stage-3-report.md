# Stage 3 — A run refused with Authentication required stops as a login failure — Post-stage report

**Backlog items:** #1176
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-e.md

## Measure (step 1)
Environment: scratch cwd; USERPROFILE, HOME, APPDATA, LOCALAPPDATA pointed at an empty scratch dir.
Cursor Agent 2026.12.04-3564be9 (Windows), invoked through `%LOCALAPPDATA%\cursor-agent\cursor-agent.cmd`.

- `cursor-agent status --format json`: exit 0, stdout
  `{"status":"unauthenticated","isAuthenticated":false,"hasAccessToken":false,"hasRefreshToken":false,"message":"Not logged in"}`,
  stderr empty. Not authenticated, so `-p` was safe to run (no model request possible).
- `cursor-agent -p "say ok" --output-format stream-json`: **exit 1**, stdout empty (0 bytes), stderr:
  `Error: Authentication required. Please run 'agent login' first, or set CURSOR_API_KEY environment variable.\n`
  The text is byte-identical to the issue's text. This capture is the fixture.

## Files changed
- `crates/ralphy-agent-cursor/fixtures/auth-required.err` — new, the live stderr above.
- `crates/ralphy-agent-cursor/src/outcome/tests/auth_required.rs` — new: C3.1 and C3.2.
- `crates/ralphy-agent-cursor/src/outcome/tests.rs` — `mod auth_required;`.
- `changelog.d/1176.md` — `kind: fix`.
- No `.jsonl` fixture: the refused call writes no stream.

## Finding (step 2): no cause in code
Both new tests passed on first run. With exit 1 and the measured text, the current code already
stops both paths as a login failure: on the plan path, `model_refusal_stop` and the quota note stay
silent and `failed_run_stop` returns `RunStop::Auth` (bail with `CURSOR_AUTH_ERROR_MSG`); on the
execute path `run_exec_session` returns the same stop before classification. So step 3 had nothing
to fix: `outcome.rs`, `plan_auth.rs`, `lib.rs` and `verdict.rs` are unchanged (the measure shows no
exit 0, so the shared gate stays). The failure in #1176 was the login check (Stages 1 and 2), not the
run's classification; the new tests pin the measured shape so it stays a login failure.

## Red checks
- C3.1: `crates/ralphy-agent-cursor/src/model.rs` add `"Error: Authentication"` to `REFUSALS` fails
  only `a_plan_refused_for_authentication_is_a_login_failure` (88/89 others pass).
- C3.2: `crates/ralphy-adapter-support/src/verdict.rs` `RunFacts::from(&HeadlessRun)` reads
  `exited_cleanly` as `exit_code == Some(0) || exit_code == Some(1)` fails
  `an_execute_refused_for_authentication_is_a_login_failure` and also
  `scaffold::tests::exec_auth_bails_on_a_failed_run_else_ok`. No Cursor-only mutation exists for
  the execute path: its only Cursor input is `is_cursor_auth_error`, whose `auth.rs` test already
  holds the same sentence (`EXECUTION_PATH`). The new test adds the measured exit code and fixture.

## Gate results
See the parent's return message (gate --fast, nextest of ralphy-agent-cursor and ralphy-adapter-support).

## Acceptance criteria audit
- C3.1 pass, C3.2 pass, C3.3 pass (102/102), C3.4 pass.

## Deviations from plan
- Step 3 changed no code (no cause found). The execute red check is not unique to the new test (above).

## Surprises / notes
- `cursor-agent` is not on the Git Bash PATH as an exe; it is `cursor-agent.cmd` under
  `%LOCALAPPDATA%\cursor-agent`.

## Noticed, not touched
- none
