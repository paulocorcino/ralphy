# Stage 2 — systemd-creds on Linux — Post-stage report

**Backlog items:** #1523
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-d.md

## Files changed
- `crates/ralphy-daemon/src/sealed/mechanism/systemd.rs` (new, with `systemd/fake.rs` and `systemd/tests.rs`) - the
  mechanism. It finds the program on `/usr/bin` and `/bin` only, runs `--user --name=ralphy-store-key encrypt|decrypt - -`
  with a 10 s limit and a 64 KB cap, and reads `has-tpm2` once.
- `crates/ralphy-daemon/src/sealed/mechanism/child.rs` - `run`: an input on stdin written from its own thread, stderr read
  with a 512 byte cap for the first line in words, output in a zeroized buffer. `output_of` calls it.
- `crates/ralphy-daemon/src/sealed/mechanism.rs` - the variants `Systemd` (word `systemd-creds`, "Tied to this computer")
  and `SystemdTpm` (word `systemd-creds-tpm`, "Protected by the system"); `ORDER` on Linux is `SystemdTpm`, `Systemd`,
  `Machine`; `child` now compiles on every platform. `move_up.rs` did not change.
- `crates/ralphy-daemon/src/bin/creds_test_child.rs` (new) - the fake `systemd-creds`.

## Gate results
fmt, clippy of `ralphy-daemon` (`--all-targets`, `-D warnings`), `oversized`, `complexity` and `lint-added` pass. The
verify script runs the rest after the commit.

## Acceptance criteria audit
C2.1 to C2.4 have the named tests, in `sealed/mechanism/systemd/tests.rs`. Mutations are in the commit body.
No `systemd-creds` is on this computer or in its WSL: only the fake ran. Before the release, a person measures the real
program: a lab distribution with systemd 256 or later, the daemon as a user service, the header says `systemd-creds`
(`systemd-creds-tpm` with a TPM), and `has-tpm2` output and the exit code of a real TPM host.

## Decisions
- **Two mechanisms, not one.** The level follows the TPM, and a mechanism has one level, so the word in the header carries
  it: `systemd-creds` or `systemd-creds-tpm`. Rejected: one word and a level read on each start; the TPM can change after.
- **The test seam is `cfg(test)` and per thread** (`systemd/fake.rs`), not an environment variable. A variable that names
  the program that gets the store key would be a way to redirect it in production.
- **The fake is found by walking up from the test binary.** Cargo puts the unit test binaries below `build/`.

## Deviations from plan
- `crates/ralphy-daemon/tests/systemd_creds.rs` was not written. The proofs must run in the Windows suite, and an
  integration test cannot see the `cfg(test)` seam nor a Linux-only `ORDER`. C2.1 to C2.3 are unit tests in the crate.
- The with-TPM and with-no-TPM branches both run in `systemd_without_a_tpm_is_tied_to_the_machine`.

## Surprises / notes
- On a host with no `systemd-creds`, the store creation logs two warnings (`systemd-creds-tpm`, `systemd-creds`) before
  `machine`.
- A hung `systemd-creds` at creation falls to the next mechanism; at open it is the named error.

## Noticed, not touched
None.
