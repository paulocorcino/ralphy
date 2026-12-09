Final verdict: pass-with-fixes

(reviewer's original first line follows)
pass-with-notes

# Reviewer gate 001: issues-2026-12-06-e (#1176, the Cursor login)

Diff range `main..HEAD` (07335356, ab8d36a5, e07385d9), worktree `.claude/worktrees/issues-2026-12-06-e`, reviewer: deep.

## Reviewer verdict

**Verdict: pass-with-notes.** Every check C1.1 to C3.4 ran green at HEAD e07385d9. I ran each one with its verify script, with CARGO_TARGET_DIR unset. Fault injection: 3 of 5 mutants were killed. The 2 survivors are in probe glue that spawns a process, and no unit test reaches that glue (findings F1 and F2). No finding is a correctness defect in the behavior the plan specifies.

### Check table

| Check | Proof run | Settling assertion | Result |
|---|---|---|---|
| C1.1 | verify-stage-1.py C1.1 | crates/ralphy-agent-cursor/src/auth.rs:181 `assert!(models_verdict(MODELS_OK))` | ok |
| C1.2 | verify-stage-1.py C1.2 | auth.rs:193 `assert!(!models_verdict(text))` (invalid key, both auth texts, empty, garbage); auth.rs:196 (auth error wins over the header) | ok |
| C1.3 | verify-stage-1.py C1.3 | auth.rs:201-207 `assert_eq!(login_state(..), LoggedIn / NotAccepted / LoggedOut)` | ok |
| C1.4 | verify-stage-1.py C1.4 | auth.rs:212 `assert_ne!(login_state(true, None), CursorLogin::LoggedIn)` (tests the pure function; the timeout mapping in `probe_output` is not reached by a test) | ok |
| C1.5 | verify-stage-1.py C1.5 | crates/ralphy-cli/src/init/gate/tests.rs:238-240 `report.contains("no longer accepted")`, `contains("`agent login`")` | ok |
| C1.6 | verify-stage-1.py C1.6 | auth.rs:220 `assert_eq!(args, ["models"])` | ok |
| C1.7 | verify-stage-1.py C1.7 | crates/ralphy-agent-cursor/src/outcome/tests/pins.rs:46 `every_spawn_site_in_the_crate_is_gated_or_neutralized` | ok |
| C2.1 | verify-stage-2.py C2.1 | crates/ralphy-cli/src/doctor/tests_cursor.rs:21-24 `!line.ok`, `!line.required`, `fix == Some("agent login")`, text contains "no longer accepted" | ok |
| C2.2 | verify-stage-2.py C2.2 | tests_cursor.rs:39-41 `line.ok`, `fix == None` | ok |
| C3.1 | verify-stage-3.py C3.1 | crates/ralphy-agent-cursor/src/outcome/tests/auth_required.rs:36-45 `model_refusal_stop(..).is_none()`, `failed_run_stop(..) == Some(RunStop::Auth)` | ok (see F3) |
| C3.2 | verify-stage-3.py C3.2 | auth_required.rs:53-56 `failed_run_stop(..) == Some(RunStop::Auth)` | ok |
| C3.3 | verify-stage-3.py C3.3 | ralphy-adapter-support suite | ok |
| C3.4 | verify-stage-3.py C3.4 | `xtask changelog --check` | ok |

### Fault injection (scratch worktree at e07385d9, now removed)

| Mutant | Proof | Result |
|---|---|---|
| M1 auth.rs `login_state`: the NotAccepted arm returns LoggedOut | the_login_state_needs_both_checks | killed |
| M2 gate.rs:165 `cursor_not_accepted = state == LoggedOut` | ralphy-cli `test(cursor)` | **survived** (F1) |
| M3 doctor.rs `ok = login != NotAccepted` | doctor_warns_on_a_logged_out_cursor | killed |
| M4 auth.rs `has_header || !auth_error` | models_auth_errors_read_as_not_accepted | killed |
| M5 auth.rs:159 `probe_cursor_login` is `!= LoggedOut` (a NotAccepted login passes the resume gate) | whole ralphy-agent-cursor suite | **survived** (F2) |

### Lens: the questions the parent asked

- **Model request:** no. The only arguments are `models` (pinned at auth.rs:220). `models` runs only after `status` passes. Neither call sends a prompt.
- **Environment and secrets:** the probe does not leak anything new. It inherits the operator's environment, the same as the `status` call already did. `CURSOR_API_KEY`, if set, goes to the vendor's own CLI, which is the intended path. The output of `models` is only parsed and is never logged. The scratch cwd, `CURSOR_CONFIG_DIR` and the debug-log switch apply to both calls (C1.7). ADR-0072 adds no new flag or variable here.
- **Hang:** each call has a 30 s timeout through `run_headless`. The two calls run one after the other, so the worst case is 60 s. In the doctor this runs in its own thread in the parallel scope. A timeout is never LoggedIn.
- **Network failure:** when the network is down, `models` prints no `Available models` header, so the result is `NotAccepted`. The operator is then told "the stored login is no longer accepted; run `agent login`", which is wrong in that case (F4). This is acceptable for now. In the doctor it is a warning (`required: false`), and in init it is a note. The plan chose a positive verdict on purpose, because the text for a revoked token was never measured. Running `agent login` while offline does no harm.

### Parent rulings

1. `cursor_login: None` in doctor/tests.rs: **upheld.** Without it the code does not compile once the new field exists. The line adds nothing else, and the file stays under the size limit.
2. Stage 3 changed no production code: **upheld.** The measurement (exit 1, the stderr text) shows that the current code already classifies the refusal as `RunStop::Auth`. The execute test's red mutation is shared with an existing test. That is disclosed and acceptable, because the test adds the measured fixture and exit code. Note F3, though.

### Changelog

`changelog.d/1176.md`: `kind: fix` with one sentence: "Ralphy no longer reports a Cursor login as valid when Cursor refuses it." The kind is right, because a shipped behavior was wrong. The sentence names the capability. It does not mention the new doctor line, but one sentence per fragment is allowed. It passes `changelog --check`.

### Findings

- **F1** `crates/ralphy-cli/src/init/gate.rs:160-166` (with `init/run/stages.rs:49`), severity: should-fix (perf, and the same fact computed twice). `ralphy init` already calls `doctor::probe()`, which now fills `machine.cursor_login`. Then `findings_from` runs `probe_cursor_login_state()` again. That is two more processes and two more server calls, and up to 60 s more in the worst case. The fix is to read `machine.cursor_login` instead (`None` means not present). This also gives the mapping a unit test, so M2 would be killed. The fix is mechanical and inside the plan's file list (gate.rs).
- **F2** `crates/ralphy-agent-cursor/src/auth.rs:159`, severity: nice-to-have (coverage). No test pins that `probe_cursor_login()` returns true only for `LoggedIn` (M5 survived). This bool is the plan-resume gate. A one-line extraction into a pure function, or a test of the comparison, would close it.
- **F3** `crates/ralphy-agent-cursor/src/outcome/tests/auth_required.rs:32-48`, severity: note. The C3.1 test checks the building blocks of the plan ladder one by one, not the order of the ladder in lib.rs. A reorder in lib.rs would not be caught. This is acceptable because Stage 3 changed no production code.
- **F4** `crates/ralphy-agent-cursor/src/auth.rs:80-85`, severity: note. A network failure or a server outage during `models` reads as `NotAccepted`, so the text says "no longer accepted" when the real cause is that the server could not be reached. The plan chose this by design. A later change could add a fourth state, "server not reached", once the vendor's offline text has been measured.

## Arbiter classification
| file:line | sev | class | defect? | mechanical+in-scope? | reason |
|---|---|---|---|---|---|
| ralphy-cli/src/init/gate.rs:160-166 | should-fix | must-fix | yes | yes | init probed the Cursor login twice (2 extra processes, up to 60 s) |
| ralphy-agent-cursor/src/auth.rs:159 | nice-to-have | nice-to-have | no | - | test gap on probe_cursor_login() == LoggedIn only |
| outcome/tests/auth_required.rs:32-48 | note | nice-to-have | no | - | order of the plan path in lib.rs not pinned |
| ralphy-agent-cursor/src/auth.rs:80-85 | note | nice-to-have | no | - | offline reads as not accepted; warning only, strict rule chosen by the plan |

## Fixes applied
F1, commit c0228c7d (fix round, sonnet): findings_from reads machine.cursor_login from the one doctor probe; pure cursor_not_accepted() pinned by two new tests (red: comparison NotAccepted -> LoggedOut fails both). Parent re-ran verify stage 1 18/18, stage 2 7/7, stage 3 12/12.

## Resolved by the parent
Re-review not required: no stage of this plan is critical and the fix stayed inside gate.rs and gate/tests.rs.

## Pending
None. Manual, for Paulo: with a stale Cursor login, `ralphy doctor` and `ralphy init` advise `agent login`.

