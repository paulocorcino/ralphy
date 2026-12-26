pass-with-fixes

# Review 003 of phase D, the two fix rounds

## Reviewer verdict

**Verdict: pass-with-notes.** I found no way in f9df570d4..d4727b1af to lose a secret or read one as absent, beyond the limits the operator accepted. The notes are three texts that say too much, one test rule that does not reach every test, and one test gap.

I only read. I ran no build, test or mutation. "Knowledge" means not checked in a source. Paths are under `crates/ralphy-daemon/src/sealed/` unless said otherwise.

#### 1. N1 to N9 and the five faults
| Item | State |
| --- | --- |
| N1, N4, N8, N9, faults 1 and 4 | Gone with the keychain. The code, the two crates, the purge step and the help text are out. |
| N2 | Answered by design: the Mac binding needs only a system call and the uid. `gethostuuid` was measured the same over SSH and in a LaunchAgent. `describe --with-token` itself was not run on a Mac. |
| N3 | Answered: `mechanism/systemd.rs:37-64`, `:83-96` |
| N5, fault 2 | Answered: `first/tests/move_up.rs`, `a_next_key_stays_while_a_file_of_a_newer_format_is_there` |
| N6 | Answered for `/` and for a folder that holds the home folder. One case is left (F3). |
| N7 | Answered: `ralphy-proc-util/src/output.rs:64-76`. Each error path erases the output. |
| Fault 3 | Answered: `mechanism/bound/tests.rs`, `no_binding_is_made_on_a_machine_that_changes` (Linux only) |
| Fault 5 (`order_for`) | Mostly answered: `order_on` is tested for each system. The one-line `order_for` (`mechanism.rs:39`) is not (F4). |

Nothing of the keychain is left that does nothing. The other uses of the word are about `ssh`, Claude Code, or history.

#### 2. Findings

**F1. Medium (text). `docs/BUILDING.md`, Linux paragraph: "A firmware update or a change of Secure Boot does not close them."**
- This is true for the PCR rule. But a firmware update can also clear a TPM that lives in the firmware (knowledge: AMD fTPM). The sentence before it says that a cleared TPM closes the store.
- **Case:** a level "System" host, a BIOS update resets the fTPM, and nothing opens after that. The operator was told that this is safe.
- **Can it lose a secret?** Yes, but only as a limit of a TPM, not as a code fault.
- **Fix:** "A firmware update does not close them, unless it clears the TPM." Add the cleared TPM to ADR-0109 D4 item 4 or D8, which do not name it.

**F2. Low (text). ADR-0109 D4 item 2: "The UUID belongs to the board, so no check of a value that can change is needed."**
- This is false in a virtual machine. By `.ralphy/macos_research.md` section 1, the value there comes from the settings of the machine.
- **Case:** a VM copied with a new identity cannot open its store. A full copy that keeps the identity opens it on another computer.
- No code change is needed: zeros and an error are refused. **Fix:** one sentence in D4 item 2 and one in D8.

**F3. Low. The temporary folder rule can still catch the store of a person: `mechanism/temporary.rs:14-32`.**
- Only a folder that is a root or holds the home folder is left out. A `TMPDIR` that holds the store and not the home folder still counts.
- **Case:** `TMPDIR=/data` and `RALPHY_DAEMON_DIR=/data/ralphy`, with the home folder in `/home/x`. With a TPM, the store gets "Tied to this computer" and not "Protected by the system".
- It loses nothing. An existing key opens by its header, a log line says it, and a start without that `TMPDIR` moves the store up.
- **Fix:** correct the promise in `temporary.rs:2` ("never one") and in D4 item 4 ("must never lower").
- The other cases you asked about are right: a link, a relative path, no home folder (the answer is "lasting"), and a home of `/`. For a store that does not exist yet, a link is not followed; the next start corrects that.

**F4. Low (test gap). No test runs the production order on a real Mac.**
- `a_real_store_key_is_tied_to_the_machine` gives its own list, `BOUND`, for the key and for the move up. The order test calls `order_on("macos", …)`.
- **Mutation that I expect to survive on macOS:** `order_for` returns `&[]`. Every Mac would then stay owner-only with green tests.
- **Fix:** in that test, on macOS, call `crate::sealed::first_sealing(weak.path(), &[])` and `ensure_store_key(store.path())`, and expect `ThisMachine`.

**F5. Low. Some tests still ask the real `systemd-creds`.**
- The rule leaves out `/tmp` when the home folder is inside it. `crates/ralphy-daemon/tests/first_sealing.rs:37` sets `HOME` to a folder of its scratch root, so its daemons count as lasting.
- So "A store of a test … starts no service" (`mechanism/tests.rs`, doc comment of the order test) and "as the one of a test" (ADR D4 item 4) are not true for each test.
- I expect them to pass: a slow program falls back to `Machine` after 10 s, and the test waits 30 s. **Fix:** correct the comment, or accept it as a real end-to-end check and say so.

**What I checked and found right**
- **PCR mask:** the offsets (id 16, four sizes, IV at 36 filled to 8, then the mask, little-endian) and the TPM header match `v256` and `v259-creds-util.c`. The three scoped ids match `creds-util.h`. The default is PCR 7 in 256 and 257, and is gone in 258. Line breaks, a short input and an IV size of `0xffffffff` are handled. A kind that is not known is refused when a key is made, and an open checks nothing.
- **`gethostuuid`:** the signature matches `libc` 0.2.191, the buffer has 16 bytes, and `getuid` does not change the error. A time-out gives owner-only, and the next start moves it up.
- **Key input:** the first length is 5 on macOS and 32 on Linux, so the two cannot collide. The Linux input has the same three values in the same order. `the_made_key_never_changes` pins both.
- **Deletes under the lock:** no caller of `revoke_seed_at`, `clear_at` or `remove_sealed` holds the store lock. `confirm_pending_at` releases it between the save and the delete. Code with both locks takes `KeyLock` first, so I see no deadlock.
- **A move up that fails in the middle:** the old key is replaced last, and a next key that a file can need is kept. This range changes only comments and the key id there.

#### 3. macOS move up and the words
- An owner-only store moves up by itself at the next start: `Mechanism::stronger` gives `[Machine]`, and `Host::this` uses `order_for`. The move is tested on a Mac, but not through `order_for` (F4).
- `ralphy doctor` and `level.rs` tell the truth on each system. "Unless other files of this one go with it" covers the home folder of a Mac and `/etc` or the host key on Linux.

#### 4. What can still fail on GitHub
I expect both suites to pass. The risks, most likely first:
1. **Linux, `the_real_program_keeps_a_store_key_or_says_why_not`:** it makes two keys and expects the same level. If one call passes 10 s on a loaded runner, it fails with no useful text. Fix: print the level and the reason in the assert.
2. **Linux, `a_real_store_key_is_tied_to_the_machine`:** the same shape, with the 3 s limit of `findmnt`. Same fix.
3. **Linux, `tests/first_sealing.rs`:** real service starts (F5).
4. **macOS on arm64:** the types of `timespec` fit by reading. I found no record in the commits that this target was checked. Fix: `cargo-zigbuild clippy --target aarch64-apple-darwin -p ralphy-daemon --all-targets --locked` before the paid run.

The link tests are right for `/var` and `/private/var` by reading.

#### 5. Other sentences that are not true
- `CONTEXT.md:721`, **Store key**: "The operating system protects it for this OS account on this host." This is now false on every Mac and for the Linux binding. Fix: "protected for this host, by the operating system where it can".
- F1, F2, F3 and F5 name the sentences in BUILDING and the ADR.
- The changelog, `docs/ARCHITECTURE.md` and `llms.txt` have no false sentence in this range.

#### Not checked
- The gates, the clone count of 19, and the red lines of the commits.
- A real Mac, TPM, systemd 259 or virtual machine.
- Whether the runner has a TPM.
- Phases other than D, except where this code calls them.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| F1, F2, F3, F5, the glossary | medium, low | must-fix | a text promised too much |
| F4 | low | must-fix | a test of the order that a real store gets |

## Fixes applied

- `8498de0ae`: every row.

## Pending

- The macOS suite on Apple silicon and the Linux suite with the real `systemd-creds`: the runs on GitHub.
