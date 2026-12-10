# Stage 3 - Codex, OpenCode and Copilot each get their prevention - Post-stage report

**Backlog items:** #1186
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w2.md

## Files changed
- `crates/ralphy-proc-util/src/hook_form/codex.rs`: new `codex_guarded_hook_args` and
  `codex_guard_command`; the guard is first in the one `hooks.PreToolUse` value, the status
  hook follows. `codex_hook_args` keeps its signature and calls it with status on, so the
  daemon's console hooks are unchanged.
- `crates/ralphy-proc-util/src/hook_form.rs`: re-exports, and the comment states the measured
  fact (exit 2 is Failed on codex-cli 0.173.0; only the JSON block line stops a call).
- `crates/ralphy-agent-codex/src/command.rs`: the guard is always given; the status hooks and the
  trust flag only when the project has no Codex hooks of its own.
- `crates/ralphy-agent-codex/src/command/tests.rs`: C3.1, C3.2; two existing tests follow the
  new argv.
- `crates/ralphy-agent-opencode/src/command.rs`: `DENIED_WORKTREE_COMMANDS`, the 7 deny patterns.
- `crates/ralphy-agent-opencode/src/command/tests.rs`: `mod worktree;`; `glob` now also reads `?`
  (the pattern `git worktree add ?:*` needs it) and is shorter.
- `crates/ralphy-agent-opencode/src/command/tests/worktree.rs`: C3.3.
- `crates/ralphy-agent-copilot/src/command.rs`: the inline tests moved out (own commit).
- `crates/ralphy-agent-copilot/src/command/tests.rs`: the moved tests and C3.4.
- `changelog.d/1186.md`: the fragment.

## Gate results
See the verify script stamp.

## Acceptance criteria audit
C3.1 to C3.5: see the return to the parent.

## Deviations from plan
No new ignored live test: `ignored_tests_do_not_grow` (baseline 14) fails on a 15th, and a count only
goes down. The existing ignored test `debug_config_of_2x_shows_the_deny_map` (in `tests.rs`) now
also asserts the 7 worktree patterns, so the live check exists with no new ignored test.

## Surprises / notes
- Without the trust flag Codex runs no hook at all (`CODEX_HOOK_TRUST_FLAG` doc). With the
  project's own hooks the guard `-c` is on the command line as the brief asks, but the flag stays
  off (it would run the project's hooks with no prompt), so the guard may not run in that case.
  Not measured live. Noticed, not touched.
- The daemon's console hooks for Codex still give no guard.
