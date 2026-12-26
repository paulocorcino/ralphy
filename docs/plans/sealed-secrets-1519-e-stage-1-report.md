# Stage 1 — The WSL daemon seals through the Ralphy binary for Windows — Post-stage report

**Backlog items:** #1524
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** sealed-secrets-1519-e.md

## Files changed
- `crates/ralphy-daemon/src/sealed/mechanism/protocol.rs` (new, with `protocol/tests.rs`) - the two sides of protocol 1,
  pure functions over bytes.
- `crates/ralphy-daemon/src/sealed/mechanism/windows_binary.rs` (new, with `windows_binary/fake.rs` and
  `windows_binary/tests.rs`) - the path file, the kept folder, the child process of the WSL side, and the binary side.
- `crates/ralphy-daemon/src/sealed/mechanism.rs` - the variant `WindowsAccount` and its place in the order. `protect` and
  `unprotect` get the store: this mechanism finds the binary through it.
- `crates/ralphy-daemon/src/sealed/mechanism/child.rs` - `ended` gives the stdout of a program that failed too; `run`
  uses it.
- `crates/ralphy-daemon/src/sealed/mechanism/dpapi.rs` - a second entropy for WSL, and a closed reason (`Refusal`).
- `crates/ralphy-daemon/src/sealed/store_key.rs`, `move_up.rs` - pass the store to the mechanism.
- `crates/ralphy-daemon/src/sealed/error.rs`, `advice.rs`, `kept/tests.rs` - `StoreKeyError::WindowsAccount` and what to
  do.
- `crates/ralphy-daemon/src/sealed.rs` - `SEAL_BYTES`, `seal_bytes`, `keep_windows_folder`, `offer_windows_binary`.
- `crates/ralphy-daemon/src/serve.rs` - keeps the folder of the first `--peer-store` before the first sealing. No split:
  the file has 447 lines.
- `crates/ralphy-daemon/src/serve/peers.rs` - a start on Windows writes the path file.
- `crates/ralphy-cli/src/main.rs` - answers `seal-bytes` before the parse of the arguments.
- `crates/ralphy-daemon/src/bin/seal_test_child.rs` (new) - the fake binary; it writes the protocol by hand.
- `docs/ARCHITECTURE.md`, `docs/BUILDING.md`, `changelog.d/1524.md`.

## Gate results
See the verify stamp: the script runs the gates once, after the commit.

## Acceptance criteria audit
C1.1 to C1.5 have the named tests. The mutations that turn them red, each alone, are in the commit body.

The real path, measured by hand on 2026-12-25: Windows 11 Pro 10.0.26300, WSL2 kernel 6.18.58.1, Ubuntu 22.04 with
systemd 249, both binaries built from this tree (0.1.0-rc.51, debug), scratch stores on both sides, port 0, and an
environment of the Linux daemon with no `WSL_*` variable. The scratch folders were deleted after.

| Case | Result |
| --- | --- |
| The Windows daemon starts | `peers/windows-binary` holds the path of that `ralphy.exe` |
| The WSL daemon starts with no `--peer-store` | header `machine` |
| It starts again with `--peer-store` | header `windows-account`, level System, moved up at that start |
| `ralphy doctor` and `ralphy daemon describe --with-token`, new processes with no `--peer-store` | the store opens |
| The binary is renamed | the daemon starts and `doctor` names the token, the path and the two actions; the header stays |
| The binary is back | the store opens |
| `protect` with a new copy of the binary (66 MB), 3 times | 1.8 to 1.9 s (2.0 s in an earlier run) |
| `protect` again, 5 times | 51 to 53 ms |

So the limits are 10 s to make a key and 30 s to open one.

## Decisions
- **The header word is `windows-account`.** Rejected: `dpapi`, which names the mechanism of a Windows store with another
  entropy, and the name of a file.
- **The entropy is `ralphy store key of wsl`.** The key of a Windows store does not open through `seal-bytes`, and the
  other way round. Rejected: one entropy for both; the command would then open the store key of Windows.
- **The path file is `<peer store>/peers/windows-binary`,** next to the descriptors, as ADR-0109 D4 item 3 says.
- **The store in WSL keeps the folder in the file `windows-binary-folder`,** one line. The daemon writes it only when the
  path file is there at that moment: a start with a wrong folder, or with `/mnt/c` down, does not lose the good one.
- **The reason words of protocol 1:** `version`, `request`, `damaged`, `other-account`, `no-keys`, `system`. A refusal
  ends with exit code 1. A question with an unknown version is refused in the version of the binary, so the other side
  can say which one to update.
- **WSL is found by the kernel release** (`/proc/sys/kernel/osrelease`): a session over SSH has no `WSL_DISTRO_NAME`.
  Only the choice of the mechanism asks it, not the opening.

## Deviations from plan
- `crates/ralphy-daemon/tests/windows_binary.rs` was not written, as in phase D: an integration test cannot see the
  `cfg(test)` seam nor the order of Linux on Windows. C1.1 to C1.5 are unit tests in the crate, against the fake.
- `crates/ralphy-cli/tests/verbs/seal_bytes.rs` (new): the test of the command on the real binary. No other test runs the
  dispatch of `main.rs`.
- `crates/ralphy-cli/tests/verbs/main.rs`: lists that test module.
- `crates/ralphy-cli/src/daemon.rs`: the help of `--peer-store` says its new effect in WSL (AGENTS.md, help in the same
  change).
- Neither `peer/environment.rs` nor `peer/join.rs` converts a Windows path to `/mnt`. The nearest code,
  `ralphy-cli/src/doctor/projects.rs`, only compares two paths and folds the case. `path_in_wsl` in `windows_binary.rs` is
  new.

## Surprises / notes
- "The version before" of version 1 is 0, which never existed. The rule is one line for every version, so version 0 is
  answered as version 1 is. The test also runs the rule for binaries of version 2 and 3.
- A store with `systemd-creds` and no TPM does not move up to the Windows account: ADR-0109 D4a names only the binding to
  the machine and the owner-only fallback. Its level stays "Tied to this computer".
- The Windows drives are looked for in `/mnt`. With another `root` in `[automount]` of `wsl.conf`, the binary is not
  found: a new store uses the next mechanism.
- When the time limit ends, the process that WSL started is stopped. It was not measured whether the Windows process ends
  with it.
- `cargo-zigbuild` checks the CLI for Linux but does not link it on Windows (`main_res.o` of the build script), so the
  Linux binary was built in WSL.

- The first run of the verify script was red on two gates: a comment line over 100 characters, and the ratchet
  `failure_free_text_matches_the_baseline`. That ratchet counts each call named `refused(` as an HTTP reply with free
  text; the four calls were a closure of the protocol, which is no reply. It is now the function `refusal`, and the
  baseline did not change.

## Noticed, not touched
- ADR-0109 D4 item 3 says that the WSL daemon reads the path file through its first `--peer-store`. It does not name the
  file `windows-binary-folder`, which the CLI needs. The ADR needs one sentence.
- `docs/daemon.md`, *Local fleet: adding a WSL peer*, does not say that `--peer-store` also gives the protection of the
  Windows account.
- `crates/ralphy-tray/src/session.rs:54` has the same read of the kernel release. The daemon does not depend on the tray.
