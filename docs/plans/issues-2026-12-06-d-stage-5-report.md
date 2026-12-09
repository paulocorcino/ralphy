# Stage 5 — The daemon keeps the shell environment fresh and every spawn uses it — Post-stage report

**Backlog items:** #1138
**Commit:** _filled by parent_
**Plan:** issues-2026-12-06-d.md

## Files changed
- `crates/ralphy-daemon/src/shell_env/cache.rs` (new): process-wide cache (`OnceLock` + `Mutex` + `Condvar` on Unix): `start_background`, `current`, `status`, `ShellEnvState`/`ShellEnvStatus`/`ShellVars`; Unix re-resolves when a profile file's (mtime, size) changed, a spawn waits up to 10 s for a resolve another thread runs; one warning per failure reason (`timeout`/`no_shell`/`shell_failed`/`no_markers`/`registry`); Windows reads the registry on each call; `#[doc(hidden)] use_registry_keys` for the scratch-key test.
- `crates/ralphy-daemon/src/shell_env.rs`: `mod cache;` and re-exports.
- `crates/ralphy-daemon/src/serve.rs`: `drop(tokio::task::spawn_blocking(crate::shell_env::start_background))` before `spawn_peer_tasks`.
- `crates/ralphy-daemon/src/session.rs` (`pty_command`): passes `shell_env::current()` to `compose`; PATH base = spec PATH, else shell PATH, else daemon PATH.
- `crates/ralphy-daemon/src/dispatch/spawn.rs` (`ProcessSpawner::start`): passes `shell_env::current()` to `compose`; `RALPHY_DAEMON_ID` now goes as compose `extra`, so a profile export cannot override it.
- `crates/ralphy-daemon/tests/shell_env_unix.rs`: C5.1–C5.4, C5.6 tests.
- `crates/ralphy-daemon/tests/shell_env_spawn.rs` (new, cfg(windows)): C5.5.

## Decisions
- Async callers: `Session::spawn` (via `spawn_attached_as` in console/agent/peer launch) and `ProcessSpawner` (ws_command, host verbs, api_read rekey) are called on tokio workers. `current()` does not move them; the possibly blocking part (a resolve after a profile edit, or the wait for one in flight) runs through `tokio::task::block_in_place` on a multi-thread runtime, so the worker hands its other tasks off; on a current-thread runtime or no runtime it runs inline. Rejected: wrapping each call site in `spawn_blocking` — touches route files outside the stage.
- The cache is off (`NotUsed`, empty vars) until `start_background` runs, so tests and library callers keep the old behavior and never run the operator's shell. `start_background` does nothing when `RALPHY_RESOLVING_SHELL_ENV` is set (a process inside a resolve, e.g. a test binary run as the program), which prevents recursion.
- A failed resolve still records the profile stamps, so a hanging profile costs one timeout, not one per spawn.

## Gate results
- WSL clippy `-p ralphy-daemon --all-targets`: clean.
- Windows `cargo nextest run --locked -p ralphy-daemon`: 1459 passed, 2 skipped, exit 0.
- `gate --fast` (final code): exit 0, every row ok (nextest/doctest skipped by --fast). A first run failed on `eprintln!` in the C5.5 test drop (clippy print_stderr); fixed.

## Acceptance criteria audit
- C5.1–C5.7: all PASS via the verify script (WSL for the Unix ones). C5.2 failed once with the first resolve timing out at 10 s while the Windows gate build loaded the machine; it passed alone on rerun with no code change to the logic.
- Red alone: all six tests seen failing under one mutation each (listed in the commit body).

## Deviations from plan
- C5.2: a `ralphy` (pipe) child keeps a profile's `CLAUDECODE` per ADR decision 6 (a Pipe child loses only the secrets); the test asserts the secret absent in both children and `CLAUDECODE` absent in the PTY child only.
- Tests written right after cache.rs rather than strictly before; each was seen red by mutation.

## Surprises / notes
- Windows: `shell_env::current()` after start puts the registry `Path` over the daemon's PATH for every child (decision 7) — Stage 6/E2E should watch PATH-dependent behavior.
