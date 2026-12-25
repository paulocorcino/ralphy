# Stage 1 — The machine binding, and moving up with a new store key — Post-stage report

**Backlog items:** #1523
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-d.md

## Files changed
- `crates/ralphy-daemon/src/sealed/mechanism/bound.rs` (new, with `bound/linux.rs` and `bound/tests.rs`) - the machine
  binding. `Machine::new` accepts or refuses the three values, `Machine::key` is the HKDF; both are pure. `linux.rs` reads
  the values.
- `crates/ralphy-daemon/src/sealed/mechanism/child.rs` (new) - `output_of`: a short run of a system program with a time
  limit and an output cap.
- `crates/ralphy-daemon/src/sealed/mechanism.rs` - the variant `Machine`, `ORDER` on Linux, `stronger`, and the test
  mechanism `Fake`.
- `crates/ralphy-daemon/src/sealed/move_up.rs` (new) - the move, called by `first.rs` after the store key opens.
- `crates/ralphy-daemon/src/sealed/store_key.rs` - `NewKey`, the file `store-key.next`, the keys in memory by file path.
- `crates/ralphy-daemon/src/sealed/blob.rs` - the sealed format for any key and label (`seal_as`, `open_as`), `key_id`.
- `crates/ralphy-daemon/src/sealed.rs` - a reader takes the key that the file names (`key_of`), and reads once more
  when the move passed it (`open_after`).
- `crates/ralphy-daemon/src/sealed/error.rs`, `advice.rs`, `kept.rs` - `Reason::NextStoreKey`.
- `crates/ralphy-daemon/src/sealed/record.rs` - a kind waits once.
- `crates/ralphy-daemon/src/sealed/first/tests/move_up.rs` (new) - the tests of the move, on the scene of the first
  sealing.
- `Cargo.toml`, `crates/ralphy-daemon/Cargo.toml`, `Cargo.lock` - `hkdf` 0.13 and `sha2` 0.11, both in the lock already.

`serve/` did not change: the move is inside `first_sealing`.

## Gate results
See the verify stamp: the script runs the gates once, after the commit.

## Acceptance criteria audit
C1.1 to C1.6 have the named tests. The mutations that turn them red are in the commit body.

The real calls, in the operator's WSL (Ubuntu, util-linux 2.37.2), with the Linux build of the library tests in a scratch
folder of `/tmp` that was deleted after: `a_linux_store_key_is_tied_to_the_machine` says `the level here: ThisMachine` and
passes. It makes a bound store key, opens a copy of the store, and moves an owner-only store up to the binding. The other
69 tests of `sealed::` pass there too; one golden test needs the repository beside it.

## Decisions
- **The word of the binding in the header is `machine`:** `RALPHY-STORE-KEY 1 machine`. Rejected: the word of the level
  (`this-machine`); another mechanism of phase D has the same level.
- **The bytes that the binding protects:** the salt (32 bytes), then a sealed file of version 1 with key id zero, kind
  `store-key` and no id. The HKDF input is the text of the machine id, the text of the UUID and the uid as 4 bytes, each
  with its length before it as 8 bytes, little-endian. A test pins the made key. Rejected: the id of the store key in the
  label; a mechanism does not get it, and the salt already ties the file to one key.
- **The uid is the real uid of `/proc/self/status`.** The owner of `/proc/self` is root for a process that cannot be
  dumped, so a later hardening of the daemon would close the store.
- **`sha2` 0.11 has the name `sha2_for_hkdf`** in the daemon. `hkdf` 0.12 fits the `sha2` 0.10 that the daemon uses, but
  it is a new crate version in the lock.
- **A sealed file of an unknown format stops the move.** A newer Ralphy can open it with the old key, so it is not lost
  for good.
- **The move reads the folders again until no file names the old key.** A vault sets its identity aside with a rename
  that takes no lock.
- **The folders are synced before the last rename** (Linux and macOS): after a power failure, an old file with no old key
  would be lost.

## Deviations from plan
None.

## Surprises / notes
- The order of work 2 says that a secret that does not open stops the move; ruling 5 leaves a damaged one, or one of
  another key, as it is. The ruling was followed.
- Stages 2 and 3 can use `child::output_of`; it gives the child no stdin, so `systemd-creds` needs one more argument.
- After a move that stopped, the old key stays the store key: a write goes under it, and the next start seals it again.
- The first run of the verify script was red: a damaged file hid the failure of the store key
  (`a_seed_that_does_not_open_keeps_the_login`). The code says the store key first again, as before this stage.

## Noticed, not touched
- `crates/ralphy-daemon/src/vault/keystore.rs`, `set_aside`, `take_back` and `forget_old` change sealed files with no
  store lock. A `forget_old` in the moment between the read and the write of a move brings the old identity file back.
  The first sealing has the same moment.
