pass-with-fixes

# Review 001 of phase H (range de9e2288c..51b545691)

## Reviewer verdict

### Review of phase H (#1527), de9e2288c..51b545691

**Verdict: fail.** The design is sound: the record is written before the files, the key lock is never held across an `ssh`, and the pointer checks every known host. All 12 checks have a real assertion. But two defects (F1, F2) can lose an SSH key line or the way in to a host with no person present and no message. Both fixes are small and inside the plan's files.

I read only; I ran nothing. Every finding comes from reading the code. None is reproduced.

#### Checks

The stamp of stage 2 is for tree `83ef7224`, which is the tree of HEAD. Its two full crate suites also ran the C1 tests on that tree.

| Check | Assertion that settles it | Result |
|---|---|---|
| C1.1 | `crates/ralphy-cli/src/host/pair/replace_key/tests.rs:299-301` (key in use is still `BODY`; anvil ready, forge not) | proven, over the fake host |
| C1.2 | same file `:322-330`, `:337` | proven. Stops are only around host commands and the generator, not between two writes of the record |
| C1.3 | `:350-351` | proven |
| C1.4 | `:394-396` | proven |
| C1.5 | `:414-419`, added again `:425` | proven |
| C1.6 | `:437-441` | proven |
| C2.1 | `crates/ralphy-daemon/tests/peer_tunnel/key_replacement.rs:112,117,120` | proven for the first tunnel. A second `ssh` to the same host is not tested |
| C2.2 | `crates/ralphy-cli/src/doctor/sealing/tests.rs:113-116,121-130` | proven |
| C2.3 | `crates/ralphy-daemon/src/peer/key_replacement/tests.rs:74` (panic on a second run) and `:79` | proven |
| C2.4 | `crates/ralphy-cli/src/host/shell/tests/keys_file.rs:88-91` | proven for `WriteKeys` only, not for `AppendKey` (F4). The `sh` script is not proven by this stamp; it ran on Windows |
| C2.5 | `replace_key/tests.rs:376-383`, `pair/new_line.rs:68-71` | proven when the old line is in the file Ralphy reads (see F3) |
| C2.6 | `crates/ralphy-daemon/src/peer/key/existing/tests.rs:303,307,310,325` | proven |

#### Findings

**F1 (high): removing the old line can overwrite another person's change.** `pair/remove.rs:184-193`. `ReadKeys` and `WriteKeys` are two separate `ssh` connections, and the write replaces the whole file with the text read before. The size check covers only what was sent, not whether the file changed in between. Any line added in that gap is lost.
- This is likely to happen with two computers of the same operator and one shared host. When that host comes back, both tunnels come up and both daemons run at the same moment.
- Common result: computer A writes back B's old line that B had just removed. B's record already says "removed", so the copied old key still signs in and doctor is silent.
- Rarer result: A drops B's new line after B proved it. B then moves its pointer and deletes its old key, and B is locked out.
- The race existed in `host remove`, but a person ran that by hand.
- Smallest fix: send the byte size of the text that was read too, and let the host script refuse when the keys file no longer has that size. This also fixes F5. A comparison of content is stronger. Removing the line in one script on the host is better still.

**F2 (high impact, low probability): the proof of the new key can be made by another key.** `crates/ralphy-cli/src/host/ssh.rs:241-244`, with `sign_in` at `:206-213`.
- `IdentitiesOnly=yes` still allows each `IdentityFile` of the operator's SSH config, also through the agent. `proof_argv` stops a shared connection, not this.
- `sign_in` reads `asked` only when `ssh` failed, so any success counts as the proof.
- Case: `sshd` reads the keys from another place (`AuthorizedKeysFile /etc/ssh/keys/%u`). The alias has an `IdentityFile` that works now but did not when the host was added. The new line goes to a file `sshd` ignores, the new key is refused, and the operator's key signs in. The host counts as ready, the pointer moves and the old key is deleted. The tunnel then depends on the operator's agent.
- Smallest fix: in `run_with_key`, on success, require `asked.answered`. `askpass/ssh.rs:76` already says that `ssh` asks for the passphrase only after the host accepted the public half. The new key always has a passphrase and a path that is short enough.

**F3 (medium): no old line found gives a plain line, then "removed".** `pair/new_line.rs:16-18` and `remove.rs:186`.
- Case: the old line is `restrict,from="…"` in `.ssh/authorized_keys2`, which OpenSSH reads by default. Ralphy signs in with the old key, finds no line in `authorized_keys`, and adds a line with no limits. The new key has more rights than the old one.
- Later "line is not on the host" is recorded as `old_line_removed`. The old key still signs in and doctor says nothing.
- The ruling "with no old line it is the plain line" conflicts with "never more rights" here.
- Smallest fix: in `add_new_line`, when the old key signed in and no active line of it was found, return an error. The host then waits and the old key stays.

**F4 (medium): `AppendKey` can still cut or damage the file.** `shell.rs:199-216`.
- Windows: `[IO.File]::WriteAllText($p, $t + …)` empties the file, then writes it all again. A full disk or an ended process loses every line, also in the administrators' file. `ReadAllText` also changes bytes that are not UTF-8. Fix: `[IO.File]::AppendAllText` with only the line break and the new text.
- Unix: a cut connection or a full disk leaves a partial line with no newline. The next Ralphy run adds the newline. A person's `echo key >> authorized_keys` joins the partial line and that key does not work. With two old lines, a cut after the first one makes `grep` find the body, so the second is never added. Fix: read the input first and compare its size, as `WriteKeys` does.
- The commit subject "a keys file is never left cut" is not true for this step.

**F5 (medium): a keys file that is not UTF-8 is rewritten with other bytes.** `ssh.rs:314` and `remove.rs:193`. The report says "no key changes", but the options of another person's line can change: `command="/home/josé/x"` in Latin-1 becomes another path and stops working. Text that the host's shell start files print would also be written into the file. The size check of F1 catches both. Without it, refuse when the text has U+FFFD.

**F6 (medium): a damaged or newer record makes `ralphy host remove` fail.** `remove.rs:40` calls `other_lines`, which returns the read error before anything is done. This worked before the phase. `host add` fails too, at its last step (`replace_key.rs:248`), after it changed the host. Neither message says what to do. Smallest fix for remove: say that the record does not read, then continue with the key in use.

**F7 (medium): the advice for a lost new key stops the replacement for good.** `key/replacement.rs:100-106` says "Delete the file … so Ralphy makes another key". The daemon runs only when the record exists, so after the delete nothing runs again. The forgotten hosts are lost too, and doctor is silent. Fix the text: also run `ralphy host replace-key`.

**F8 (low to medium): one host that never works blocks all the others, and doctor's text is wrong.**
- A host whose line has `command="…"` answers every command with that program. It is "not a Linux, macOS or Windows host" at each run, so the old key stays valid on every host.
- If that program does not end, the run is ended after 10 minutes at the same host each time, and the hosts after it are never tried.
- Doctor says "Ralphy replaces the key when {name} answers", but the host does answer (`doctor/sealing.rs:80`).
- Fix: a time limit for each host, and a text such as "Ralphy could not replace it yet; the log of the daemon says why".

**F9 (low): doctor is silent when a peer file that does not read holds the pointer** (`record.rs:147-158`, `:163`). Every host is ready, the run fails at each start, and doctor names nobody. Fix: `hosts_left` also gives the unread files.

**F10 (low): a removed dead host is named by doctor for good.** Removing a scrapped machine while it does not answer is a normal act. Doctor's only advice is to add it again. The record then also never goes away. This follows the ADR, so a person should decide if they want a way to end it.

**F11 (low): a run outlives the daemon.** Nothing ends the child when the daemon stops, and its 10-minute limit dies with the daemon's thread. A host command that hangs then stays, and each restart can add one more. Also, if that old run finishes and deletes the record between the check at `key_replacement.rs:97` and the child's `begin`, the child starts a whole new replacement. Fix: a hidden flag that only continues a record.

**F12 (low): when the last copy fails, the good copy is deleted.** `shell.rs:228` (trap) and `:238` (`finally`). If the copy into the keys file fails in the middle, the temporary file goes too. Fix: keep it then, and name it in the error.

**F13 (low): `host remove` has new needs on the host.** On Windows, a PowerShell that can call .NET when other lines stay (known, in the report). On Unix, a `.ssh` folder where a new file can be made. Before, a writable keys file was enough.

**F14 (low): a run that works while `host remove` ends** can bring the host back into the record between `host_is_removed` and `forget` (`remove.rs:87-88`). It is then named as forgotten although its lines are gone.

**Looked at and sound:**
- A linked or read-only keys file, CRLF, and rights and owner in `WriteKeys`.
- Commented lines, and quotes and spaces in options.
- Descriptors with the old key path, which are marked when read.
- Hosts with a closed token.
- The daemon's memory of the old passphrase after the pointer moves.
- Two threads asking for a run at the same time.
- A page cannot start a replacement: there is no verb, and with no record nothing runs.
- The start of the daemon is not held.

#### The decisions of the stage 2 report

The report has seven, not four:
1. **No `Verb`: agree.**
2. **A tunnel is up at the first answer of its peer: agree with the signal, not with the texts.** After the start, the dial I found that leads here is `GET /api/fleet`, so mainly an open ADE.
   - With no ADE open, a host that was off waits until the next daemon start.
   - A host whose tunnel stays up while one run failed for a short reason also waits, until that tunnel is made again.
   - A host where `ssh` works but its Ralphy daemon does not run is tried only at a start.
   - This is acceptable under "no timer", but ADR-0110 D6 must say it, and doctor should not promise "when {name} answers".
   - A tunnel that drops often starts a run over all waiting hosts each time. No delay between runs limits this.
3. **A tunnel during a run is looked at after it: agree.** I found no lost request.
4. **A thread of its own: agree**, with F11 as its cost.
5. **End after 10 minutes, by process id: agree**, but add a limit for each host (F8).
6. **One new line for each old line: agree.** See F3 for the case with none.
7. **Doctor names only a host that the next step needs: agree**, with F9.

#### Scope and texts

- The scope is respected. The extra files are consequences and the reports list them. The door (the shape of the record) is kept, except `hosts`, which holds an id and a name; the reason is good.
- No user text cites an ADR or an issue. The changelog and `llms.txt` are fine.
- Texts to correct: F6, F7, F8, and ADR-0110 D6 on when a host is tried again.

#### Four faults that I doubt the tests catch

1. `crates/ralphy-cli/src/host/ssh.rs`: replace `let argv = proof_argv(&self.program, &self.destination, &key.path, command);` with `let argv = peer_key_argv(&self.program, &self.destination, &key.path, command);`. The test reads the function, not its use. It gives a dead-code warning only. Filter: `-p ralphy-cli host::ssh`
2. `crates/ralphy-cli/src/host/shell.rs`: replace `r#"echo; fi; cat; } >> .ssh/authorized_keys; fi"#,` with `r#":; fi; cat; } >> .ssh/authorized_keys; fi"#,`. The new line then joins the last line of another person. Filter: `-p ralphy-cli host::shell`
3. `crates/ralphy-cli/src/host/pair/replace_key.rs`: replace `let admin = is_admin(s)?;` with `let admin = false;`. The new line goes to the wrong file for a Windows administrator; the fake hosts of this flow are all Linux. It gives an unused-import warning only. Filter: `-p ralphy-cli host::pair::replace_key`
4. `crates/ralphy-daemon/src/peer/key/replacement/record.rs`: replace `if known.unread.is_empty() {` with `if true {`. A host whose file does not read for a moment becomes a forgotten host. Filter: `-p ralphy-daemon peer::key::replacement`

#### Not checked

- No test, build or script was run, on Windows, Linux or macOS. No real `sshd` was used.
- Not measured: F2 against a real `ssh`, the length of the gap in F1, a full disk, and how a Windows `sshd` ends a script when the connection drops.
- I did not compare the wording of ADR-0067 and ADR-0072 line by line, nor audit the tests that stage 1 changed in `pair/tests.rs`.
- I did not read the phase F tree, `~/.ralphy` or `~/.ssh`.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| F1, F2 | high | must-fix | a line of another computer lost, and a false proof of the new key |
| F3 to F9, F11, F12, F14 | medium, low | must-fix | small, and in the files of the phase |
| F10 | low | human-required | a removed host that never comes back is named by doctor for good; ADR-0110 D6 says so |
| F13 | note | accepted | the programs that a host needs |
| faults 1 to 4 | - | must-fix | no test saw them |

## Fixes applied

- `fe2c03f41`, after the splits `462ba1ead` and `9459470f7`: every row above that is must-fix.

## Pending

- F10: recommended, a way for the operator to dismiss the row, in its own issue.
- The scripts of the keys file on a real Windows host over `ssh`, and on macOS, by hand before the release.
