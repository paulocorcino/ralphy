pass-with-fixes

# Review 002 of phase G (commit 2cfdb38fd)

## Reviewer verdict

**Verdict: pass-with-notes.** All of F1 to F9 and the 5 faults are answered. I found nothing high. N1 is worth a fix before you close the phase. The other notes are low. I only read the code: no build and no test.

Short paths: `D` = `crates/ralphy-daemon/src`, `DT` = `crates/ralphy-daemon/tests`, `C` = `crates/ralphy-cli`, `U` = `crates/ralphy-proc-util`.

#### The first review

| Item | Answered in | Test that settles it |
|---|---|---|
| F1 time limit | `D/peer/key/keygen.rs` `START_LIMIT` 5 s, one deadline for both runs; `D/peer/key/existing.rs` `LOCK_LIMIT` 3 s | Yes: `a_slow_ssh_keygen_does_not_hold_the_start` (< 8 s, old files kept), `a_start_does_not_wait_long_for_host_add` |
| F2 terminal | `U/src/session.rs`, `D/peer/askpass/spawn.rs`, `D/peer/tunnel/ssh.rs` `spawn_detached`, `C/src/host.rs` `run` | Yes for `ssh-keygen` and the tunnel (the fake fails when it does not lead its session; Linux and macOS only). Not for the CLI, see N3 |
| F3 agent, keychain | `D/peer/askpass/ssh.rs` | Yes: exact argv tests. The macOS choice is tested only as a pure function |
| F4 lost pointer | `D/peer/key/existing.rs` `deletable` | Yes: `a_lost_pointer_deletes_no_key`. A similar case is open, see N1 |
| F5 proof that the key opens | `prove_it_opens` in `keygen.rs`, for a new key and for the encryption, before the pointer moves | Yes: modes `closed` and `other` |
| F6 cap of 32 | `D/peer/askpass.rs` `accept_until_stopped` | Yes: `a_request_over_the_limit_is_closed`, also that the count goes down |
| F7 any generation | `C/src/host/ssh.rs` `run_with_peer_key`, `C/src/host/probe.rs` | Yes: `every_ssh_of_host_add_gets_the_passphrase_of_the_key_in_use` |
| F8, F9 documents, ratchet, doctor | ADR-0110 D4 to D7 and Compliance, `peer_keygen.rs` ratchet, `doctor/sealing.rs` | Yes: the ratchet and `doctor_names_a_peer_key_with_no_passphrase`. One gap, see N5 |
| Fault 1 | already correct | `the_old_key_stays_when_the_new_passphrase_does_not_open` |
| Fault 2 | already correct | `a_start_deletes_a_generation_that_no_pointer_names`, through the whole first sealing |
| Fault 3, and the probe | already correct | the same `host add` test: it checks each command and both tunnels |
| Fault 4 | already correct | `a_refused_passphrase_is_named_for_a_host_found_by_name` |
| Fault 5 | already correct | `a_new_key_that_does_not_open_leaves_the_one_in_memory` |

#### New findings

**N1. Medium by effect, low by chance. `D/peer/key/existing.rs`, `deletable`: an old pointer still deletes the only key.**
- The check asks if a pointer exists, not if the key that it names exists.
- Case: a partial restore puts back an older `peer-key.json`, which names a generation with no file. The real key is then "unnamed", and the next start deletes it with its passphrase. This is F4 with an old pointer in place of a lost one.
- Fix: replace the last two conditions with `super::current_key_path(store)?.is_some()`. It also covers the old key. The message must then also say that the named key is missing. The `Scene` in `sealed/first/tests.rs` has a pointer to a key with no file, so it needs that file. Add one test case.

**N2. Low. The same function: a false alarm.**
- `make` writes the passphrase before the key and the pointer. Ctrl+C in the first `ralphy host add` leaves a generation with no pointer.
- Each later start then warns that `peer-key.json` is missing and says to restore it or to add each host again. This person has no host. The warning stays until a later `host add` makes a pointer.
- Fix: change the words, for example "if no host uses this key, you can ignore this".

**N3. Low, a missing test. `C/src/host.rs` `run`.**
- Without the call to `end_sessions_on_stop`, no test fails. The test of the signal uses its own helper program, not `ralphy host`.
- `host_ssh_test_child` also does not check its session, so `Ssh::spawn` and the probe could share the session of the terminal and pass.
- Smallest fix: the session check of `ssh_test_child` in `host_ssh_test_child`. A test that stops a real `ralphy host` would cover the call.

**N4. Low. `U/src/session.rs`: a SIGKILL of `ralphy host` leaves its `ssh` alive.**
- Closing an ADE console on macOS, or on Linux with no cgroup, sends SIGKILL to the process groups of its session (`U/src/container/group.rs` `end`). The `ssh` is now in another session. A SIGKILL runs no handler.
- An `ssh` with a command mostly ends when its pipes close. The probe is `ssh -N`, so it can stay open with no end when the close comes during the probe.
- Fix: state the limit in ADR-0110 D7, or on Linux also set `PR_SET_PDEATHSIG`.

**N5. Low. `C/src/doctor/sealing.rs`: doctor looks only at the key in use.**
- When the old plain key stays beside an encrypted one ("is another key" or "is not deleted"), only the daemon log says it. ADR-0110 D6 can be read as a promise that doctor says it.
- Fix: also report an existing `peer_ed25519` beside the key in use, or correct the ADR sentence.

**N6. Low, very rare. `U/src/session.rs` `on_signal`: a stop can be late.**
- If the handler runs on another thread, it can read `STARTING`, and `started` can finish before the handler stores `PENDING`. The stop then waits until the `ssh` ends by itself.
- Fix: after the store, read `LEADER` again. When it is no longer `STARTING`, take `PENDING` back and call `end_with`.

**N7. Low. The 5 s do not cover the start of the program.** The clock runs, but `spawn` itself has no limit. A virus scanner that holds the process creation can still pass the 10 s of a restart. The worst normal case is 3 + 5 = 8 s, so about 2 s are left for the rest of the start. I would accept this.

#### Looked at, no defect
- **Between fork and exec:** only `setsid` and the read of `errno`. The handler uses atomics, `kill`, `signal` and `raise`, all safe there. A leader of 1 or less is refused. `spawn` returns after exec, so the session exists before the first `kill`.
- **A process id used again:** the window is between the wait and the drop of `WaitedSession`. It is very short, and an id stays reserved while its group has a member.
- **Tunnels of the daemon:** a session leader also leads its group, so an edited host and the end of the daemon behave as before. No code finds a tunnel by its session.
- **`shell_env/unix.rs`:** the same `pre_exec` code at the same place. Behaviour is the same.
- **After a limit:** the old key stays in use, the log says why and that the next start tries again. The files decide the work, so the next start does try again.
- **The cap:** the count goes down on a normal end, an error, a panic, and when no thread starts. Another local account that holds 32 connections can now block answers. That is the cost of the cap.
- **`ssh-keygen -y`:** its output is only compared, never logged or put in an error. Only the path is in the arguments. Both prompts are exact, each with one answer.
- **macOS:** `UseKeychain=no` goes only to `/usr/bin/ssh` and only with the peer key.

#### Outside the purpose
- Nothing that needs a revert. The tunnel probe now also removes the Ralphy secrets from the environment of `ssh`, also with the operator's own key. That is an improvement.
- `TunnelSpec::with_key_path` is gone and `sign_in_options` has a new parameter. Both are public, but this branch added them, so no released API changes.

#### Not checked
- Any run: no build, no test, none of the `red:` lines, no Linux or macOS compile.
- The measured facts: the `-y` prompts on 8.2, 8.9, 9.5 and 10.0, and the 8.2 terminal case.
- `setsid`, `UseKeychain` and `ssh-keygen -y` on a real macOS.
- The final gates, and the three rows that were red at 474009bdb (ast-grep, jscpd, jscpd-count).

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| N1 | medium | must-fix | an old pointer deleted the only key |
| N2, N5, N6 | low | must-fix | words, one more line of doctor, and an order of two reads |
| N3 | low | accepted | both programs start through `spawn_waited`; measured by hand with OpenSSH 8.2 and Ctrl+C |
| N4 | low | accepted | ADR-0110 D4 names the limit |
| N7 | low | accepted | the start of a program has no limit that we can set |

## Fixes applied

- `43971a3ca`: N1, N2, N5, N6, and the limit of N4 in the ADR.

## Pending

None.
