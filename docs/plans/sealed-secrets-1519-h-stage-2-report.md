# Stage 2 — The daemon runs the replacement and doctor names what is left — Post-stage report

**Backlog items:** #1527
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-h.md

Two commits: `fix(host): a keys file is never left cut (#1527)` (f2f61cf91, step 4), then the stage commit.

## Files changed

In `fix(host)`:

- `crates/ralphy-cli/src/host/shell.rs`: `HostOp::WriteKeys` has the size of the text; `UNIX_WRITE_KEYS` and
  `WINDOWS_WRITE_KEYS` write a file beside the keys file, compare its size, then copy it into the keys file. Tests with
  the real shell in `shell/tests/keys_file.rs`.
- `crates/ralphy-cli/src/host/pair/new_line.rs` (new): `like_the_old_ones`, the new line with the options of the old one.
- `crates/ralphy-cli/src/host/pair/replace_key.rs`: `add_new_line` reads the keys file first.
- `crates/ralphy-cli/src/host/pair/remove.rs`, `pair.rs`: the size, the module.

In the stage commit:

- `crates/ralphy-daemon/src/peer/key_replacement.rs` (new, with `key_replacement/tests.rs`): `start` and `tunnel_is_up`,
  one run at a time, the limit of 10 minutes.
- `crates/ralphy-daemon/src/peer/tunnel.rs`, `tunnel/found.rs`: `answered` says if it is the first answer through this
  `ssh`. `peer/client/handshake.rs` then calls `tunnel_is_up`.
- `crates/ralphy-daemon/src/serve/peers.rs`: `spawn_peer_tasks` starts it.
- `crates/ralphy-daemon/src/dispatch/host.rs`, `dispatch.rs`: `REPLACE_KEY_ARGV`.
- `crates/ralphy-daemon/src/peer/key/existing.rs`: `ask_for_a_new_key` saves the record before the pointer moves.
- `crates/ralphy-daemon/src/peer/key/replacement.rs`, `replacement/record.rs`: `hosts_left` for doctor, `waits_for` for
  the tunnels.
- `crates/ralphy-cli/src/doctor/sealing.rs`: one line, `host with an old SSH key`, for each host.
- `crates/ralphy-cli/src/host/pair/new_line.rs`, `shell/tests/keys_file.rs`: no string is cut by a byte range (lint debt
  rule that the first commit did not meet).
- `docs/adr/0110-…`, `docs/ARCHITECTURE.md` row 228, `llms.txt`, `changelog.d/1527.md`.

## Gate results

The verify script holds the result; its stamp is the one of the stage commit.

## Acceptance criteria audit

- C2.1 `a_tunnel_that_opens_retries_its_host`: a real daemon, a fake `ssh`, a peer that answers. One run at the start, one
  when the tunnel comes up, none for the next answers.
- C2.2 `doctor_names_the_hosts_with_an_old_key`
- C2.3 `one_key_replacement_runs_at_a_time`
- C2.4 `a_cut_write_keeps_the_keys_file`: `cmd` and PowerShell here; `sh` in the Linux suite. The POSIX script also ran
  by hand on WSL with `dash`, `bash` and `busybox sh`: a whole text, a cut one, an empty one and a `SIGTERM` in the middle.
  Each time the link and the rights (0640) stayed, and no other file was left.
- C2.5 `the_new_line_keeps_the_options`, and `each_old_line_gives_a_new_one`
- C2.6 `the_first_sealing_asks_for_a_new_key`

## Decisions

- **`host replace-key` is no `Verb`.** Every `Verb` can be sent by a page, and with no record the command starts another
  replacement (ruling of step 6). The daemon has a fixed argv in `dispatch/host.rs` in its place.
- **A tunnel comes up at the first answer of its peer, not at the start of `ssh`.** Only this says that the host is
  there. After the start, only a dial of the daemon, mostly for the ADE, starts a new `ssh`. So a host that
  was offline at the start is tried again when something next asks for it, not at the moment it is on the network.
- **A tunnel that comes up during a run is looked at after it.** It gets one more run only when its host still waits.
- **The run is on a thread of its own, not on the runtime.** The stop of the daemon would wait for a blocking task.
- **After 10 minutes the daemon ends the process it started, by its id.** A run that is cut continues at the next one.
- **Each old line gives one new line.** With two old lines, `sshd` can accept the key by either, so one copy could give
  more or fewer rights. A line that is a comment gives none.
- **Doctor names a host only when the next step needs it.** A host with the new line, while another one does not have it
  yet, is not named: it has nothing to answer.

## Deviations from plan

Files outside the list, each a consequence:

- `crates/ralphy-daemon/src/dispatch.rs` - the parent module gives the name of the new constant in `dispatch/host.rs`
- `crates/ralphy-cli/src/cli/examples/start.rs` - the doctor example is there, not in `machine.rs`
- `crates/ralphy-daemon/tests/peer_tunnel/key_replacement.rs` - C2.1 needs a real daemon
- `crates/ralphy-daemon/tests/peer_tunnel/main.rs` - the module of that test
- `crates/ralphy-daemon/tests/peer_tunnel/fleet.rs` - `serve_peer` is shared with that test

## Surprises / notes

- On a Windows host, `ralphy host remove` now needs PowerShell there when other lines stay in the keys file; before, it
  used `findstr`. Adding a key line and installing already needed it (ADR-0101 D16 names this limit).
- A host that ends the script with no signal (`SIGKILL`, or a Windows `sshd` that ends the process) can leave the file
  beside the keys file. `sshd` does not read it, and it holds public keys only. Not measured on a real Windows `sshd`.
- When the daemon ends a run at its limit on Linux or macOS, the `ssh` of that run is in another session and ends when
  its pipes close (ADR-0110 D4 says this of a `SIGKILL`).

- The first run of the verify script gave 17/19. `dispatch.rs` was not in the list above. And nextest marked C2.1 as
  `LEAK`, not `PASS`: it passed, but its `ssh` stand-in held the output of the test on Windows. The test now keeps its
  output from its children, with the call that `ralphy daemon restart` makes. The other tunnel tests of that file still say `LEAK`.
- `llms.txt` had 1 byte left of its 12 KB limit, so the doctor entry is shorter and names the hosts in a few words. The
  output of doctor says what to do for each host.
- Tried and abandoned: a stand-in test of its own for the run that hangs. It made one more ignored test, and that count
  only goes down; the test uses `tunnel_stand_in` of the tunnel tests.

Noticed, not touched:

- `AppendKey` (`crates/ralphy-cli/src/host/shell.rs`) has no size check. A cut connection can leave a part of the new
  line at the end of the file; the old lines stay. On Windows it writes the whole file again, from memory on the host.
- `HostOutput.stdout` is made with `from_utf8_lossy` (`crates/ralphy-cli/src/host/ssh.rs`), so a keys file with a comment
  that is not UTF-8 gets replacement characters there when a line is removed. No key changes.
