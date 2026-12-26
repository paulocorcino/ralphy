pass-with-fixes

# Review 001 of phase D, stage 1

## Reviewer verdict

### Review: phase D stage 1 (`be14242d5`)

**Verdict: pass-with-notes.** The order of the move is right for a kill at any write. I found no loss in the normal path. F1 can lose the whole store on some hosts, and F2 to F4 are small changes that close the other loss cases. Fix F1 to F4 before phase D closes.

I only read code. I ran no build and no test. Statements marked (knowledge) come from what I know of systemd, podman and file systems; I did not measure them here.

Paths are under `crates/ralphy-daemon/src/sealed/` unless said otherwise.

#### 1. The checks

| Check | Assertion that settles it | Result |
| --- | --- | --- |
| C1.1 | `mechanism/bound/tests.rs:16` opens on the same machine. `:24` fails with another machine-id, another UUID, another uid. `:30-31` fails for each changed or cut byte. `:41` pins the derived key. | proven |
| C1.2 | `mechanism/bound/tests.rs:51` (machine-id: empty, `uninitialized`, short, long, not hex) and `:56` (UUID: empty, `overlay`, two lines) | proven for the text; a random machine-id passes, see F1 |
| C1.3 | `first/tests/move_up.rs:133-134` (`stronger` is `None`) and `:141-142` (no file changes) | proven |
| C1.4 | `first/tests/move_up.rs:81-93` (each value opens during and after the stop, also with no key in memory), `:99` (the next start ends it), `:106` (20 stop points) | proven for a kill; **not proven** for a power cut (no test reaches `sync_folders`), a full disk, or a `store-key.next` that cannot be read |
| C1.5 | `first/tests/move_up.rs:151-152` (does not open in memory), `:160-166` (does not open from disk) | proven |
| C1.6 | `first/tests/move_up.rs:179` (marked before the last rename), `:180` (`pending` has the token) | proven |

#### 2. Findings

**F1. High. Can lose every secret. `mechanism/bound/linux.rs:11`: a temporary machine-id is accepted.**
- When `/etc` is read-only and `/etc/machine-id` is empty, systemd makes a random id at each boot. It mounts `/run/machine-id` over `/etc/machine-id` (knowledge). Podman can also mount an id that belongs to one container (knowledge). Both ids are 32 hex digits, so they pass.
- Concrete case: the root is a read-only ext4 with a UUID, and `/home` is writable. The first start of this version moves an owner-only store to the binding. After the next reboot the id is another one, and nothing opens the store. Before this commit the store opened.
- Overlay roots are safe, because they have no UUID.
- Smallest fix: when **making** a binding only, refuse if `/proc/self/mountinfo` has a mount point `/etc/machine-id`. The parser can be a pure function with a test. Do not refuse in `unprotect`. ADR-0109 D4 item 5 needs one sentence.

**F2. Medium. Can lose secrets, only after a power cut. `move_up.rs:102`: the folder is not synced after `store-key.next` is written.**
- `write_owner_only` syncs the file, not its folder. The code syncs folders only at the end (`:45`).
- If the disk keeps the rename of `vaults/x.identity` but not the rename of `store-key.next`, that file names a key that does not exist.
- ext4, XFS and btrfs normally keep this order (knowledge). It is not promised for other or network file systems.
- Fix: call `sync_folder(store)` after the new key is checked, and also when a stopped move goes on, before `seal_again`.

**F3. Medium. Can lose secrets, through our own advice. `advice.rs:78-79`: "put the file store-key back from a backup".**
- After a move, a backup of `store-key` made before it holds the **old** key.
- Concrete case: `findmnt` is missing or slow once, so the store key does not open. The person follows the text and copies the old `store-key` over the good one. Every secret then says `OtherStoreKey`, and the good key is gone.
- Fix: say "first keep a copy of the store-key file that is there now". For a failure to run `findmnt` or to read a file, the first action is "start the daemon again".

**F4. Low to medium. Can lose a vault identity; the vault password makes it again. `vault/keystore.rs:166`, `:175`, `:184` (`set_aside`, `take_back`, `forget_old`) take no store lock.** The move writes each file some time after it reads it. The five passes do not cover these cases:
- The move reads `x.identity` (value A). `take_back` in another process renames the old identity O over it. The move then writes A back. O is gone, and O was the one that opens the picked vault.
- A resumed move has only that identity left. The rename happens between the listing and the read. `move_up.rs:152` skips the file that is not there, the work is empty, and the old key is replaced. The renamed file has no key.
- `forget_old` in that moment comes back, as the report says.
- It needs a second process that resolves a vault conflict while a daemon starts. The first sealing has part of this problem already.
- Fix: take `StoreLock` in the three functions. I saw no caller that holds the lock already; check it. The passes then stay only as a second protection.

**F5. Medium. Loses nothing, but closes the login. `mechanism/bound/linux.rs:25-29`: the store now depends on `findmnt`, from `PATH`, in 3 s, in every process that opens a secret.**
- A cron job or service with a short `PATH`, a removed util-linux, or a very busy boot makes the store key fail to open. Another `findmnt` earlier in `PATH` can give another answer. The user can write folders like `~/.local/bin`, which come first in the `PATH` of the daemon's unit. A user of the same account is not an attacker here, but a key should not depend on it.
- The ruling for stage 2 already asks for fixed system paths; the same rule belongs here.
- Fix: look in `/usr/bin`, `/bin`, `/usr/sbin`, `/sbin` and the NixOS system path, then report by name that it was not found. Use a longer limit to open (10 s) than to make.

**F6. Medium for stage 2, low now. Loses nothing. `store_key.rs:88-92` with `sealed.rs:190-202`: a failed open of the store key is not kept.**
- After the store key fails, `keep_standing` still opens each secret that exists, and each open runs the mechanism again. The lock on the keys in memory is held during it.
- With a program that hangs, 16 secrets cost about 48 s here, and about 160 s with the 10 s limit of `systemd-creds`. `ralphy daemon restart` waits 10 s.
- Fix: when `first.level` is an error, `keep_standing` notes that one error and opens no secret.

**F7. Low. Loses nothing that still opens. `move_up.rs:159`: the move goes on when no secret opens at all.**
- An owner-only store key has no integrity check. One changed byte in it makes every secret `Damaged`. The move then replaces `store-key` with a key that opens nothing, and reports the stronger level.
- A good backup of `store-key` still repairs it, so nothing is lost for good.
- Fix: stop the move when at least one secret is left and none was opened with either key.

**F8. Low. Loses nothing. `mechanism/child.rs:21`: no `own_process_group` before the spawn.** On Unix, `kill_tree` signals the group that the child leads, and this child leads none. Only the child is killed; a grandchild lives on. It matters more for `systemd-creds`. Fix: one call to `ralphy_proc_util::own_process_group`.

##### Cases I looked at that are good, or are a limit to write down
- **Second daemon, CLI, `ralphy run`:** every write waits for the lock. Readers look for the next key first, then the store key, then read once more. I found no gap at any stop point.
- **Kill between two starts:** a write goes under the old key, and the next start seals it again.
- **Full disk:** the temporary file is deleted and the old file stays.
- **Peer key passphrase:** making and sweeping both take the store lock, so nothing is missed.
- **Older build on a moved store:** it says "damaged, or a newer version wrote it", and changes nothing. During a stopped move it says `OtherStoreKey`, and its advice is to replace a secret that is good. Only builds of this branch since phase B are affected, because no release was made.
- **Move that never ends:** a file of an unknown format, or one that cannot be read, gives one failed move and one warning at each start. A host with no UUID pays one `findmnt` and one warning. Both are cheap.
- **zfs, tmpfs, overlay:** no UUID, so owner-only. **btrfs and an encrypted root:** the UUID of the file system is used, which is stable.
- **The binding stops opening after:** `wsl --export` and `--import`, a restore to a new file system, a clone that gets a new machine-id, or a container with another uid. With `sudo`, uid 0 does not open the store of the user. The operator gets the named error, and only a backup from before the move, or starting over, helps. ADR-0109 accepts most of this; the release notes should name the WSL export and the disk restore.
- **Derivation:** the lengths, salt, info and label are right. Key id zero is safe, because the kind `store-key` and a different key keep it apart. The key and the opened value are zeroized. The internal state of `Hkdf` is not, which is low.
- **Level shown:** right after a move, and still the old, weaker one after a failed move.

#### 3. The decisions of the report
- **Unknown format stops the move: agree.** The old key is still good for that file. The check runs before the first write. No test covers it (fault 2).
- **A damaged file, or one of another key, stays: agree**, with the guard of F7. The log line at `move_up.rs:50` is not exact when the file names the new key.
- **Up to 5 listings: agree as a second protection.** It does not replace the lock (F4).
- **Header word `machine`, label and input format: agree.**
- **Real uid from `/proc/self/status`: agree.**
- **`sha2_for_hkdf`: agree.** Remove it when the daemon moves to `sha2` 0.11.
- **Token mark, then folder sync, then rename: agree.** This order also puts the record on the disk.

#### 4. Over-abstraction or a second copy
- **`mechanism/child.rs` repeats `ralphy_proc_util::output_until`** (`crates/ralphy-proc-util/src/output.rs`): thread that reads, time limit, tree kill. The new part is the output cap and the limit on the end of the child. It is one rule. Best moment to merge: after stage 2, when the stdin part is known. Low.
- `move_up::every_secret` and `secret::every_in` make the same list and differ only on an error. `every_in` could call the strict one per folder. A new kind with its own folder must now be added in two places, and missing it in `move_up.rs:189` **would lose that secret**. Low now; worth a merge.
- The rest is not over-built. `seal_as`/`open_as` and `NewKey` each have two real callers.

#### 5. Four faults that I doubt the tests catch
All are in `crates/ralphy-daemon/src/sealed/move_up.rs`. Filter for each: `cargo nextest run -p ralphy-daemon --locked sealed::first::tests::move_up`

1. **A next key that cannot be read counts as absent** (a new key then replaces it, and the files it sealed are lost).
   - Text: `Err(e @ StoreKeyError::Read(_)) => Err(e.into()),`
   - Replacement: `Err(StoreKeyError::Read(_)) => Ok(None),`
2. **An unknown format does not stop the move** (that file loses its key).
   - Text: `Err(reason @ (Reason::OtherStoreKey | Reason::Damaged)) => {`
   - Replacement: `Err(reason @ (Reason::OtherStoreKey | Reason::Damaged | Reason::UnknownFormat)) => {`
3. **Only one pass** (a file that a rename brings in the middle is lost).
   - Text:
     ```
                 reached();
             }
         }
         bail!("the files of the secrets change all the time")
     ```
   - Replacement:
     ```
                 reached();
             }
             return Ok(Work::read(store, key, next)?.left);
         }
         bail!("the files of the secrets change all the time")
     ```
4. **No folder is synced.**
   - Text: `folders.iter().try_for_each(|folder| sync_folder(folder))`
   - Replacement: `folders.iter().take(0).try_for_each(|folder| sync_folder(folder))`
   - It has no effect on Windows and will survive on Linux too. Only a test hook on the order of the syncs could catch it.

Tests to add for 1 to 3: a folder in the place of `store-key.next` after a stopped move; a file that starts with `RALPHY-SEALED 2`; a rename of a vault identity from the `reached` callback.

#### 6. What I did not check
- No test, build, clippy or mutation was run. I expect the four faults to survive from reading only.
- The machine-id mounts of systemd and podman, and what `findmnt` says inside LXC, podman with a plain folder, or early in a boot, are not measured.
- The order of renames after a real power cut, on any file system.
- The code of stage 2, and the source of the `hkdf` crate.
- Whether `ralphy uninstall --purge` removes `store-key.next`.
- Whether any code outside `sealed`, `vault/keystore.rs` and `peer/key` deletes a sealed file with no lock.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| F1 to F8, part 4, faults 1 to 3 | high to low | must-fix | in the files of the phase |
| fault 4, a missing sync | low | accepted | no test can see it |

## Fixes applied

- `8352c8907`: every row that is must-fix.

## Pending

None.
