pass-with-fixes

# Review 002 of phase H (range 51b545691..fe2c03f41)

## Reviewer verdict

**Verdict: pass-with-notes.** F1 to F14 (except F10 and F13, which were left on purpose), decision 2 and the 4 faults are answered. I found no new high defect.

One medium finding (N1) can still lose the way in to a host with no person present. The fixes did not bring it: it comes from ADR-0110 D6 step 3. Read strictly, your rule forbids it, so decide on N1 before the merge.

I only read. I ran nothing and reproduced nothing.

#### 1. Answers to the first review

`KF` = `crates/ralphy-cli/src/host/pair/keys_file.rs`, `SK` = `host/shell/keys_file.rs`, `RK` = `host/pair/replace_key.rs`, `T` = `host/pair/replace_key/tests`, `ST` = `host/shell/tests/keys_file.rs`.

| Point | Answered | Where | Test that settles it |
|---|---|---|---|
| F1 | yes, with a gap of milliseconds on Unix (stated in code and ADR) | SK:58-68, 71-85; 3 tries in KF:88-117 | ST:128 (same size, other content); T/keys_file.rs:24 |
| F2 | yes | `ssh.rs:115-130, 167-176, 312-317` | `tests/verbs/host_replace_key.rs:85`; `a_sign_in_with_another_key_is_no_proof` |
| F3 | yes for the replacement; `host remove` keeps the old behaviour (part 3) | RK:236-241, 268-280 | T/keys_file.rs:43, 57. The real `accepts` has no test (N4) |
| F4 | yes | SK:20-30, 40-48 | ST:176, 204. A write that fails in the middle has no test |
| F5 | yes, refuses | KF:41-45 | T/keys_file.rs:72 |
| F6 | yes | `pair/remove.rs:27-55`; `pair.rs`, `ensure_it_reads` before `connect` | T/record.rs:65 |
| F7 | yes | `key/replacement.rs`, `open_new` | T/record.rs:13 follows the advice |
| F8 | yes, with a small gap (N6) | RK:25, 183-185; `doctor/sealing.rs:78` | T/record.rs:42; `an_ssh_ends_at_the_limit_of_its_host` |
| F9 | yes | `record.rs:180`; `doctor/sealing.rs:85` | `doctor_names_the_hosts_with_an_old_key` |
| F10 | not changed, as ordered | – | – |
| F11 | yes: own limit of 8 min, and `--continue` | RK:29, 62-64; `dispatch/host.rs:29` | `a_tunnel_that_opens_retries_its_host`; `host_replace_key.rs:89-93` |
| F12 | yes | SK:66-67, 80-84 | ST:139 |
| F13 | accepted | – | – |
| F14 | yes: descriptor and record change under one lock | `replacement.rs`, `remove_with` | `a_removed_host_does_not_come_back_from_a_run` |
| Decision 2 | yes: ADR D6 text and a 10 min pause | `key_replacement.rs:25, 99, 130` | `a_host_waits_before_it_asks_for_another_run` |
| Fault 1 (proof argv) | seen | – | `host_replace_key.rs:109-113` |
| Fault 2 (line end) | seen | – | ST:192-195 |
| Fault 3 (admin false) | seen | – | T/keys_file.rs:84 |
| Fault 4 (unread file) | seen | – | `a_host_that_does_not_read_is_not_a_removed_one` |

By reading, the two refactor commits change no behaviour. The shell split only moves code and changes visibility. The keygen move keeps the same rule, with other error words.

#### 2. Findings

**N1 (medium). Can lose the way in to a host: yes. Another person's line: no.** RK:126 and `record.rs:154-158`.
- A host proven once is never proven again, and the switch can come weeks later, because one host that is off holds it.
- Case:
  1. `anvil` gets the new line on day 1. `forge` is off.
  2. On day 10 someone cleans `anvil`'s keys file. The two Ralphy lines have the same comment, so they delete one as a duplicate. A configuration tool that restores the file does the same.
  3. On day 20 `forge` comes back. The pointer moves, and `use_new_key` deletes the old key file at once.
  4. `anvil` has only the old line, and nothing here can sign in. The user must add the host again, maybe with a password.
- Smallest fix: before the switch, sign in once with the new key on each host marked `new_line` that this run did not prove. When the host refuses, clear the mark and add the line again. When it does not answer, keep the mark, as the ADR allows. State the rest in the ADR.

**N2 (low). Can lose another person's line, only with two failures at once.** SK:43 and SK:61.
- `if [ $(wc -c < "$t") -ne N ]` lets the script continue when `wc` itself fails: `[` ends with 2, and `if` reads that as "the size is right".
- With a cut connection at the same moment, the cut text goes into the keys file. The hash check does not help, because it looks at the old file.
- Fix: `if ! [ $(wc -c < "$t") -eq N ]; then …refuse`.

**N3 (low). Can damage another person's line, very rare.** SK:46.
- When the line end cannot be written (`echo >> $k` on a full disk) but the next `cat` can, the new line joins a last line that has no end.
- Fix: `echo >> $k || exit 1`.

**N4 (low). Loses no line and no way in; it can leave the old key valid with no message.** RK:273 and `ssh.rs:319-331`.
- A refusal does not always mean that the old key is off. The new key can be accepted from `authorized_keys` while the old key is refused only now. Three causes: its line in another file has `from=` for another address; that file has wrong rights for a moment; the directory service behind `AuthorizedKeysCommand` is down.
- The host is then recorded as clean for good.
- `MaxAuthTries`, a client algorithm list without this key, a ban and a cut connection are handled well: they give "no answer", and the host waits. A server algorithm list without this key gives a refusal, but then the old key cannot sign in either.
- Fix: one sentence in ADR D6. Also test the real `accepts`: its argv and its use of the answer have no automatic test.

**N5 (low). No loss by itself.** SK:66-67.
- When the copy fails, the file name of the good text is only in the daemon log. A later run can find no old line, get a refusal, and record the host as done. Doctor is then silent although the keys file is still damaged.
- On a host that refuses each write but allows the append, every run leaves one more temporary file.
- Fix: keep this failure in the record so doctor names the file, or accept it and write it down.

**N6 (low). No loss.** RK:25-29.
- Hosts are always tried in the same order. Eight hosts that hang use the whole 8 minutes, and the hosts after them are never tried.
- A slow host that always needs more than 60 s waits for ever. The append is kept, so only the proof repeats.
- Fix: start with a host that was not tried in the last run.

**N7 (low, text). No loss.** SK:64.
- A host with no `sha256sum` and no `shasum` says "could not read the keys file again". It is safe, but the reason is wrong.
- Fix: name the missing program.

**N8 (note). No loss.**
- A Windows administrator host whose `sshd_config` does not use the shared file, or a host that reads `authorized_keys2`, waits for ever at step 2. So the old key stays in use on every host. This follows the rule, and the log names the file.

**Looked at and sound:**
- Quoting: no `'` in the `sh` scripts; no `"` or `%` inside the PowerShell scripts.
- Content compare: the hash covers the raw bytes, so CRLF, a BOM, UTF-16 shown by `type`, a banner of the login shell, and a last line with no end are either kept or refused. An empty new text works.
- A linked keys file is followed, and the owner and rights stay. The append sets mode 600, as before.
- Exit code 3 survives the `EXIT` trap. macOS falls back to `shasum`.
- PowerShell constrained language and FIPS mode fail before any change.
- `sshd` holding the file open does not block the write, and the open file stops other writers on Windows.
- A cut connection or a kill before the size check changes nothing. After it, the Unix script ignores the signals.
- Lock order: all code takes KeyLock, then StoreLock. I found no reverse order, no lock taken twice, and no lock held across `ssh`.
- The limits fit together: 60 s is capped by the 8 min limit, which is under the daemon's 10 min.

#### 3. The three points that the fix agent left

1. **`host remove` treats an absent line as removed: no risk for the rule.** A person is present, and no line or way in is lost. The cost is that a key line in another file stays valid, the record drops the host, and doctor is silent. For the other keys it prints nothing (`remove.rs:115-117`). Cheap improvement: say so when such a line was not found.
2. **A run can append to a host removed at that moment: no risk for the rule.** One line of Ralphy's own new key stays on a host that this computer no longer knows. `new_line_is_there` does nothing then, so nobody names the leftover. Acceptable. A check that the descriptor still exists, just before the append, makes it smaller.
3. **A failed append on Windows in the middle has no test: low risk.** By reading, it is right: one unbuffered write, no other writer possible, and `SetLength($n)` takes a part back. A process killed inside the write can leave a part of Ralphy's own line, not of another person's. A cheap partial test is an append with the existing `refuse_writes` helper: the file must not change and the exit code must not be 0. It does not cover a half-written append.

#### 4. Three faults that I doubt the tests catch

1. **No answer counts as a refusal.** `crates/ralphy-cli/src/host/ssh.rs`
   - Replace `answer_to_offer(&out.stderr).with_context(|| {`
   - With `answer_to_offer(&out.stderr).or(Some(false)).with_context(|| {`
   - Effect: a cut connection records the old key as gone.
   - Filter: `-p ralphy-cli -E 'test(host::ssh) | test(replace_key) | test(only_a_sign_in)'`
2. **A failed write is tried again over a damaged file.** `crates/ralphy-cli/src/host/pair/keys_file.rs`
   - Replace `done.code == Some(KEYS_CHANGED),`
   - With `done.code.is_some() || done.code == Some(KEYS_CHANGED),`
   - Effect: the error that names the good text is lost, and Ralphy writes again from the damaged text. The fake host never answers a write with code 1.
   - Filter: `-p ralphy-cli -E 'test(host::pair)'`
3. **Another writer can enter between the comparison and the copy on Windows.** `crates/ralphy-cli/src/host/shell/keys_file.rs`
   - Replace `'ReadWrite', 'Read', 1); try { $h`
   - With `'ReadWrite', 'ReadWrite', 1); try { $h`
   - Effect: the claim "here nothing can write between the two" is false.
   - Filter, on Windows: `-p ralphy-cli -E 'test(host::shell)'`

#### Not checked

- No build, test, script or real `sshd`. The WSL results and the `red:` lines are the fix agent's word.
- Not measured: the Unix gap, a full disk, how a Windows `sshd` ends a script when the connection drops, real macOS, and PowerShell in constrained or FIPS mode.
- ADR-0067 and the documents outside ADR-0110 were not compared line by line. I did not read the fixes to `host/pair/tests.rs` and `host/pair/tests/remove.rs`.
- I did not read the phase F tree, `~/.ralphy` or `~/.ssh`.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| N1 | medium | must-fix | a proof that is weeks old could cost the way in to a host |
| N2 to N7, faults 1 to 3 | low | must-fix | small, and in the same files |
| N8 | note | accepted | the host waits and the log names the file |

## Fixes applied

- `d9f4fd411`: N1 to N7 and the faults. A proof counts for 7 days on a host that does not answer (ADR-0110 D6).
- `39ccb4b42`: one test of the phase that could fail under load.

## Pending

None.
