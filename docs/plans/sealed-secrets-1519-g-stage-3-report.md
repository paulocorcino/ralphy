# Stage 3 — The first sealing encrypts the existing peer key — Post-stage report

**Backlog items:** #1526
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-g.md

## Files changed
- `crates/ralphy-daemon/src/peer/key/existing.rs` (new) - the work of a start on the peer key: `lock_for_work`, `sweep`,
  `encrypt_existing`, the deletion of the old key.
- `crates/ralphy-daemon/src/peer/key/lock.rs` (new, from `key.rs`) - `KeyLock`, with the order of the two locks.
- `crates/ralphy-daemon/src/peer/key/generation.rs` - `unnamed`, `Generation::remove`, `ensure_ssh_can_name` (100 bytes).
- `crates/ralphy-daemon/src/peer/key/keygen.rs` - `add_passphrase` (`ssh-keygen -q -p -f <copy>`), and a limit of 60 s.
- `crates/ralphy-daemon/src/peer/key/passphrase.rs`, `header.rs` - `mint` under the store lock; the public line of a key
  whose `.pub` file is gone.
- `crates/ralphy-daemon/src/peer/key.rs` - a missing or empty `.pub` file is read from the key; a new key with a path
  that `ssh` cuts is refused.
- `crates/ralphy-daemon/src/sealed.rs`, `sealed/lock.rs`, `sealed/remove.rs`, `sealed/secret.rs` - `StoreLock::seal` and
  `StoreLock::remove`, for a caller that holds the lock.
- `crates/ralphy-daemon/src/sealed/first.rs` - takes the key lock before the store lock, sweeps, and runs the step.
- `crates/ralphy-cli/src/host/pair/connect.rs` - two sentences now speak only of the operator's own key.
- `docs/ARCHITECTURE.md` (row of `ssh-keygen`), `changelog.d/1526.md`.
- Tests: `peer/key/existing/tests.rs` (new), `peer/key/tests.rs`, `peer/key/keygen.rs`, `tests/peer_key.rs`, and the
  tests of `sealed`, whose `Host` has one more field.

`report.rs`, `examples/machine.rs` and `llms.txt` did not change: they do not speak of a passphrase.

## Gate results
See the verify stamp: the script runs the gates once, after the commit.

## Acceptance criteria audit
C3.1 to C3.4 have the named tests; each was seen red alone (the mutations are in the commit body).

## Measured (2026-12-25)
`ssh-keygen -p` with the real programs, through the first sealing of a scratch store: 9.5p2 (Windows, in the suite) and
10.0p2 (Git for Windows, by hand) both ask the two prompts of `Rule::first_passphrase`, and keep the public half. With
no `ssh-keygen` on the computer, the old key stays and no other file is left.

## Decisions
- **Lock order: the key lock, then the store lock.** `ralphy host add` already takes them in this order. The first
  sealing takes the key lock first, and only when it has work: an old key, or a generation that no pointer names. It holds
  it until its end.
- **No entry in `sealing.json`.** The files say if the step is done: the old key exists or not. Rejected: an entry in
  `done`; a key that waits for a shorter path or for `ssh-keygen` would need a third state.
- **The copy is written with no temporary file,** so every name that can hold the key in clear is one that the sweep knows.
- **The old key is deleted only when the key in use opens and has the same public half.** Another key there (an older
  version ran again after the update) stays, and the log says to add its hosts again and delete it.
- **"The empty passphrase fails" is read from the header of the file** (`check`, as in stage 1): no new kind of prompt.
  The test with the real `ssh-keygen` opens the key with the passphrase and not with an empty one.
- **`ssh-keygen` is stopped after 60 s:** the start of the daemon waits for it.
- **An answer that `ssh-keygen` asked for and did not get is named before its own error text.**

## Deviations from plan
Consequences, with the cause of each:
- `crates/ralphy-daemon/src/sealed.rs` - the root of the listed folder `sealed/`: it exports `StoreLock` and the list of
  the passphrases inside the crate, and `StoreLock::seal` needs its private `write` and `open`.
- `crates/ralphy-daemon/src/bin/ssh_test_child.rs` - `ssh-keygen -p` and the first sealing, for the proofs.
- `crates/ralphy-daemon/tests/peer_key.rs` - C3.1 and the argv test need the helper binary.
- The scene of `sealed/first/tests.rs` has a pointer file: its passphrase would be one that no pointer names.

## Surprises / notes
- Phase H: the sweep deletes a generation that the pointer does not name yet. The replacement must make `unnamed` skip
  the generation in its record, or a restart in the middle deletes the new key.
- An `ssh` config of the operator that names `~/.ralphy/ssh/peer_ed25519` itself loses that file.
- The Bash tool of a new shell has `CARGO_TARGET_DIR` set to the target of the main checkout: unset it in every call. The
  first runs of this stage used that folder.
- ADR-0110 D4 and D6 do not say yet: the rule for a long path, the key with no `.pub`, and the lock order.

- `peer::cloud_sender::tests::a_vault_write_in_a_peer_checkout_nudges_its_root` failed in 2 of 6 runs of the `peer::` and
  `sealed` tests together, and passed in the other 4. It waits at most 5 s for a file watcher, and this stage does not
  touch that code. It is not in the plan's list of load-flaky tests.
- `routes::api_cloud_storage::restore_peer::tests::a_bearer_cannot_install_into_a_peer_checkout` failed once in a run
  with others and passed alone 3 times.

## Noticed, not touched
- None.
