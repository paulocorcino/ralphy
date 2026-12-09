# Stage 1 — One function composes the environment of every child the daemon spawns — Post-stage report

**Backlog items:** #1138
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-d.md

## Files changed
- crates/ralphy-daemon/src/child_env.rs: `ChildKind { Terminal, Pipe }`, `ChildEnv { removals, sets }`, `compose(kind, shell, extra)`; `COLOUR_SUPPRESSORS`, `INHERITED_SESSION_MARKERS`, `TERMINAL_ENV` moved here (now `pub`); new `RESOLVING_SHELL_ENV` const and private `SHELL_ONLY_NAMES`; inline tests moved to child_env/tests.rs.
- crates/ralphy-daemon/src/child_env/tests.rs: new; C1.1-C1.3 plus the moved `boot_secrets_are_taken_and_removed`.
- crates/ralphy-daemon/src/session.rs: `pty_command` applies `compose(Terminal, &[], &spec.env)`; PATH widening unchanged and still last.
- crates/ralphy-daemon/src/dispatch/spawn.rs: `ProcessSpawner::start` applies `compose(Pipe, &[], &[])` in place of `remove_secrets`.

## Gate results
- gate --fast: pass (exit 0). First run failed fmt + editorconfig (CRLF from a Python write); fixed.
- cargo nextest run -p ralphy-daemon: 1452 passed, 2 skipped.
- verify script: 13/13 passed.

## Acceptance criteria audit
- C1.1-C1.5: pass. Red alone: M1 (shell entries not filtered by removals) fails only C1.1; M2 (shell-only names not filtered) fails only C1.2; M3 (Pipe also removes COLOUR_SUPPRESSORS) fails only C1.3.

## Deviations from plan
None. Names are compared without case on Windows (`same_name`), with case elsewhere.

## Surprises / notes
- `remove_secrets` stays: autostart/executor.rs, peer/environment.rs, peer/nudge.rs, peer/tunnel.rs still use it (not in the decision-6 spawn sites).
- `RESOLVING_SHELL_ENV` const lives in child_env.rs; stage 2 can reuse it.
