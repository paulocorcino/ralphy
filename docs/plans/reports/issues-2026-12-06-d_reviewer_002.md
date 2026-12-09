Final verdict: pass-with-notes

Plan: docs/plans/issues-2026-12-06-d.md (issue #1138). Tree: .claude/worktrees/issues-2026-12-06-d, branch feat/1138-shell-env. Fix commit 7d30de85, reviewed against the first review (reviewer_001, F1-F7). Reviewer: deep, second round. WSL was down: the Unix code was judged by reading it only.

## Reviewer verdict

**pass-with-notes.** F1, F2, F3, F4 and F6 are closed. F5 and F7 stay open as low or note findings, as the parent decided. The fix changes nothing outside the findings. The notes below (N1-N4) do not block the merge.

### Findings closed

- **F1, closed.** crates/ralphy-daemon/src/shell_env/windows.rs:51-80. `read_registry_env` removes the 12 logon-session names after the merge, and the name comparison ignores case. I read the keys on this host with `reg query` (read-only):
  - `HKLM\...\Session Manager\Environment` holds `USERNAME=SYSTEM`, which is now removed. It also holds `ComSpec`, `NUMBER_OF_PROCESSORS`, `OS`, `Path`, `PATHEXT`, `PROCESSOR_*`, `PSModulePath`, `TEMP`/`TMP=%SystemRoot%\TEMP`, `windir`, `DriverData`, `POWERSHELL_DISTRIBUTION_CHANNEL`, and SDK variables. All of these are machine-wide values, and Explorer gives the same values.
  - `HKCU\Environment` holds `TEMP`/`TMP=%USERPROFILE%\...`, which override the machine values, as Explorer does. It also holds `Path`, `OneDrive` and tool variables. All of these are correct for this user.
  - The per-session values are in `HKCU\Volatile Environment`: `USERNAME`, `USERDOMAIN`, `USERPROFILE`, `HOMEDRIVE`, `HOMEPATH`, `LOGONSERVER`, `APPDATA`, `LOCALAPPDATA` and `USERDOMAIN_ROAMINGPROFILE`. Its subkey `\1` holds `SESSIONNAME` and `CLIENTNAME`. The code does not read this key. Every one of these names is in `LOGON_SESSION_NAMES` or is never read. No other name in the two keys would be wrong in a child.
  - `compose` adds the registry values over the daemon's own environment and does not clear it. So the names that are not in the registry (`SystemRoot`, `ProgramFiles`, `ProgramData`, `PUBLIC`, and so on) keep the daemon's values.
- **F2, closed.** crates/ralphy-daemon/src/shell_env/unix.rs:59-103. Both the read and the wait now use one deadline. Past the deadline, `kill_tree` sends SIGKILL to the group and reaps the shell with `child.wait()` (ralphy-proc-util lib.rs:123-133). `try_wait` reaps a shell that exits by itself, and the error arm goes through `fail`, which also kills and reaps. The wait cannot block past the deadline. The wait runs only after the output has closed, so the reader thread has already ended, except in the F7 case. The loop polls every 20 ms, at most until the timeout, and only while the shell stays alive after its output closes. That costs almost nothing. One cost: a normal shell that exits just after EOF can add up to 20 ms to the resolve.
- **F2 test.** `a_shell_that_closes_its_output_and_stays_costs_one_timeout` (tests/shell_env_unix.rs:118-135). `.profile` sources `.bashrc`, and the shell is interactive, so the shell runs `exec >&-; sleep 999`. The reader gets EOF with no bytes. Against a bare `child.wait()`, the call blocks for about 999 s, so the elapsed assertion (under 5 s) fails. nextest's `terminate-after` (3 x 120 s) ends the test sooner, and that is also a failure. The result also does not match `Err(Timeout)`. So the test is red against the old code. This could not be observed while WSL was down; CI's Linux job runs the test.
- **F3, closed.** cache.rs:99-115. `added_names` lists a name when the daemon has no value for it or has a different value. On Windows, `std::env::var_os` ignores the case of the name, so `Path` and `PATH` are compared correctly. A changed `Path` is listed, which is correct.
- **F4, closed.** unix.rs:113. `remove_secrets` is called before `HOME`/`RESOLVING_ENV`, and none of those names is a secret, so the order is safe.
- **F6, closed.** api_shell_env/tests.rs:59-71. The test serves the `resolved` state and checks the whole JSON reply. The refactor of `reply(status)` does not change the route.

### Notes (non-blocking)

- **N1 — crates/ralphy-daemon/src/shell_env/windows/tests.rs:127-145 — low.** Mutant M1 survives: a name comparison that keeps case (`*n == name`). The merge keeps the system key's spelling, `USERNAME`, so the test's lowercase user `username` never reaches the filter in lower case. A name set only in `HKCU\Environment` with another spelling (`Username`) would get past a case-sensitive filter, and no test catches that. Fix: in the test, put the lowercase name only in the user key.
- **N2 — windows.rs:52-65 — low.** Mutant M2 survives: removing `APPDATA` from the list. The list is not pinned name by name. A table test over all 12 names, or a test with `APPDATA`/`USERPROFILE` in HKCU, would pin it. This host's keys do not hold those names, so the risk is low today.
- **N3 — unix.rs:83-84 — note.** A shell that printed a complete, valid environment and then stays alive with its output closed is reported as `Timeout`, and the parsed bytes are dropped. Bytes that parse could be kept after the shell is killed. The decision "a profile that hangs costs one timeout" still holds, so this is a design choice.
- **N4 — F5 and F7 unchanged.** No test runs the multi-thread `block_in_place` arm. The reader thread can leak when a profile process leaves the group and keeps stdout open.

### Fault injection

The scratch worktree was made at 7d30de85 and removed afterwards. Each mutant ran with the narrowest test, on Windows, with `CARGO_TARGET_DIR` unset.

| # | Mutant | Proof | Result |
|---|---|---|---|
| M1 | windows.rs `is_logon_session_name`: `eq_ignore_ascii_case` changed to `==` | a_logon_session_name_is_not_taken_from_the_registry | survived (N1) |
| M2 | windows.rs: `"APPDATA"` dropped from `LOGON_SESSION_NAMES` | all shell_env::windows tests | survived (N2) |
| M3 | cache.rs `added_names`: the filter changed to `own(k).is_none()` | only_a_name_the_shell_adds_or_changes_is_listed | killed |

The commit body gives the red runs for the logon retain, `added_names` and the reply. The F2 red was not observed (WSL down); it is shown by reading the test above.

### Scope

The commit touches 7 files, all inside the findings: route/reply, cache, unix, windows and the tests. It makes no other behavior change. The `finish` signature now takes an `ExitStatus`. This is private and has the same result mapping.
