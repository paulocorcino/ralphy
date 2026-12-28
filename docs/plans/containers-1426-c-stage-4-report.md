# Stage 4 — The ephemeral console and its cleanup in the daemon — Post-stage report

**Backlog items:** #1435
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** containers-1426-c.md

## Files changed

Two split commits come first and change no behavior: `custody.rs` by the start-up pass (`custody/orphans.rs`), and `manager.rs` by
the start of a session (`manager/spawn.rs`).

- `crates/ralphy-containers/src/shell.rs`: new. `ShellToken`, `ShellOffer`, the choice of shell and the argv.
- `crates/ralphy-containers/src/shell/cleanup.rs`: new. The script of the spike (D8) and `Engine::end_shell`.
- `crates/ralphy-containers/src/exec.rs`: new. One command that the engine runs in a container, to its end.
- `crates/ralphy-containers/src/program.rs`: new. The `docker`, `podman` and `wslc` programs of this machine.
- `crates/ralphy-containers/src/{answer,client,endpoint,kind,lib,search,search/late,tunnel}.rs`: an engine knows its program, and a
  ready engine answers `shell`.
- `crates/ralphy-containers/src/bin/engine_test_child.rs`, `engine_test_child/exec.rs`: the fake makes and runs an exec.
- `crates/ralphy-containers/tests/engine/{main,shell}.rs`: the choice of shell and the cleanup.
- `crates/ralphy-daemon/src/session/manager/ephemeral.rs`, `ephemeral/tests.rs`: new. The clock, the end, the stop, the sweep.
- `crates/ralphy-daemon/src/session/manager/custody/shells.rs`: new. The shells of the record.
- `crates/ralphy-daemon/src/session/manager/{custody,custody/orphans,custody/tests,attachment,pump,spawn}.rs`, `manager.rs`: the
  `shell` of an entry, the count of pages, and an end that tells the pages after the cleanup.
- `crates/ralphy-daemon/src/session/spec/console.rs`: `fixed_spec`, which the two other console specs use too.
- `crates/ralphy-daemon/src/session.rs`, `src/routes/api_sessions.rs`: `ephemeral`.
- `crates/ralphy-daemon/src/containers.rs`, `containers/shell.rs` (new), `containers/{engines,followed,operate}.rs`: the open, the
  cleanup, and the engines that answered.
- `crates/ralphy-daemon/src/routes/ws_session.rs`, `ws_session/{console_launch,upgrade}.rs`: `engine_shell` and its launch.
- `crates/ralphy-daemon/src/bin/session_test_child.rs`: the mode `container-client`.
- `crates/ralphy-daemon/tests/containers/{main,read,shell}.rs`, `ui-tests/fixtures/api-containers.json`.

## Gate results

The verify script runs once, after this commit; its stamp holds the result.

## Acceptance criteria audit

C4.1 to C4.8: met by the tests the plan names. Each new test was seen red under the mutation that the commit body names.

## Decisions

- **Podman gets `--remote --url <endpoint>`,** not `--url` alone. Measured on Podman 3.4.4: `podman --url … exec` reads the local
  storage and fails with exit code 125; with `--remote` it opens the shell. Newer clients accept the flag too, by their source.
- **A ready engine answers `shell`:** `{ "state": "ready" }` or `{ "state": "no-program", "program": "docker" }`. An engine that
  is not ready has no such field. A boolean was rejected: it cannot name the program that is missing.
- **The page is told of the end after the cleanup,** about 3.4 s after the client is gone. Before that, it could not read
  "The shell may still run in the container." The session leaves the list at once.
- **A shell of a dead daemon is cleaned up when a page first makes the daemon look for the engines,** not at the start: a daemon
  with no open view opens no engine connection. A shell whose cleanup fails stays in the record for the next start.
- **An entry of an earlier boot is dropped with its shell:** its processes ended with the system. Only Linux records a boot.
- **A container that is gone or stopped counts as cleaned up.** Podman 3.4.4 answers 500, and not 409, for an exec in a stopped
  container, so the state of the container decides and not the status.
- **The cleanup runs also while the view is off,** because Ralphy started the processes.
- **A stop of the daemon waits 5 s at most for the cleanups.** `ralphy daemon stop` waits 10 s in all. What is late stays in the
  record.
- **Refused:** a shell asked for with the daemon token, one that names another daemon (until phase D relays it), and one while the
  view is off, as the Engine verbs are.
- **A refused shell carries a failure of the wording catalog.** The `session-end` of a refused launch gains an optional `failure`
  `{ domain, code, details, text }` beside `reason` and `message`, as the reply of a verb has. The ratchet
  `failure_free_text_matches_the_baseline` refused the first form, which had free text only. The new code is
  `containers-no-program`; the others are those of the Engine verbs. The older refusals of a launch stay as they are.
- **The audit line is that of a console launch,** with the agent `console`. It has no `engine` and no `target`: the plan gives
  these to the operations only.

## Deviations from plan

- `crates/ralphy-daemon/src/routes.rs`: consequence. The engines are made before the session manager, which gets the cleanup.
- `crates/ralphy-daemon/src/serve.rs`: consequence. The stop ends the shells.
- `crates/ralphy-daemon/src/session/spec.rs`: consequence. The export of `fixed_spec`.
- `crates/ralphy-daemon/src/routes/ws_command.rs`: consequence. The export of `not_done_failure`.
- `crates/ralphy-daemon/src/routes/ws_command/engine_verbs.rs`: consequence. The words of a refusal are now a function that the
  open of a shell uses too.
- `crates/ralphy-daemon/src/routes/ws_session/refuse.rs`: the refusal with a failure, asked for by the ratchet (see Decisions).
- `crates/ralphy-daemon/src/routes/ws_session/start_record.rs`: consequence. The new refusal has a message there too.
- `crates/ralphy-daemon/src/wording.rs`: the code `containers-no-program`, for the same reason.
- `assets/wording/daemon.json`: the words of that code.
- `crates/ralphy-daemon/src/attention/tests.rs`: consequence. The new field of `SessionInfo`.
- `crates/ralphy-daemon/src/process_registry/observers/survey.rs`: consequence. The same field, in its tests.
- `crates/ralphy-daemon/src/routes/api_consoles.rs`: consequence. The same field.
- `crates/ralphy-daemon/src/session/tests.rs`: consequence. The same field.
- `crates/ralphy-daemon/src/mux/socket/tests.rs`: consequence. `SessionHost` has the engines.
- `crates/ralphy-daemon/src/mux/socket/read/tests.rs`: consequence. The same field.
- `crates/ralphy-daemon/src/routes/ws_session/always_on.rs`: consequence. The same field, in its tests, and the new refusal.
- `crates/ralphy-daemon/src/tests/peer_session_query.rs`: consequence. The new field of `SessionQuery`.
- Issue #1435 says that the cleanup runs as user 0. It runs as the shell's own user, as the ruling of phase A and D15 say.

## Surprises / notes

- Checked by hand on Podman 3.4.4, in a store of its own that was removed after: an exec of a missing `bash` answers 101 and ends
  with exit code 127, so the exit code decides the shell; and the two forms of the command line above.
- Not checked on a real engine: the whole path of this stage, the cleanup included. The end-to-end check of the phase does it.
- For Stage 5: `wb-containers-wire.d.ts` does not have `shell` yet, nor the session types `ephemeral`. A shell is listed with the
  agent `shell`, the kind `console`, the repo `~` and the container's name. After a close or an `exit`, the end comes about 3.4 s
  later.
- With the daemon tests, the fake is an engine of WSL containers, so they run the `wslc` form. The `docker` and `podman` forms are
  tested in the crate.
- A limit of the script of D8, which is copied as it was measured: in an image with `sh` and no `grep`, it finds no process and
  prints `left 0`, so the shell stays and nobody is told. A builtin of the shell instead of `grep` needs a new measurement.
