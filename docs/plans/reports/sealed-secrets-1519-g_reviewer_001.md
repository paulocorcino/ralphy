pass-with-fixes

# Review 001 of phase G (range e48f44351..474009bdb)

## Reviewer verdict

### Phase G review (`e48f44351..474009bdb`)

**Verdict: pass-with-notes.** I found no path that loses the only peer key in a normal stop or crash. I found no passphrase in an argument, environment variable, log line, error text or temporary file. There are 4 medium findings. I would fix F1 and F4 before you close the phase: both are small. F2 needs a decision, because it is a regression for one group of users. F3 needs a one-line change to ADR-0110 D5.

I only read. I ran no build, no test and no fault. F2 and F3 rest on my knowledge of the OpenSSH source, not on a measurement.

#### Checks
Only the stage 3 stamp is for the tree of HEAD (`e6113992…`). The stamps of stages 1 and 2 are for older trees. The stage 3 run also ran both whole suites on the HEAD tree: daemon 2381 passed, cli 1110 passed. I found the PASS line of all 14 proofs in those logs (`…C3.4-20261225-050225-935.log` and `…proofs-20261225-050505-915.log`).

Paths: `T` = `crates/ralphy-daemon/tests/peer_key.rs`, `E` = `crates/ralphy-daemon/src/peer/key/existing/tests.rs`, `P` = `crates/ralphy-daemon/tests/peer_tunnel/peer_key.rs`, `S` = `crates/ralphy-cli/src/host/ssh/tests.rs`.

| Check | Assertion that settles it | Result |
|---|---|---|
| C1.1 | `T:121` whole `argv.log` equals `-q -t ed25519 -C … -f {path}\n`; the fake adds `leaked` if an argument or variable holds the answer | proven |
| C1.2 | `T:143` `(pointer, files) == (None, [])` for 3 failures; `T:153` `== before` with a pointer already there | proven |
| C1.3 | `T:167` same sealed bytes; `T:181-182` a damaged file, the pointer and the runs are unchanged | proven |
| C1.4 | `T:261` `!public_with("").success()`; `T:264-267` opens with its passphrase, same public half (real `ssh-keygen`) | proven |
| C1.5 | `src/peer/tests/peer_key.rs:39-43` `uses_peer_key`, `identity_file == None` | proven |
| C2.1 | `S:180-184` exact argv with no key and with an operator key | proven |
| C2.2 | `src/peer/askpass/tests.rs:180-184` 8 other prompts and a doubled prompt refused; one answer only | proven |
| C2.3 | `P:103` `asked(2) == [key, key]` after `remove_dir_all(store)` | proven |
| C2.4 | `P:133` `Some(Lost::PeerKey(KeyRefused::Passphrase))`; `P:136` the words | proven |
| C2.5 | `S:207` both argvs contain the same option text; `S:210` each option once | proven |
| C3.1 | `T:234-236` same public line, old file gone, opens only with the passphrase (real `ssh-keygen`) | proven |
| C3.2 | `E:82-86` after a stop at each write; `E:110-111` after 3 kinds of failure | proven |
| C3.3 | `E:125` pointer already moved at each deletion; `E:129-130` both files gone | proven |
| C3.4 | `E:155-161` message, files, bytes, still in use; `T:210-214` the real prompt path | proven |

#### Findings

**F1. Medium. `crates/ralphy-daemon/src/peer/key/keygen.rs:17`: the 60 s limit is longer than the health checks of a restart.**
- The first sealing runs after the port is bound and before the daemon answers HTTP (`serve.rs:106`).
- `ralphy daemon restart` waits 10 s for an answer (`daemon/restart.rs`, `START_TIMEOUT`). When it fails, `scripts/update-ralphy.ps1` puts the previous binary back (line 776).
- Case: a virus scanner holds `ssh-keygen` for more than 10 s at the first start after the update. The script rolls back. The store is already sealed, so the old version cannot read its secrets.
- Fix: a limit of about 5 s for `add_passphrase` only. The old key stays in use and the next start tries again. Generation in `host add` can keep 60 s.

**F2. Medium, a regression that needs a decision. `askpass.rs:89-93`, with `cli/host/ssh.rs:260` and `tunnel/ssh.rs:107`: OpenSSH older than 8.4, started from a terminal.**
- Without `SSH_ASKPASS_REQUIRE`, `ssh` asks for a key passphrase on `/dev/tty` when it can open it. It uses askpass only when there is no controlling terminal. The spike measured only "no terminal". Closing stdin or giving `ssh` its own process group does not remove the terminal.
- Case: on RHEL 8 (8.0) or Ubuntu 20.04 (8.2), the first start encrypts the old key. Then `ralphy host add`, `check` or `remove` in a terminal shows "Enter passphrase for key …" for a passphrase that nobody knows. A daemon started in a terminal can have a stopped `ssh` that still counts as "Running". A daemon under systemd or launchd is not affected, and neither are the flows it starts.
- Fix: start this `ssh` in a new session (`setsid`) on Unix. Or do not encrypt when the client is older than 8.4. At least, add "from a terminal" to the manual check of ADR-0110 D7.

**F3. Medium. `crates/ralphy-daemon/src/peer/askpass/ssh.rs:14-30`: the operator's SSH config can pass the opened key or the passphrase to another program.**
- With `AddKeysToAgent yes`, `ssh` puts the open peer key in the operator's agent. The Windows agent service keeps its keys on disk.
- With `UseKeychain yes` on macOS (a common setting), Apple's `ssh` also stores the passphrase in the login keychain.
- An older version could already put the plain key in the agent. The stored passphrase is new. A copy of only the store still opens nothing. But a holder outside Ralphy keeps the secret, and phase H would leave old keys there.
- Fix: add `AddKeysToAgent=no` to the peer key options, and on macOS `IgnoreUnknown=UseKeychain` with `UseKeychain=no`. D5 fixes the option list, so the ADR changes too, and so do the exact argv tests.

**F4. Medium by effect, low by chance. `crates/ralphy-daemon/src/peer/key/generation.rs:67-77`: a missing pointer makes the sweep delete the only key.**
- `current()` returns `None` when `peer-key.json` does not exist. Every generation is then "unnamed", and the next start deletes the key and its passphrase.
- Case: a partial restore or a cleanup tool loses that one small file. A good key is then deleted for good, and every host must be added again. A damaged pointer is safe: it is an error and nothing is deleted.
- Fix: when there is no pointer and no old key file, `unnamed` returns nothing. A copy in clear exists only while the old key is there, so this leaves no key in clear. An encrypted leftover goes at the first start after a pointer exists.
- `a_generation_that_no_pointer_names_is_deleted` uses a present pointer, so it stays valid. Add one case.

**F5. Low. `existing.rs:111-121`: the old key is deleted with no proof that the passphrase opens the new file.** `check` reads only the header (cipher and public half). `ssh-keygen` ended with 0, so the risk is small, but this is the only key. Fix: one `ssh-keygen -y -f <copy>` through askpass before the pointer moves. It needs one more exact prompt.

**F6. Low. `askpass.rs:169`: no limit on connections.** The listener now lives as long as the daemon, and each connection gets a thread for up to 2 s. Another local account can make many threads. ADR-0072 D11 asks for an explicit cap. Fix: refuse above, for example, 32 open requests.

**F7. Low. `cli/host/ssh.rs:192-196`: a wrong message.**
- `--identity <store>/ssh/peer_ed25519`, or an ADE page that was open during the update, says "the SSH key of Ralphy changed while this command ran: run it again". Running it again fails the same way.
- A `host add` that is running while a daemon start converts the key reports that the host refused the key. A second run works.
- Fix: use the current key when the given path is any generation of the peer key.

**F8. Low. `tunnel/ssh.rs:115`: a `ProxyJump` gets our `SSH_ASKPASS`.** An operator whose desktop askpass opens the key of the jump host loses that tunnel. Add it to ADR-0110 D7, which names only the hostile jump.

**F9. Low, documents.**
- ADR-0110 D4 and D6 do not have the rule for a long path at the first sealing, the key with no `.pub`, or the lock order. Its Compliance section still says "not checked by code yet" for parts that now have tests.
- The ratchet that D3 plans ("no code outside `peer::key` runs `ssh-keygen` on the peer key") does not exist.
- A key that stays in clear because its path is too long is reported only in the daemon log.

##### Looked at, no defect
- **Locks:** `KeyLock` then `StoreLock` everywhere in production; no reverse order, and neither lock is taken twice in one thread. Two daemons on one port: the second fails to bind before it seals.
- **Writes:** the copy is synced before the pointer moves, the pointer is an atomic rename, and the deletions come last. A stop at each point ends with a usable key. A pointer from a newer version deletes nothing.
- **Prompts:** a host cannot produce an accepted prompt; only a hostile jump can, as D7 says. A cut path gets no answer. The nonce is registered before the start and outside the tunnel lock.
- **Platforms:** the first sealing does run on Linux, macOS and WSL here, with an owner-only store key (`mechanism::ORDER` is empty there, and `seal_store` has no platform condition). Your brief says that it does not exist there. So the old key is encrypted there too, and nobody measured `ssh-keygen -p` on macOS. This is why F2 matters.
- **Rollback:** an older Ralphy ignores the mark and its tunnels with the peer key stay down, as the ADR accepts. A host added first during a rollback must be added again after the next update; the log says so.

##### Scope, sweep and doors
Every file outside the lists is explained under `Deviations`. The three doors are built as written. The sweep section holds, with one gap: "a stop leaves the old key in use" is tested, but the call that cleans up in production is not (fault 2).

#### Faults to inject
From reading, I expect **all five to survive**: I found no test that covers them. Each replacement should compile (warnings only), but I did not build them.

1. **The old key is deleted although the new passphrase does not open.** `crates/ralphy-daemon/src/peer/key/existing.rs`
   - Replace:
     ```
             let key = current_key(self.store())
                 .with_context(stays)?
     ```
   - With:
     ```
             drop(current_key(self.store()));
             let key = super::current_key_path(self.store())
                 .map(|p| p.map(|path| super::PeerKey { path, public_line: String::new(), passphrase: None }))
                 .with_context(stays)?
     ```
   - Filter: `cargo nextest run -p ralphy-daemon --locked existing`
2. **The daemon start never sweeps.** `crates/ralphy-daemon/src/sealed/first.rs`. The tests call `key.sweep` from their own `start()` helper, not through `first::run`.
   - Replace `.extend(peer_key.into_iter().flat_map(|key| key.sweep(&lock)));`
   - With `.extend(peer_key.into_iter().filter(|_| false).flat_map(|key| key.sweep(&lock)));`
   - Filter: `cargo nextest run -p ralphy-daemon --locked -E 'test(first) | test(existing) | binary(peer_key)'`
3. **The host commands treat the peer key as an operator key**, so `ssh` gets `BatchMode=yes` and no passphrase. `crates/ralphy-cli/src/host/ssh.rs`. The tests use a fake `HostShell`, never `Ssh::run`.
   - Replace `if is_peer_key(&store, path) {`
   - With `if path.as_os_str().is_empty() && is_peer_key(&store, path) {`
   - Filter: `cargo nextest run -p ralphy-cli --locked host::`
4. **A refused passphrase on a host found by name is reported as "no answer".** `crates/ralphy-daemon/src/peer/tunnel/backoff.rs`
   - Replace `if exit.key_refused.is_some() {`
   - With `if exit.key_refused.is_some() && exit.answered {`
   - Filter: `cargo nextest run -p ralphy-daemon --locked -E 'test(tunnel) | binary(peer_tunnel)'`
5. **A new key that does not open stops tunnels that could use the key in memory.** `crates/ralphy-daemon/src/peer/tunnel/peer_key.rs`, in the arm `(Err(e), Some(key))`
   - Replace the `Ok(key)` that follows the `tracing::warn!` in that arm (the text `);\n                Ok(key)\n            }\n            (Err(e), None)`)
   - With `drop(key);\n                Err(e)` in the same place
   - Filter: `cargo nextest run -p ralphy-daemon --locked --test peer_tunnel`

For each survivor, the missing test is the finding. Faults 1 and 3 matter most: 1 guards the only key, and 3 guards every `ralphy host` command that signs in with the peer key. `host/probe.rs` has the same gap as 3.

#### Not checked
- Any run on this machine: no build, no test, no fault, no real `ssh` or `sshd`.
- The behaviour in F2 and F3 on a real OpenSSH older than 8.4, on macOS, or with the Windows agent.
- `ssh-keygen -p` on macOS and on OpenSSH 8.9 (stage 3 measured 9.5 and 10.0 only).
- The final gates: they were still running while I read.
- Phases B and C, except the parts of `sealed` that this phase calls.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| F1, F2, F3, F4 | medium | must-fix | a rollback that nobody asked for, a question with no answer, a copy of the key outside Ralphy, and the only key |
| F5, F6, F7, F9 | low | must-fix | small, and in the scope of the phase |
| F8 | low | must-fix | a limit that ADR-0110 D7 must name |
| faults 1 to 5 | - | must-fix | no test saw them |

## Fixes applied

- `2cfdb38fd`: F1 to F9, one test for each fault, and the clone and the messages that the final gates refused.

## Pending

- macOS: the new session, `UseKeychain=no` and `ssh-keygen -p` are measured on a Mac before the release.
