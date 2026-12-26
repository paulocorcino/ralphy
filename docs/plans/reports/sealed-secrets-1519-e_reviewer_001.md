pass-with-fixes

# Review 001 of phase E

## Reviewer verdict

**Verdict: pass-with-notes.** I found no way to lose a secret, no fallback to a lower level, and no secret in an argument, variable, log or error. The open points are the real WSL path (interop), the time limits and the docs. I read code only: nothing was built or run. HEAD is now 1945065cc; I reviewed 5fd6e98a3..8310fad74.

#### Findings

**F1, medium. The end-to-end check of the plan was not done as written.**
- The plan asks for it "inside the namespaces of a user service, as `wsl-daemon-ns.sh` shows". The report says only "an environment with no `WSL_*` variable", not how the daemon was started. The new BUILDING.md section has no such step.
- The spike measured the user service case only with `pwsh.exe`, and calls it "an approximation".
- No loss: if interop fails when the key is made, the store stays tied to the machine. The risk is a daemon that opens in one context and a CLI that does not in another.
- Fix: run it once as a real systemd user service and once over SSH into the distribution, then add that step to BUILDING.md.

**F2, medium, not run. An old `WSL_INTEROP` goes to the child.**
- `windows_binary.rs:163-168` and `child.rs` pass the variable on; nothing in `crates/` removes it.
- Case: the daemon is started, or restarted detached, from a WSL terminal, and that terminal closes. Its consoles inherit a `WSL_INTEROP` that names a dead socket. From my general knowledge of WSL, a Windows program then fails to start. `ralphy doctor` and `vault run` in an ADE console would say the store key does not open. Closed, not lost.
- Fix: `command.env_remove("WSL_INTEROP")` in `ask`. The spike and the hand check both worked without the variable. Measure it with a dead socket first.

**F3, medium. The advice does not cover the failures that ADR-0109 names (interop off, `/mnt/c` down).**
- `advice.rs:114-116` always says "start the Ralphy daemon on Windows once, or update Ralphy on Windows". With interop off, the error is "starting /mnt/c/...: ..." and neither action helps. The next advice leads to moving `store-key` away, which gives up secrets that are still good.
- `windows_binary.rs:171-177` also says "refused: it does not know this request" for every reply with no header: a crash, text before the reply, or an interop error on stderr.
- Fix: add "check that WSL can start Windows programs" to the first action. When there is no reply, say "it gave no answer".

**F4, medium, needs a ruling. A WSL store with `systemd-creds` and no TPM never moves up.**
- `mechanism.rs:107-113` follows D4a, and the report says so. But ADR-0109 D8 says that on WSL only item 3 stops a copy of the disk file.
- Case: Ubuntu 26.04 in WSL. The new daemon starts once before the new Windows daemon wrote its path file, or before `--peer-store` is set. It takes `systemd-creds` and stays there for good, so the changelog sentence is false for it.
- Fix: amend D4a for `Systemd` (not `SystemdTpm`) when the Windows account is offered, or write the limit in the docs. No leak beyond today.

**F5, medium. Removing or changing Ralphy on Windows closes the WSL store with no warning.**
- `ralphy uninstall` on Windows removes the binary, and `--purge` also removes `peers/windows-binary`. The purge text (`uninstall/purge.rs:89`) does not say that WSL daemons need them. A running WSL daemon keeps working and fails at its next start. Installing Ralphy again repairs it.
- For good: Windows reinstalled, its password reset by an administrator, or the distribution exported to another computer. Before this phase a store tied to the machine did not depend on Windows. No user document says any of this.
- Fix: one sentence in the uninstall text and one in `docs/daemon.md`.

**F6, low. The 30 s limit is for each call, not for the start.**
- A move up calls the binary five times: protect, check, open of the new file bytes, open of `store-key.next`, and open of `store-key` after the rename (`mechanism.rs:217-218`, `store_key.rs:138`, `move_up.rs:117`, then the first read). The worst case is about 130 s with the store lock held and no HTTP answer. By the measured times it is about 2 s cold and 0.3 s warm.
- A binary that hangs costs 10 s at every start of a store that did not move.
- The CLI asks once per key file in a process (`store_key.rs:52`), failures included. So `doctor`, `vault run` and `describe --with-token` wait 30 s at most, or 60 s when `store-key.next` exists.
- One slow start at boot is also kept as a failure until the WSL daemon restarts.
- Fix: one deadline for the whole move, or write the limit down.

**F7, low. `path_in_wsl` accepts `..`** (`windows_binary.rs:181-187`).
- `C:\..\..\home\x\prog` leaves the drives folder and runs a Linux program with the key on stdin. Only an account that can write the path file can do this, and by D8 that is the same Windows account.
- Fix: return `None` when a part is `..`.

**F8, low. The WSL side checks no owner or mode**, and on drvfs the mode says little.
- `ARCHITECTURE.md:349` gives "only from the owner-only file" as the guard, but nothing enforces it on the reading side.
- `peers/` keeps the ACL of its parent on Windows. With `RALPHY_DAEMON_DIR` outside the profile, or `--peer-store` on the folder of another Windows user, that user chooses the program that receives the key.
- Fix: say that the guard is the ACL of the Windows profile, and that the first `--peer-store` must be the person's own.

**F9, low. The drives are only looked for in `/mnt`** (`windows_binary.rs:53`).
- With another `[automount] root`, a new store silently uses a weaker mechanism (one log line). Changing the root after the move up closes the store; the error names the path. This limit is only in the stage report. Fix: put it in `docs/daemon.md`.

**F10, low. The exit code is ignored when the reply parses** (`windows_binary.rs:170-177`).
- A reply `ok` with exit code 1 is accepted. A cut or wrong key is still caught by the 32-byte check and the read back. Fix: refuse `ok` with a failed status.

**No defect found in these points**
- Older binary: clap refuses the unknown word (exit 2), with no store, daemon or log. The askpass path needs its own variable.
- Newer version and size cap: each gives a named error or a refusal.
- Windows side: `seal-bytes` runs before the parse, matches exactly one argument, is in the console binary only, and is in no help. A path file that cannot be written gives a warning, and the start goes on.
- Boot order: the path file stays on disk between boots, so a WSL daemon that starts first still finds it.
- A move that stopped: if `store-key.next` does not open and a file needs it, nothing is deleted.

#### Point 7: the assertions
Tests are in `sealed/mechanism/windows_binary/tests.rs` unless noted.

| Check | Assertion | Result |
| --- | --- | --- |
| C1.1 | `protocol/tests.rs:32-33`, `:36`, `:39` | proven for the pure function |
| C1.2 | `:130` (order is `[Systemd, Machine]`), `:136-137` (key file unchanged) | proven; it starts from an owner-only key, not a machine one |
| C1.3 | `:214-224`, cases at `:234-239` | proven against the fake |
| C1.4 | `:172-175` (level, header word, token opens) | proven against the fake; also from an owner-only key |
| C1.5 | `:251`, `:253` | proven for the Linux child; it is not known if the Windows process ends too |

A stop at each step of a move is not tested with this mechanism, only by the shared code of phase D.

#### Point 8: sentences to correct or add
- **ADR-0109 D4 item 3** says the WSL daemon reads the path file "through its first `--peer-store` folder". It must name `windows-binary-folder` and say that the CLI uses it too.
- **ADR-0109, Consequences:** "until that is fixed" is not enough. The WSL daemon must also be restarted (F6).
- **`docs/daemon.md`, *adding a WSL peer*,** says nothing about this protection, that it needs `--peer-store`, or what closes it (F5, F9).
- **`changelog.d/1524.md`** leaves out the condition `--peer-store`, and is false in the case of F4.
- **BUILDING.md** needs the service and SSH step (F1).
- **ARCHITECTURE.md:349:** see F8.

#### Point 9: the faults I doubt most the tests catch
No tree test covers these, by reading; I did not run them.
1. `crates/ralphy-daemon/src/sealed/mechanism/windows_binary.rs`: `.is_ok_and(|release| release.to_ascii_lowercase().contains("microsoft"))` → `.is_ok_and(|release| release.to_ascii_lowercase().contains("Microsoft"))`. WSL is never found and the feature is dead. Filter: `nextest -p ralphy-daemon windows_binary`
2. `crates/ralphy-daemon/src/serve.rs`: `(&tokens_in_settings, peer_stores.first()),` → `(&tokens_in_settings, None),`. The folder is never kept. Filter: `nextest -p ralphy-daemon -E 'test(first_sealing) or test(windows)'`
3. `crates/ralphy-daemon/src/sealed/mechanism/windows_binary.rs`: `ask(store, &host, (Verb::Open, protected), host.to_open)` → `ask(store, &host, (Verb::Open, protected), host.to_make)`. The test scene gives both limits the same value. Filter: `nextest -p ralphy-daemon a_windows_binary_that_hangs_is_stopped`

Two more, only if there is room: `if cfg!(windows) {` in `serve/peers.rs` (the test calls `offer_own_binary` directly), and the text of `WSL_ENTROPY`, which is on disk for good but which no test fixes.

#### Not checked
- Any run in WSL or on Windows: interop off, a dead `WSL_INTEROP`, a real user service, SSH, a distribution that runs as root, a hung `/mnt/c`.
- DPAPI after a password reset or a Windows reinstall.
- The verify stamps, the gate, and the `red:` lines of the commit.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| F1, F2 | medium | measured | works with no `WSL_INTEROP`, with a dead socket and in a service that runs as the user |
| F3, F7, F10, the five faults, the texts | medium, low | must-fix | small, and in the files of the phase |
| F4 | medium | must-fix | ADR-0109 D4a is amended: a store with `systemd-creds` and no TPM moves up in WSL |
| F5, F8, F9 | medium, low | must-fix | a limit that a person must know |
| F6 | low | accepted | the limits are in the ADR; two calls can be saved later |

## Fixes applied

- `4822c1e16`: every row that is must-fix.

## Pending

- By hand, before the release: a service of the user manager in WSL, and a session over SSH into the distribution.
