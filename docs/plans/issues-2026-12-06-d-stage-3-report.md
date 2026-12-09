# Stage 3 — Resolve the login shell environment on Linux and macOS — Post-stage report

**Backlog items:** #1138
**Commit:** _filled by parent_ (NOT committed: STOP, see below)
**Plan:** issues-2026-12-06-d.md

## Files changed
- `crates/ralphy-daemon/src/shell_env.rs` (stays at this path, see Deviations): `#[cfg(unix)] mod unix;`,
  re-exports `login_shell_path`, `resolve_login_shell`, `LoginShell`; `RESOLVING_ENV` const;
  `Resolved { vars }`; `ResolveError { Timeout, NoShell, ShellFailed(String), NoMarkers }`.
- `crates/ralphy-daemon/src/shell_env/unix.rs` (new): `login_shell_path` ($SHELL, else `getpwuid_r`);
  `resolve_login_shell(&LoginShell)` runs `<shell> -l -i -c '<program> daemon shell-env'`, stdin null,
  stderr null, `RALPHY_RESOLVING_SHELL_ENV=1`, optional `HOME`; reader thread + `recv_timeout`;
  `kill_tree` at the timeout; nothing the shell prints is logged.
- `crates/ralphy-daemon/tests/shell_env_unix.rs` (new): C3.1–C3.4 tests + zsh/fish cases that skip when absent.

## Gate results
- WSL (before WSL broke): all 6 tests of `shell_env_unix` passed (C3.3 in 3.04 s with a 3 s timeout);
  `cargo clippy --locked -p ralphy-daemon --all-targets` clean.
- Red seen on a stub returning `NoMarkers`: the 4 bash tests failed.
- Windows `gate --fast`: every row ok except `fmt`, fixed by `cargo fmt --all` (check now passes);
  the gate was not rerun after the format fix.
- Windows `cargo nextest run --locked -p ralphy-daemon`: 1452 passed, 2 skipped.

## Acceptance criteria audit
- C3.1–C3.4: passed in my own WSL run; the verify script's run FAILED due to WSL breakage
  (`bash: /etc/profile: Input/output error`, `cargo: command not found`, segfaulting `grep`).
- C3.5: the claim holds (`#[cfg(unix)] mod unix;` in `shell_env.rs`), but the proof greps
  `shell_env/mod.rs`, which cannot exist (see Deviations).

## Deviations from plan
- `shell_env/mod.rs` is not possible: the workspace lint `clippy::mod_module_files` denies it
  ("`mod.rs` files are not allowed"). Stage 2 already used `shell_env.rs`. The C3.5 proof path
  and the plan's file lists for stages 3, 4, 5 need `shell_env.rs` instead.
- Decision: the shell starts in a new session (`setsid` in `pre_exec`), not only
  `own_process_group`. With only a process group, an interactive bash stops on `SIGTTOU` when the
  daemon has a terminal (measured in WSL, bash 5.1: every resolve ran into the timeout).
  `setsid` also makes the shell a group leader, so `kill_tree` still ends the group.
  Rejected: `own_process_group` alone. It cannot finish when a terminal is present.

## Surprises / notes
- The WSL distro Ubuntu-22.04 broke mid-stage. The parent must repair or restart WSL, then rerun
  the proofs: `python docs/plans/issues-2026-12-06-d-verify-stage-3.py C3.1 C3.2 C3.3 C3.4`.
- Commit body for the parent: `red: crates/ralphy-daemon/src/shell_env/unix.rs resolve_login_shell returns
  Err(NoMarkers) fails a_profile_export_reaches_the_resolved_env` (the stub run).
