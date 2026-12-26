fail

# Review 002 of phase D, the whole phase, with the login keychain on macOS

## Reviewer verdict

### Final review of phase D (`e55e4ab22..f9df570d4`)

**Verdict: fail.** The order of the writes is right, and the fix round answers the first review. But three findings (N1, N2, N3) close or lose secrets in normal use, and no test here can show them. A release run would pass with all three. Fix or decide them before you pay for that run.

I only read. I ran no build, test or mutation, and changed no file in the tree. "Source" means I read the published source of Apple `Security` (main) or systemd (v256 to v259). "Knowledge" means not checked. Paths are under `crates/ralphy-daemon/src/sealed/` unless said otherwise.

#### 1. Answers

##### First review

| Item | Where | Test |
| --- | --- | --- |
| F1 temporary machine-id | Answered: `mechanism/bound.rs:113-117`, `bound/linux.rs:15-62` | Parsers: `bound/tests.rs:70`, `:101`. The **call** in `protect` is not proven (fault 3). |
| F2 folder sync | Answered: `move_up.rs:47`, `store_key.rs:205` | None is possible, and the code says so |
| F3 advice | Answered: `advice.rs:85-108` | `kept/tests.rs:88` |
| F4 lock in the key store | Answered: `vault/keystore.rs:183-203` | `vault/tests/keystore.rs:253` |
| F5 `findmnt` | Answered: `mechanism/child.rs:14-32`, `bound.rs:20-22` | `child.rs`, `a_system_program_is_found_in_the_system_folders_only`. The 10 s to open has no test. |
| F6 failed open is kept | Answered: `store_key.rs:91-103` | `systemd/tests.rs:187` |
| F7 no secret opens | Answered: `move_up.rs:183-186` | `first/tests/move_up.rs:342` |
| F8 process group | Answered: `mechanism/child.rs:50` | None |
| Part 4, second copies | Answered: `output_within` is shared (`ralphy-proc-util/src/output.rs:48`); one list of secrets (`secret.rs:56-75`) | Existing tests |
| Fault 1, next key that cannot be read | Answered | `first/tests/move_up.rs:278` |
| Fault 2, unknown format | Answered | `:300` |
| Fault 3, one pass | Answered | `:318` |
| Fault 4, sync | No test, admitted at `sync.rs:10` | None |

##### Checks

| Check | Assertion | Result |
| --- | --- | --- |
| C2.1 | `systemd/tests.rs:65`: the record is exactly the arguments, with no `leak:` line. `:57`, `:59`. | Proven with the fake |
| C2.2 | `systemd/tests.rs:73`, `:80`, `:81` | Proven |
| C2.3 | `systemd/tests.rs:132-143` | Proven |
| C2.4 | `systemd/tests.rs:155-161` | Proven with the fake |
| C3.1 | `keychain/tests.rs:46-68` | **Not proven**: only the keychain in memory ran. The macOS suite proves one build reading its own item, not the next build (N1). |
| C3.2 | `keychain/tests.rs:109-116` | Proven for the words |
| C3.3 | `ralphy-cli/src/uninstall/purge/tests.rs`, last test (`asked == 1`, the files are there); `first/tests/move_up/keychain.rs:88-95` | The order is proven. That `delete_store` calls the real `forget_store_key` is **not proven** (fault 1). |

#### 2. Findings

##### N1. Critical. Every update on an Apple Silicon Mac closes the whole store
**Place:** `mechanism/keychain/login.rs:112-166`

- An access list for any program is not enough. `securityd` also checks a partition list, and that check comes in addition (`securityd/src/acls.cpp`, `validate` then `validatePartition`).
- The partition of a program is `teamid:` when a developer certificate signed it, `unsigned:` with no signature, and `cdhash:<hash>` for an ad hoc signature (`securityd/src/clientid.cpp`, `partitionIdForProcess`).
- The spike used an **unsigned x86_64** binary, so both builds were `unsigned:` and the read worked. Its row 3 shows the partition refusing a read even with `-A`.
- On arm64 the linker signs each binary ad hoc (knowledge). `release.yml` ships `macos-arm64` and has no `codesign` step. Each build therefore has another partition.
- **Case:** the person updates Ralphy. The new daemon reads the item and gets -25293. All secrets are closed, and the login too. The advice says to unlock a keychain that is not locked.
- **Can it lose a secret?** In practice yes. Only the exact old binary opens the item, and dialogs are forbidden.
- **No small fix.** It is a decision for the operator:
  - (a) Sign releases with a Developer ID (`teamid:` is stable). `cargo install` and local builds stay broken.
  - (b) Use `/usr/bin/security` as `go-keyring` does: `security -i` with the add command on stdin, and `find-generic-password -w` to read. Its partition `apple-tool:` does not change. It needs a time limit, because it can open a dialog.
  - (c) Until then, make no keychain item on macOS and stay owner-only. This is the smallest safe change.
- **Measure it cheaply:** two copies of one binary, the second one signed again with `codesign -f -s - -i other`. The first adds, the second reads.

##### N2. High. A Mac can no longer be added as a host, or refresh its token
**Place:** `crates/ralphy-cli/src/daemon/describe.rs:113`

- `ralphy daemon describe --with-token` runs on the Mac **inside an SSH session** and opens the daemon token there (`host/pair.rs:253`, `host/pair/refresh.rs:50`). Row 9 of the spike measured that the login keychain refuses an SSH session.
- **Case:** `ralphy host add user@mac` fails at the last step. Worse, a Mac that is a peer today moves up, replaces its token, and the main daemon cannot read the new one.
- Other `ralphy` commands over SSH that open a secret fail in the same way. ADR-0109 names the SSH limit but not that pairing depends on it.
- It loses no secret, but it breaks a feature.
- **Fix:** the running daemon, which has the token in memory, must answer the describe step on a channel that only this account reaches. That is a design choice. Option (c) of N1 also avoids it. I did not measure `security` over SSH for option (b).

##### N3. High. Can lose the store on Linux with a TPM and systemd 256 or 257 (Debian 13, by knowledge)
**Place:** `mechanism/systemd.rs:29-31`

- In these versions the default credential is bound to **PCR 7**, the Secure Boot state (source: v256 `creds.c:1016`, v257 `creds.c:1033`, `TPM2_PCR_INDEX_DEFAULT` = 7). Version 258 changed the default to no PCR.
- With `--user`, the systemd service makes the credential. In v256 the client sends no PCR and no key choice, so an argument does not help there.
- **Case:** a firmware tool updates the Secure Boot revocation list, or the person turns Secure Boot off. After the reboot the credential never opens, and every secret is lost. A machine binding would still open.
- **Fix:** read the PCR mask from the credential and refuse a mask that is not zero, when **making** a key only. The header is 16 bytes of id, four 4-byte sizes, then the IV padded to 8 bytes; the next 8 bytes are the mask, little-endian. `Machine` then takes over. It is a pure function with a test.
- Consider refusing the kind with a signed policy too (`adbc4ca3…`): it needs the signature file of the running kernel image.

##### N4. Medium. Can lose every secret of another store: a purge of a copy
**Place:** `store_key.rs:223-241`

- The item is named by the key id, so a copy of a store on the same Mac shares it.
- **Case:** a person copies `~/.ralphy` to test, then runs `uninstall --purge` with `RALPHY_DAEMON_DIR` on the copy. The original never opens again. Stage 3 wrote this down but did not solve it.
- The same can happen with a copy made in the middle of a move, when `drop_next` deletes the item.
- **Smallest fix:** the purge deletes the item only when the store is the default one. For another folder it says that the item stays.

##### N5. Medium. `drop_next` deletes the item when the refusal can be temporary
**Place:** `move_up.rs:75-81`

- It loses nothing by the rule, because no file names the key.
- But `first_sealed_by` keeps the key for a file of an unknown format, and no test covers that branch. Breaking it loses that file (fault 2).

##### N6. Low. A person's `TMPDIR` can turn the keychain off
**Place:** `mechanism/keychain.rs:75-83`

- With `TMPDIR` set to `/` or to the home folder, `~/.ralphy` counts as temporary, and the store stays owner-only with no line in the log.
- It loses nothing: an existing key opens by its header. `/tmp`, `/private/tmp` and `/var/folders` are handled well.
- **Fix:** ignore a temporary folder that holds the home folder, and log one line when the rule applies.

##### N7. Low. The key stays in memory after a failure
**Place:** `ralphy-proc-util/src/output.rs:67-73`

- `text_until` returns a plain `Vec`. If stderr or the exit status then fails, the stdout with the store key is freed and not erased.
- **Fix:** keep `Zeroizing` until the `Output` is made.

##### N8. Low. The purge can stop with the key already gone
**Place:** `crates/ralphy-cli/src/uninstall/purge.rs:107-114`

- The item is deleted, then `remove_old_telegram_config(store)?` can fail, and the store stays with no key.
- **Fix:** delete the Telegram config first.

##### N9. Low. `security-framework` puts the dialogs back to "allowed", not to what they were
**Place:** `login.rs:99`

- The switch is for the whole process and is put back when `ask` ends. The mutex covers all calls in the code of this phase. This is good enough.
- I could not confirm which name Keychain Access shows for an item with no label. Step 4 of the hand check looks for it by name: add `set_label(SERVICE)`.

##### `login.rs` line by line: the memory rules are right
- `SecAccessCreate` gives one reference, and `wrap_under_create_rule` releases it. The copied list is released, its elements are borrowed, and both nulls are checked.
- On an early `?` each wrapper is dropped. The dictionary holds its own reference to the access list. `CFMutableDictionary::from` makes a copy, so the add works.
- No panic can cross into C. An empty list of matching entries fails the read-back, and the item is deleted.
- The order of calls is the one of the probe. The probe also sets `kSecUseAuthenticationUIFail` and this code does not. The process switch should be enough; it is not measured.

##### Other cases you asked about
- **Item with no file:** possible only on a stop between the add and the write. It opens nothing.
- **File with no item:** a named error, never a new key.
- **Item of the old key after a move:** there is none, because a keychain key never moves.
- **launchd:** the fixed path of the login keychain is used, so the default keychain does not matter.
- **Keychain that locks later:** the daemon keeps the key in memory. Each CLI process then fails by name.
- **Duplicate item:** -25299, never replaced.
- **Time Machine:** a store restored on the same Mac opens, unless it was purged. A restore of only an older keychain closes the store.
- **Migration Assistant:** opens on the new Mac when the keychain also comes (knowledge).
- **Failure kept until restart:** correct, and the advice says to start again.
- **`systemd-creds`:** arguments, stdin, limit and cap are right. The two TPM constants match the source of v256.
- **Older callers of `output_until`:** a child that closes its pipes and runs on is now stopped at the limit. That is better, and I found no caller that breaks.

#### 3. What will fail or surprise on GitHub

1. **`ubuntu-latest` is now Ubuntu 26.04** (README of runner-images), with systemd 259. ADR-0109 says 24.04 and no systemd 256.
   - Every Linux test that makes a real store key now runs the **real** `systemd-creds --user`: about four service starts for each store.
   - I expect it to pass, because v256 asks no permission when a user encrypts for itself.
   - Risks: more time for each test, and a runner with a TPM where a call can be slow.
   - Fix: add one Linux test, like `a_linux_store_key_is_tied_to_the_machine`, with `[Systemd, Machine]`, that prints the header word or the refusal. The lab check then comes at no cost.
   - A **pull request** already runs the Linux suite, so use that first. Only macOS needs `release.yml`.
2. **`macos-latest` is macOS 26 on arm64.** `the_keychain_keeps_the_store_key` will probably pass. `apple-native-keyring-store` runs its keychain tests on the same runner, and one process made and reads the item.
   - If it fails, you will not know why: it prints only "the login keychain refused the item", and the reason goes to a log that no test shows.
   - **Fix before the run:** first call `Mechanism::Keychain.protect(...)` or `add(...)` in that test and assert on the result, so the reason is in the panic.
3. **A green macOS run proves nothing about N1.** Add a step in the macOS job: build a small add/read helper, copy it, sign the copy again with another identifier, add with one and read with the other. This is the one thing that must be in this run.
4. **Link errors.** The three functions and two constants of the `extern "C"` block were only checked by clippy, never linked. The probe linked the same names with clang, so I expect no error. The Build step shows it first.
5. **Warnings do not fail this workflow.** I found no code with no use in the `cfg` branches that I read. The macOS clippy of the verify script has no `--all-targets`, so the macOS **test** code was never compiled. Run `cargo-zigbuild clippy --target x86_64-apple-darwin -p ralphy-daemon -p ralphy-cli --all-targets --locked` here first.
6. **Runner machine-id.** I expect the binding to work. The Linux test accepts both results and prints the reason. A container root is refused, and the tests then expect owner-only.
7. **Fake program.** `target/ci/creds_test_child` is found from `target/ci/deps`. No problem.
8. **Time on macOS.** `a_stopped_move_is_finished_later` writes and syncs more than a thousand files. It can be slow, but the limit is 360 s.
9. **Keychain of the runner.** The stores of the tests are temporary, so only the one named test touches it. Tests that set `HOME` to a scratch folder also stay out.

#### 4. Sentences that are not true

- `docs/adr/0109`, D4 item 2: "named for this store". It is named for the key id. "An access list for any application" leaves out the partition list (N1). The temporary folder rule is missing.
- `docs/adr/0109`, Context, macOS: "opens in the next build with no prompt" is true only for an unsigned binary.
- `docs/adr/0109`, Consequences: "The CI runners have no systemd 256 (`ubuntu-latest` is 24.04)". False now.
- `docs/adr/0109`, D6: a peer's new token is read with the describe step. Not true for a Mac (N2).
- `docs/adr/0109`, Compliance: nothing names the keychain tests or `purge_forgets_the_store_key_before_the_store`. D4 item 4 needs a sentence about PCR 7.
- `docs/BUILDING.md`, hand check: "makes, reads and deletes one item" (it is two). "It cannot update a binary" (it can, with `codesign`). Step 2, "no secret is closed", will be false on Apple Silicon; the text must ask for an Apple Silicon Mac.
- `docs/BUILDING.md`, list of what closes a store: add a Secure Boot change (N3) and a Mac update (N1), unless they are fixed.
- `mechanism/keychain/login.rs:1-3`: says that the open access list solves the update.
- `mechanism/keychain.rs`, `reason_of(-25293)`: names only a locked keychain or a refusal, and advises to unlock. After an update that is wrong advice.
- `docs/research/sealed-secrets-spike-0109.md`: "The `ralphy` release binary is not signed" is true for x86_64 only. Row 4 needs that limit.
- `changelog.d/1523.md`: "now protects" and "does not open" are too strong for a Linux host where nothing works. Suggested: "The daemon's secrets are now protected by the macOS keychain or tied to the Linux computer, where the system allows it."
- `llms.txt` and `docs/ARCHITECTURE.md`: I found no false sentence in the changed lines.

#### 5. Four faults that I doubt the tests catch

1. **The purge never deletes the item.** `crates/ralphy-cli/src/uninstall/purge.rs`
   - Text: `delete_store_after(store, ralphy_daemon::sealed::forget_store_key)`
   - Replacement: `delete_store_after(store, |_| Ok(()))`
   - Filter: `cargo nextest run -p ralphy-cli --locked uninstall::purge`
2. **A next key is deleted although a file of a newer format can need it.** `move_up.rs`
   - Text: `Err(reason) => matches!(reason, Reason::UnknownFormat),`
   - Replacement: `Err(_) => false,`
   - Filter: `cargo nextest run -p ralphy-daemon --locked sealed::first::tests::move_up`
3. **A binding is made on a machine that changes (F1 again).** `mechanism/bound.rs`
   - Text: `linux::machine_stays()?;`
   - Replacement: `drop(linux::machine_stays());`
   - Filter: `cargo nextest run -p ralphy-daemon --locked sealed::mechanism::bound`. It is Linux code only. It survives on Windows for sure, and on Linux by reading.
4. **The item gets the default access list, so even an unsigned update is refused.** `mechanism/keychain/login.rs`
   - Text: `item.add(&key.to_void(), &access.to_void());`
   - Replacement: `let _ = (&key, &access, &mut item);`
   - Filter, on a Mac only: `cargo nextest run -p ralphy-daemon --locked the_keychain_keeps_the_store_key`

One more, for Windows: in `mechanism.rs`, `order_for`, replace `without_a_lasting_item(ORDER, store)` with `{ let _ = store; ORDER }`. The test calls the inner function only. On a Mac this fault makes every test write to the person's keychain.

#### 6. What I did not check
- No build, test, link or mutation, and nothing on a real Mac, TPM or systemd host. N1, N2 and N3 come from source code and from the measures of the spike.
- That the arm64 release has an ad hoc signature, and that the x86_64 one has none: `codesign -dv` on the released files shows it in a minute.
- The Apple forum pages on partition lists refused my request. My evidence is the Apple source.
- Whether the published `securityd` source is what macOS 26 runs.
- The result of the gates that run now.
- The code of phases A, B, C, F, G and H, except where this phase calls it.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| N1, N2, N4, N6, N8, N9 | critical to low | must-fix | a decision of the operator on 2026-12-25: a binding to the Mac replaces the keychain |
| N3, N5, N7, the faults, the texts | high to low | must-fix | in the files of the phase |

## Fixes applied

- `ddf6bc37a`: N3, N5, N7, the faults and the texts for Linux.
- `8126a0173`, `d4727b1af`: the keychain goes out, the binding to the Mac comes in. N1 was measured on a real Mac.

## Pending

- The Secure Enclave on macOS: #1533.
