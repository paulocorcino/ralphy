# Stage 4 — Each console starts inside its container and ends with it — Post-stage report

**Backlog items:** ADR-0088 D2, D3, D5, D9
**Commit:** _filled by parent_
**Plan:** idle-consoles-789-a.md

## Files changed

- `crates/ralphy-pty/src/lib.rs` — `PtySession::spawn_through(cmd, launcher, launcher_args)`:
  the batch refusal reads the program and arguments of `cmd`; the PTY starts the launcher, its
  arguments, `--`, then the command (`command_builder`). `spawn` and `spawn_through` share
  `spawn_with`. Test `a_wrapped_batch_command_is_refused_on_its_inner_line`.
- `crates/ralphy-pty/src/batch.rs` — split commit `d1ec2910a` (attempt 1); unchanged here.
- `crates/ralphy-cli/src/console_launcher.rs` (new) — `ralphy console-launcher [--wait-event
  <name>] [--cgroup <dir>] -- <program> <args>`. Order: `ignore_ctrl_c` (Windows), enter the
  cgroup leaf with its own pid, `wait_ready(name, 10 s)`; any error prints one line and exits 125.
  Then Unix `exec`s the command; Windows resolves a bare name with `find_program` (PATHEXT),
  starts it, waits, and exits with its 32-bit code (`std::process::exit`, one `#[expect]`).
  Exit 127 when the command cannot start.
- `crates/ralphy-cli/src/cli.rs` — hidden `ConsoleLauncher` variant with no `///` summary;
  the footer of hidden commands now lists only the hidden commands that have a summary.
- `crates/ralphy-cli/src/main.rs` — `mod console_launcher`, the dispatch arm, and
  `reads_the_console_mark` keeps `RALPHY_GUARD_CONSOLE` for the launcher, so the agent still
  gets the mark the daemon set.
- `crates/ralphy-cli/src/daemon.rs` — `ralphy daemon` calls
  `ralphy_daemon::run_hosting_consoles(config, current_exe())`.
- `crates/ralphy-cli/src/bin/console_tree_test_child.rs` (new) — prints `pid=` for itself and a
  grandchild, `console=<RALPHY_CONSOLE_ID>`, `ready`; first Ctrl+C prints `got ctrl-c` and it
  lives on (`stop_signal`); modes `mark <file>`, `procs <file>`, `sleep`.
- `crates/ralphy-cli/tests/console_container.rs` (new) — C4.1–C4.5 (Windows) through
  `ralphy_daemon::session::Session::spawn_in` with `CARGO_BIN_EXE_ralphy` as the launcher; C4.7 on
  every platform, against a temporary directory as the leaf.
- `crates/ralphy-daemon/src/session/containers.rs` (new) — `Containers::detect(launcher)`:
  `job` (a `JobPort`) on Windows; on Linux `cgroup` when `/proc/self/cgroup` names a unit and the
  prepare steps apply, else `process-group` with `become_subreaper` and one log line with the
  reason; `process-group` on macOS. `Launch` runs one launch: make the container, spawn
  (through the launcher for job and cgroup), `enter(pid)`. On Windows `enter` assigns, then sets
  the event; the `ReadyEvent` lives in `Contained` for the life of the session.
  `failing_assignments()` is the test switch for C4.3 (see Decisions).
- `crates/ralphy-daemon/src/session.rs` — `Session::spawn_in(spec, id, containers)` sets
  `RALPHY_CONSOLE_ID` and, with containers, ends the first process through its PTY handle
  (`pty.kill()`) when `enter` fails. `Session::spawn(spec)` keeps its signature and behaviour.
  `close` ends the container (`end_tree`); `kill_tree_by_pid` only for a session with none.
  `pub const CONSOLE_ID_ENV`, `pub use containers::Containers`.
- `crates/ralphy-daemon/src/session/manager.rs` — `containers` field, `with_launcher(path)`,
  `spawn_attached_as` calls `Session::spawn_in`. Every console gets `RALPHY_CONSOLE_ID`.
- `crates/ralphy-daemon/src/routes.rs` — `type Wiring = (shutdown, dependencies,
  Option<PathBuf>)`; `build_router` takes it; `router_hosting_consoles` for `serve`;
  `session_manager()` helper (build_router was at the 100-line clippy limit).
- `crates/ralphy-daemon/src/serve.rs` — `serve(.., console_launcher)` passes it to
  `router_hosting_consoles` (one `#[expect(clippy::too_many_arguments)]`: 6 > threshold 5).
- `crates/ralphy-daemon/src/lib.rs` — `run(config)` is unchanged and starts consoles in no
  container; new `run_hosting_consoles(config, launcher)`.
- `crates/ralphy-daemon/src/autostart.rs`, `autostart/tests.rs` — `Delegate=yes` in
  `[Service]`; test `systemd_unit_delegates_its_cgroup`.

## Gate results

- `cargo fmt --all --check`: pass.
- `cargo clippy --locked -p ralphy-pty -p ralphy-cli -p ralphy-daemon --all-targets
  --all-features -- -D warnings`: pass (Windows).
- `cargo run -q -p xtask -- oversized --check`: pass.
- `cargo run -q -p xtask -- complexity --check --base main`: pass (`spawn_with` 7).
- Linux type check: NOT run. `cargo clippy --target x86_64-unknown-linux-gnu -p ralphy-daemon`
  stops at `ring`'s build script (no `x86_64-linux-gnu-gcc` on this machine). The Linux arms of
  `containers.rs` and the Unix `start` of the launcher were reviewed by hand only; they need the
  release workflow run before the tag.

## Acceptance criteria audit

Each proof ran and passed in nextest on Windows; each was seen red alone under one mutation:

- C4.1 `closing_a_console_ends_its_whole_tree` — red: `session.rs` `end_tree` ignores the
  container.
- C4.2 `the_launcher_waits_for_the_assignment` — red: `console_launcher.rs` skips
  `wait_for_job`.
- C4.3 `a_failed_assignment_starts_nothing` — red: `containers.rs` ignores the refusal switch.
- C4.4 `ctrl_c_reaches_the_agent_and_the_console_lives` — red: `console_launcher.rs`
  `keep_alive_on_ctrl_c` does nothing.
- C4.5 `a_console_child_sees_its_console_id` — red: `session.rs` sets `RALPHY_CONSOLE_ID=0`.
- C4.6 `a_wrapped_batch_command_is_refused_on_its_inner_line` — red: `lib.rs` refusal reads the
  launcher's program.
- C4.7 `the_launcher_enters_its_cgroup_leaf` — red: `console_launcher.rs` enters with pid 0.
- C4.8 `systemd_unit_delegates_its_cgroup` — red: `autostart.rs` without `Delegate=yes`.
- C4.9 `batch_refusal_table` — passes in `batch.rs`; `PtyCommand`, `PtySession` keep their paths.
- C4.10 oversized — pass.

## Deviations from plan

- **`PtySession::spawn_through(cmd, launcher, args)`, not `PtyCommand::through`.** A new field
  on `PtyCommand` fails clippy's `missing_fields_in_debug` on the manual `Debug` in
  `ralphy-pty/src/debug.rs`, which is not in the file list. Same behaviour, one function.
- **`ralphy_daemon::run_hosting_consoles(config, launcher)`, not `DaemonConfig::console_launcher`.**
  `crates/ralphy-daemon/tests/boot_secrets.rs` and `tests/serve_pidfile.rs` build
  `DaemonConfig` field by field; a new field breaks them, and they are not in the file list.
- **`RALPHY_CONSOLE_ID` is set in `Session::spawn_in`, not in the manager's spec.** The
  manager calls `spawn_in` for every console, so every console gets it; the integration test
  reaches the same code (the CLI crate cannot run `SessionManager`: its pump needs a tokio
  runtime, and `ralphy-cli` pins that it has no tokio dependency).
- **The C4.3 switch is `#[cfg(debug_assertions)]`, not `#[cfg(test)]`.** The proof is a
  `ralphy-cli` integration test, and `cfg(test)` of `ralphy-daemon` is off when another crate
  builds it. `Containers::failing_assignments()` is `#[doc(hidden)]` and does not exist in a
  release build.
- **`--cgroup` is accepted on every platform** (it is a file write), so C4.7 runs on Windows,
  where the verify script runs it. The daemon passes it only on Linux in `cgroup` mode.

## Decisions

- The ready event name: `ralphy-console-ready-<daemon pid>-<console id>`. Rejected: a name
  without the pid — two daemons (or two test processes) would share one.
- When `Containers::detect` fails (Windows: the completion port cannot be made), the error is
  logged and consoles start in no container, as before this stage. Rejected: refusing every
  console — one failed port would make the ADE unusable.

## Surprises / notes

- **Inherited "ignore Ctrl+C" flag.** Under nextest the test process carries the
  `SetConsoleCtrlHandler(NULL, TRUE)` flag (a new process group), and every child inherits it:
  with it, no Ctrl+C handler of the agent ran, with or without the launcher. The C4.4 test clears
  it in the test process first. A daemon started in a new process group (a detached start)
  would give the same flag to every console's agent; the launcher could clear it
  (`SetConsoleCtrlHandler(NULL, FALSE)`) before it starts the agent — that call would live in
  `ralphy-proc-util`. Not done here.
- The launcher adds a process per console on Windows only; Linux `cgroup` mode `exec`s.

## Noticed, not touched

- `crates/ralphy-proc-util/src/container/cgroup.rs` `Leaf::remove` is never called: a closed
  console leaves an empty `console-<id>` directory in `cgroup` mode until the unit stops. The
  registry stage (empty event) is the place to remove it.
