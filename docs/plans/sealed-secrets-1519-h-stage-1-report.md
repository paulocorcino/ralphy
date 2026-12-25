# Stage 1 — The replacement record and its steps over a fake host — Post-stage report

**Backlog items:** #1527
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-h.md

## Files changed

- `crates/ralphy-daemon/src/peer/key/replacement.rs` (new): the steps, each one under the key lock: `begin`,
  `make_new_key`, `new_key`, `new_line_is_there`, `use_new_key`, `old_line_is_gone`, `host_is_removed`,
  `host_is_forgotten`, `write_host`, `other_lines`. Tests in `replacement/tests.rs`.
- `crates/ralphy-daemon/src/peer/key/replacement/record.rs` (new): the record `ssh/peer-key-replacement.json`, and
  `KeyLock::replacement`.
- `crates/ralphy-daemon/src/peer/key.rs`: the module; `make` is split into `make_files` and the pointer, `current_key`
  into `open`.
- `crates/ralphy-daemon/src/peer/key/generation.rs`: `unnamed` skips the generation that the record names;
  `read_naming` reads the pointer and the record.
- `crates/ralphy-daemon/src/peer/key/header.rs`: `public_line`.
- `crates/ralphy-daemon/src/peer/key/keygen.rs`: `generate_peer_key` only opens a file that an earlier run made.
- `crates/ralphy-cli/src/host/pair/replace_key.rs` (new, with `replace_key/tests.rs`): the flow, and what
  `host add` does while it runs.
- `crates/ralphy-cli/src/host/pair/remove.rs`: removes every line of this computer; tells the record.
- `crates/ralphy-cli/src/host/pair.rs`, `pair/tests.rs`: `add` writes the host through `save_added_host`; the fake
  key takes any body.
- `crates/ralphy-cli/src/host/ssh.rs`, `ssh/tests.rs`: `HostShell::run_with_key`.
- `crates/ralphy-cli/src/host.rs`: `ralphy host replace-key`, hidden.

`connect.rs` did not change: the add flow does its part after the host said its daemon id. No file needed a split.

## Gate results

The verify script holds the result; its stamp is the one of the stage commit.

## Acceptance criteria audit

- C1.1 `the_pointer_waits_for_every_host`
- C1.2 `a_stopped_replacement_is_resumed`: a stop before and after each command on a host, and around the generator
- C1.3 `an_offline_host_keeps_the_old_key`
- C1.4 `a_host_added_meanwhile_gets_both_lines`
- C1.5 `a_forgotten_host_stays_in_the_record`: also the host that is added again and loses the old line
- C1.6 `a_removed_host_leaves_the_wait`

## Decisions

- **`old_bodies[].hosts` holds `{"id":"..","name":".."}`**, where the plan has `[..]`. Rejected: the name alone. A
  name can be used again by another host, and then the record would drop a host that still holds the old line.
- **The record is deleted when nothing is left to do.** With no record, `ralphy host replace-key` starts a new
  replacement. So stage 2 must run it only when a record exists.
- **The proof of the new line uses `ControlMaster=no` and `ControlPath=none`.** A shared connection of the operator's
  SSH config is open with the old key, and `ssh` would use it with no sign-in. The proof also needs the answer of
  `uname -s` or `ver`, not only the end of `ssh`.
- **The pointer does not move while a file of the peer store does not read.** That file can be a host that needs the
  old key. The run fails and names the file.
- **A run that leaves hosts waiting ends with exit code 0.** To wait is a normal state of the replacement.
- **No lock is held for a whole run.** Two runs at once are safe, because each step reads the record again under the
  key lock. One run at a time is C2.3.

## Deviations from plan

Files outside the list, each a consequence:

- `crates/ralphy-cli/src/host/ssh.rs` - the ruling asks for a sign-in with one named generation; the seam is there
- `crates/ralphy-cli/src/host/ssh/tests.rs` - the fake host implements the new function of the seam

## Surprises / notes

- **For stage 2: nothing starts the replacement in a way that survives a stop.** After the first sealing encrypted the
  old key, only a record says that a replacement is due. If the daemon stops before the first run, no record exists and
  the key looks like a new one. The fix is small: inside `KeyLock::encrypt_existing`, save `KeyLock::replacement()`
  before `point_at`. That adds a file to `ssh/`, and three tests of phase G count the files there, so this stage did
  not do it.
- A key that `ssh-keygen` made and no host proved yet is opened again at each run, and made again when it does not
  open. A host that got the line in a run that stopped before the record keeps a line whose private key is deleted.
- Not changed, by the plan: `WriteKeys` writes the keys file in place, so a connection that ends in the middle can
  leave it cut. The replacement runs this step with no person present.
- Not changed, by the plan: `AppendKey` adds a plain line. Options that the operator put on the old line, such as
  `restrict` or `from=`, are not on the new one, and the old line goes.
- ADR-0110 → Compliance still says that the replacement is not checked by code. Its tests exist now.
