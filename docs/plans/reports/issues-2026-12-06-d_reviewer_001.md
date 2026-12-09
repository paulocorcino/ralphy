Final verdict: pass-with-fixes (after fix round 7d30de85 and re-review 002 pass-with-notes)

(reviewer's original first line follows)
Final verdict: fail

Plan: docs/plans/issues-2026-12-06-d.md (issue #1138, the shell environment). Tree: .claude/worktrees/issues-2026-12-06-d, branch feat/1138-shell-env, diff range 0c40101f..fc6d2b02 (6 commits). Reviewer: deep.

## Reviewer verdict

**Verdict: fail.** All 32 checks are green at HEAD, and all 5 fault-injection mutants were killed. One high-severity defect (F1) blocks the merge: on Windows every child gets `USERNAME=SYSTEM`. A second defect (F2) breaks the "one timeout" premise on Unix. The fix for F1 needs a design choice (which names Explorer takes from the logon session), so it is not mechanical.

### Check table

Each proof was run from the phase tree with `CARGO_TARGET_DIR` unset; the Unix proofs ran in WSL Ubuntu-22.04 through the verify scripts. All results: PASS.

| Check | Proof run | Settling assertion | Result |
|---|---|---|---|
| C1.1 | verify-stage-1 C1.1 | crates/ralphy-daemon/src/child_env/tests.rs:64 `!is_set(&env, key)`, :70-:81 `last_set` spec.env wins | PASS |
| C1.2 | verify-stage-1 C1.2 | child_env/tests.rs:98 `!is_set(&env, key)` for both kinds | PASS |
| C1.3 | verify-stage-1 C1.3 | child_env/tests.rs:111 `assert_eq!(env.removals, expected)` | PASS |
| C1.4 | verify-stage-1 C1.4 | existing binary session_colour_env, unchanged | PASS |
| C1.5 | verify-stage-1 C1.5 | existing binary child_env_hygiene, unchanged | PASS |
| C2.1 | verify-stage-2 C2.1 | src/shell_env/format.rs:71 `assert_eq!(got, want…)` (newline value included) | PASS |
| C2.2 | verify-stage-2 C2.2 | format.rs:89 `assert_eq!` | PASS |
| C2.3 | verify-stage-2 C2.3 | format.rs:98-99 `parse_env(..).is_err()` | PASS |
| C2.4 | verify-stage-2 C2.4 | crates/ralphy-cli/tests/daemon_shell_env.rs:21-23 (markers; `!contains("shell-env")` in help) | PASS |
| C3.1 | verify-stage-3 C3.1 (WSL) | crates/ralphy-daemon/tests/shell_env_unix.rs:63 | PASS |
| C3.2 | verify-stage-3 C3.2 (WSL) | shell_env_unix.rs:75 | PASS |
| C3.3 | verify-stage-3 C3.3 (WSL, 3.0 s) | shell_env_unix.rs:100 (elapsed), :105 `Err(Timeout)`, :115 `!group_has_a_process(pid)` | PASS |
| C3.4 | verify-stage-3 C3.4 (WSL) | shell_env_unix.rs:123 `Err(NoShell)` | PASS |
| C3.5 | verify-stage-3 C3.5 (grep) | src/shell_env.rs `#[cfg(unix)] mod unix;` | PASS |
| C4.1 | verify-stage-4 C4.1 | src/shell_env/windows/tests.rs:89-93 | PASS |
| C4.2 | verify-stage-4 C4.2 | windows/tests.rs:106 | PASS |
| C4.3 | verify-stage-4 C4.3 | windows/tests.rs:123-124 `"C:\\sys1;C:\\sys2;C:\\user1"` | PASS |
| C4.4 | verify-stage-4 C4.4 | Cargo.lock unchanged | PASS |
| C5.1 | verify-stage-5 C5.1 (WSL) | shell_env_unix.rs:184, :191 `Some("2")` | PASS |
| C5.2 | verify-stage-5 C5.2 (WSL) | shell_env_unix.rs:206-207 (PTY: token, CLAUDECODE absent), :210 (pipe: token absent) | PASS |
| C5.3 | verify-stage-5 C5.3 (WSL) | shell_env_unix.rs:236 | PASS |
| C5.4 | verify-stage-5 C5.4 (WSL, 10.3 s) | shell_env_unix.rs:259 `Some("good")` | PASS |
| C5.5 | verify-stage-5 C5.5 | crates/ralphy-daemon/tests/shell_env_spawn.rs:87, :92 | PASS |
| C5.6 | verify-stage-5 C5.6 (WSL) | shell_env_unix.rs:280 one `WARN`, :281 no `profile-value` | PASS |
| C5.7 | verify-stage-5 C5.7 (grep) | crates/ralphy-daemon/src/serve.rs:118-121 `drop(spawn_blocking(start_background))` | PASS |
| C6.1 | verify-stage-6 C6.1 | crates/ralphy-cli/src/doctor/tests_shell_env.rs:27-29 | PASS |
| C6.2 | verify-stage-6 C6.2 | tests_shell_env.rs:44-46 | PASS |
| C6.3 | verify-stage-6 C6.3 | src/routes/api_shell_env/tests.rs:43 `UNAUTHORIZED`, :54 keys exactly `names, reason, state` | PASS (see F6) |
| C6.4 | verify-stage-6 C6.4 | `xtask changelog --check` | PASS |

### Fault injection

Each mutant was made in a scratch worktree from HEAD (removed afterwards), with the narrowest proof run on it.

| # | Mutant | Proof | Result |
|---|---|---|---|
| M1 | child_env.rs:116, removal filter of shell entries off (`false && …`) | C1.1 | killed |
| M2 | shell_env/windows.rs:68, user `Path` replaces system | C4.3 | killed |
| M3 | shell_env/unix.rs:78, no `kill_tree` on timeout | C3.3 (WSL) | killed |
| M4 | shell_env/cache.rs:134, a failure also drops the last good result | C5.4 (WSL) | killed |
| M5 | shell_env/cache.rs:126, warn on every failure | C5.6 (WSL) | killed |

Extra probe (not a mutant): a scratch test that calls `read_registry_env(&EnvKeys::explorer())` on this host printed `USERNAME = [("USERNAME", "SYSTEM")]` (F1).

### Answers to the parent's questions

- **Secrets / `RALPHY_DAEMON_ID` through the shell environment.** No secret can get through. `compose` filters the shell entries through the removal list before any set (child_env.rs:115-122), so the ralphy-pty "removals before sets" trap is handled. On Windows the name comparison ignores case (:145-151). M1 shows the test catches a broken filter. The resolve shell itself inherits the daemon's environment, which `take_boot_secrets` already cleaned; it does not call `remove_secrets` itself (F4, defense in depth only). `RALPHY_DAEMON_ID` is an identity, not a secret (spawn.rs comment). A Pipe child gets the daemon's id last, so the id wins when one is set. A profile that exports `RALPHY_DAEMON_ID` would reach a console child. That is the operator's own choice and is not a D7 breach.
- **Values logged, written to disk, or served.** No. `record` logs only `reason` and the `ResolveError` text: the shell path, the exit status, or an I/O error (cache.rs:126-133, unix.rs:97-141). The reader thread logs no bytes (unix.rs:69-72). Nothing is persisted. `/api/shell-env` serves `state`, `reason` and `names` behind `require_auth` (routes.rs:286, 296-299). D7 holds on Unix. On Windows, D7 holds for secrets, but see F1.
- **`block_in_place`.** On a multi-thread worker, `block_in_place` moves the worker's other tasks to another worker first, so the runtime is not starved. On a `spawn_blocking` thread it runs inline. On a current-thread runtime the code runs `f()` inline (cache.rs:427-435), so it does not panic. A spawn that waits holds no lock: `wait` waits on the `Condvar` with the `std` Mutex released. The resolve itself needs no runtime, so it cannot deadlock on the runtime. A spawn from inside a spawn does not nest the cache lock. Bound: a spawn waits at most 10 s, and the resolve ends at the timeout only while stdout stays open. See F2: after the shell's stdout reaches EOF, `child.wait()` has no bound. No test runs the multi-thread arm (F5).
- **Recursion.** `start_background` returns at once when `RALPHY_RESOLVING_SHELL_ENV` is set (cache.rs:266-269), and `compose` never copies that name to a child (child_env.rs:99). The hidden command only prints (ralphy-cli daemon.rs `ShellEnv` arm). So it does not loop and starts no daemon. A profile that runs `ralphy daemon start` itself would start a daemon whose shell environment stays unused (`NotUsed`). That daemon does not loop.
- **Windows `PATH`.** Nothing in the daemon or CLI writes `PATH` into the daemon's own environment (grep for `set_var`; the only writes are in tests). The daemon's own tool calls (git, autostart, tunnels) keep the daemon's environment, because they are out of scope. So no pinned tool directory is lost. What changes: a daemon started from a shell with extra `PATH` entries (Git Bash `/usr/bin`, a developer prompt) no longer passes them to consoles and runs. That is decision 9 working as written, and it needs a line in the release notes. Separate from `PATH`: the registry read brings `USERNAME=SYSTEM` (F1).
- **`kill_tree` after a timeout (Unix).** With `setsid` the shell's pgid is its pid. `kill_tree_by_pid` sends SIGKILL to `-pid` and refuses pid ≤ 1, then calls `kill` and `wait` to reap (ralphy-proc-util lib.rs:123-156). M3 shows the test catches a missing kill. A process that the profile moves to its own session (a daemonizing agent) is outside the group: it lives on, and if it keeps stdout open, the reader thread lives on too (F7).

### Parent rulings

1. Module root `shell_env.rs`: agree. It matches the crate style, and clippy `mod_module_files` forbids `mod.rs`.
2. C5.2 checks `CLAUDECODE` only on the console child: agree. ADR-0032 amendment decision 6 keeps a run or verb child at "secrets only", and C1.3 pins that rule.
3. `/api/shell-env` excluded from the UI reply ratchet: agree. Its only reader is `ralphy doctor`. ARCHITECTURE.md §7 has the row.
4. One-line `shell_env: None` in doctor/tests.rs: agree. The compiler forces it, and it changes no behavior.
5. `setsid` for the Unix resolve: agree. It is needed: without a new session, an interactive bash in a background group is stopped by SIGTTOU. It also makes the group kill exact.

### Findings

- **F1 — crates/ralphy-daemon/src/shell_env/windows.rs:52-58 (read_key :111-125) — high.** `read_registry_env` copies every text value of `HKLM\…\Session Manager\Environment`, and that key holds `USERNAME=SYSTEM`. Checked on this host with `Get-ItemProperty` and a scratch test. Explorer does not take `USERNAME` from that key: it sets `USERNAME`, `USERDOMAIN` and `USERPROFILE` from the logon session. Once `start_background` runs, `compose` sets `USERNAME=SYSTEM` on every console, agent session and run child on Windows, over the real name. Any tool or script that reads `%USERNAME%` breaks. This contradicts decision 5 ("as Explorer does") and is a regression for every Windows user. No test covers the real keys.
- **F2 — crates/ralphy-daemon/src/shell_env/unix.rs:129-130 — medium.** `finish` calls `child.wait()` with no bound after the stdout reader reaches EOF. A shell that closes or redirects its stdout and then stays alive is enough: for example `exec >/dev/null` followed by a long command, or a blocking `~/.bash_logout` of the login shell. The resolve then never returns, and `running` stays true for the life of the daemon (cache.rs:392-397). Every later spawn waits the full 10 s (cache.rs:418-423), and no resolve runs again, even after the profile is fixed. This breaks decision 2 and the consequence "a profile that hangs costs one timeout". The fix is to bound the wait by the same deadline (try_wait loop, then `kill_tree`).
- **F3 — crates/ralphy-daemon/src/shell_env/cache.rs:292-296, crates/ralphy-cli/src/doctor/shell_env.rs:41-45 — low.** `status().names` lists every name of the resolved environment, not the names the shell environment adds. On Unix that is the whole inherited environment; on Windows it is every registry variable. The doctor then prints "adds N variable(s)". Decision 4 says to list "the names the shell environment adds". A diff against the daemon's own environment would match the decision.
- **F4 — crates/ralphy-daemon/src/shell_env/unix.rs:85-96 — low.** `spawn_shell` does not call `child_env::remove_secrets`. child_env.rs:4-5 says every spawn site in the crate still removes the secrets at the spawn. Today `take_boot_secrets` covers it, so this is defense in depth only.
- **F5 — crates/ralphy-daemon/tests/shell_env_unix.rs:175-260 — low.** Every spawn-level test uses `#[tokio::test]`, which is a current-thread runtime. The `block_in_place` arm (cache.rs:430-432), which runs in production, is never run by a test. Also, each Unix test returns early with no message when bash is absent, so on a host without bash it passes without running.
- **F6 — crates/ralphy-daemon/src/routes/api_shell_env/tests.rs:40-57 — low.** C6.3 proves the reply shape only in the `not_used` state, where `names` is empty. No test serves a resolved state, so "names, never values" is proven only by the key set at :54.
- **F7 — crates/ralphy-daemon/src/shell_env/unix.rs:66-73 — note.** After a timeout, a process that left the shell's group (`setsid` in a profile) and holds stdout keeps the reader thread alive. That leaks one thread per resolve. It is bounded by the number of profile edits.

### Scope and reports

The diff touches only the files the plan declares, plus `src/routes.rs` and `xtask ui_contract/shared_replies.rs` (ruling 3). The five stage reports exist and record their deviations. `## Swept` and `## One-way doors` are honoured: the reply shape matches the door, `Win32_System_Environment` is a feature with no new crate, and the format is private to one binary.

## Arbiter classification

| finding | sev | class | defect? | mechanical+in-scope? | reason |
|---|---|---|---|---|---|
| F1 windows.rs:52-58 | high | open -> resolved by parent | yes | no (which names) | USERNAME=SYSTEM copied from HKLM to every child |
| F2 unix.rs:129-130 | medium | must-fix | yes | yes | unbounded wait after stdout closes |
| F3 cache.rs:292 | low | must-fix | yes | yes | doctor listed every name as added |
| F4 unix.rs:85-96 | low | must-fix | yes (crate rule) | yes | resolve shell kept secrets |
| F5 tests | low | nice-to-have | no | - | no test on the multi-thread runtime path |
| F6 api_shell_env tests | low | must-fix | yes (test gap) | yes | only not_used tested |
| F7 unix.rs:66-73 | note | nice-to-have | no | - | reader thread may leak for a detached profile process |

## Fixes applied

Commit 7d30de85 (fix round, opus): F1 LOGON_SESSION_NAMES (12 names) never taken from the registry; F2 one deadline for read and wait, kill_tree on deadline; F3 added_names vs the daemon's own env; F4 remove_secrets on the resolve shell; F6 resolved-reply test. Red seen for F1, F3, F6; F2 red not seen (WSL broke), judged by reading in re-review 002 and run by the PR's CI Linux suite.

## Resolved by the parent

F1: the parent followed how Windows builds a logon environment (per-session names come from the logon session, not from the Environment keys). Re-review 002 read the real HKLM and HKCU keys on this host: no other name would be wrong in a child.

## Pending

None blocking. Notes from 002: N1 (a case test for a HKCU-only logon name), N2 (a table test of the 12 names), N3 (a shell that prints then stays is a Timeout), F5, F7.

