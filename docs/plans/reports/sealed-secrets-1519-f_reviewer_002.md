pass-with-fixes

# Review 002 of phase F, stage 2 and the fix round

## Reviewer verdict

**Verdict: pass-with-notes.** I found no path where a token is saved for the wrong host, a page starts the flow, a host is asked in a fast loop, a lock deadlocks, or a token is printed. I would fix findings 1 and 2 before the merge, and add the two tests of finding 4. I only read code: no build, no test. No fault below was compiled.

#### 1. The first review

| Finding | State | Test that settles it |
|---|---|---|
| 1 relay reply | answered, `routes/ws_command/vault_from_peer.rs:102` | `src/tests/vault_relay.rs:215`: the old grant is refused, the new one works |
| 2 stop between the vault file and its copy | answered, test and ADR-0092 | `vault/tests/replace_identity.rs:177`, both sides |
| 3 and fault 1, order of the identity writes | answered | same file, `:286` |
| Fault 2, proof ignored | answered, with an injected `proof` | same file, `:304` |
| 4 password change on a full disk | accepted by the order | none |
| 5 and fault 3, timer of the old cookie | answered: a number, no wall clock | `replace_token/tests.rs:83` and `auth/old_cookie_tests.rs` |
| 6 `RALPHY_DAEMON_TOKEN` | answered, `auth/boot.rs` `set_token_from_env`, `serve.rs:122` | `replace_token/tests.rs:102`. It covers `token_now`, not the `announce_peer` call in `serve.rs` |
| 7 comment | answered, `vault/conflict.rs` | none needed |
| ADR-0109 D6, `docs/vault.md`, `CONTEXT.md` | answered | none needed |

| Check | Assertion | Result |
|---|---|---|
| C2.1 | `crates/ralphy-cli/src/host/pair/refresh/tests.rs:121-127`: not printed, both calls use the peer key, descriptor file unchanged, new token saved | proven with a fake `ssh` |
| C2.2 | same file `:133`, through `:105-111` (store unchanged) | proven for another id. An answer with no id is not tested (fault 2) |
| C2.3 | `crates/ralphy-daemon/src/peer/renew/tests.rs:80-93` | proven |

#### 2. Findings of stage 2

**1. Low to medium: `host/pair/refresh.rs:57` and `:68-70`, with `peer/renew.rs` `Turn::Over`. One bad moment ends the readings.**
- Every non-zero exit of `describe` that is not "missing" or "old" ends them. A 401 from another program on the forwarded port also ends them: `describe` then gives the same token.
- Case: another daemon answers 401 on the peer's port while the peer is down. The reading ends with "same token". The peer comes back and replaces its token before this daemon dials it again. The new token is never read until this daemon restarts or the operator adds the host again.
- Fix: for "same token", keep the turn free with the longest wait (10 minutes). These sign-ins succeed, so they cost no ban. For a failed `describe`, stopping is ruling 4 of the plan. If it stays, say in the ADR that any `describe` error counts, not only a store that does not open.

**2. Low to medium: `peer/client/status.rs:84-87`.** The host text is not true while the token is read (see part 4).

**3. Low: a refused sign-in is tried for ever, and the first retry has no wait (`peer/renew.rs`, `wait_after(0)` is zero).**
- Case: the admin of the host removes this computer's key line and changes the token while the tunnel is still open. Sign-ins are refused at about 0, 0, 30, 90, 210 and 450 s: six in 7.5 minutes, then one each 10 minutes. A strict fail2ban rule (5 in 10 minutes) can ban the address.
- A changed or unknown host key follows the same waits, and can cost two connections each time.
- Page reloads, several pages and tunnel drops do not reset the wait.
- The ADR names only "does not answer" and "another version" as failures that wait. It does not name a refused sign-in.
- Fix: let `AuthRefused`, `HostKeyChanged` and `HostKeyUnknown` start at the longest wait, and name them in the ADR.

**4. Low, test gaps on code that looks correct:**
- `peer/client/handshake.rs:40`, `renew::token_accepted(d)`: no test needs this call. Without it, the second rotation of a host is never read.
- `dispatch/host.rs:34` against the clap command in `host.rs`: the daemon test uses a stand-in for `ralphy`, and the CLI test calls the function. Nothing parses the real argv. Fix: one clap parse test.

**5. Low: two more places keep an old descriptor, as the tree poller did.**
- The detail view of a peer's resources (`mux/kinds/machine/detail.rs`, `PeerHold::take`) takes the peer once. `peer/subscription.rs` then retries every 15 s with the refused token. The view stays "disconnected" until it is opened again, or until a meter reader of the same daemon reads the store again (30 s).
- An open preview of a peer file (`preview.rs`, `Scope::Peer`) answers 404 until it is opened again.
- Fix: call `renew::as_stored` before the next dial in both.

**6. Low: `refresh.rs:73-76`, the token has no maximum length.** A hostile host can give a token of many megabytes. It is sealed, and each request then carries it. The host then does not answer 401, so nothing reads again. Only this host's row is damaged. Fix: refuse more than, for example, 512 bytes.

**7. Low: `host/pair.rs:370`, `find_host` matches a name or an id.** A host that names itself with the id of another host can come first in the list. The flow then reads the wrong host. No token crosses, because the id check and the save use the host that was found. But the readings of the right host can end. Fix: match only `daemon_id` in `RefreshToken`.

**8. Nit:** a `describe` error whose text has "not found" is classified as "no Ralphy" (`host/checks.rs:61`). The log then gives a wrong reason, and the readings go on.

##### The worst outcomes you listed
- **Token to the wrong host, or saved for another:** the sign-in uses the destination and host key check of the tunnel. The daemon id must match, and the save compares the whole descriptor and the old token under the store lock. The dial still sends the bearer before it knows who answers on the port, as before this phase.
- **Another field changed:** only the token is written. The descriptor text is written back unchanged.
- **Runs for ever:** each flow ends after 2 minutes with its process tree, one per host.
- **Old token over a new one:** the compare refuses it. A dial in flight with the old token costs no reading.
- **Token in output:** none in stdout, errors, arguments or the debug output of a descriptor.
- **Descriptor lost or cut:** each file is written to a temporary file first, the token before the descriptor.
- **Deadlock:** the compare under the store lock takes no key lock. `is_peer_key` and `store_key::open` take none either.
- **Started by a page:** `refresh-token` is not a `Verb`. A page can only cause a probe, and the wait limits that.
- **WSL or login off:** a peer with no tunnel never starts it. With the login off, the first announcement can now carry the store token instead of the one from the environment. That daemon accepts both.

#### 3. The decisions of the stage 2 report
- **The new token is refused too: stop.** Agree.
- **Another daemon id: stop.** Agree.
- **`describe` fails: stop.** Agree for a store that does not open. It is too wide for every error (finding 1).
- **The same token: stop.** Disagree: wait 10 minutes instead.
- **An accepted token starts them again, and the wait stays.** Agree. This is better than "only a restart", and it works after the operator adds the host again.
- **`kind` in the JSON line, compare under the lock, handshake only, 2 minutes.** Agree.
- **A saved token that does not open is not replaced.** Agree.

#### 4. The text of the host list
It says: "… refused the token. Another daemon may answer on this port, or the token changed. Add the host again."
- It is true only after the readings ended. While Ralphy reads, or waits for the next try, it asks the person for work that is not needed.
- The normal case is short. After the save, the page reads the hosts again by itself, because the descriptor file changed. With a host that does not answer `ssh`, the wrong advice can stay for hours.
- The reason (for example, the store of the host does not open) is only in the log.
- Smallest fix: a field on `Unauthorized` that says if a reading runs or waits. Text: "{environment} has a new access token. Ralphy is reading it." Keep today's text when the readings ended.

#### 5. The 3 faults I doubt most
**1.** `crates/ralphy-daemon/src/peer/client/handshake.rs`, filter `cargo nextest run -p ralphy-daemon -E 'test(renew) or test(handshake)'`. Replace
```
        renew::token_accepted(d);
```
with
```
        let _accepted = || renew::token_accepted(d);
```

**2.** `crates/ralphy-cli/src/host/pair/refresh.rs`, filter `-p ralphy-cli -E 'test(refresh)'`. A daemon with no id is then trusted. Replace
```
    if d.daemon_id.as_deref() != Some(host.daemon_id.as_str()) {
```
with
```
    if d.daemon_id.as_deref().is_some_and(|id| id != host.daemon_id) {
```

**3.** `crates/ralphy-cli/src/host.rs`, filter `-p ralphy-cli -E 'test(refresh) or test(host::) or test(cli::)'`. The whole feature is then dead. Replace
```
    #[command(hide = true)]
    RefreshToken {
```
with
```
    #[command(hide = true, name = "read-token")]
    RefreshToken {
```

A spare: in `crates/ralphy-daemon/src/peer/token.rs`, replace `now == *known` with `now.name == known.name && now.token == known.token` (filter `-p ralphy-cli -E 'test(a_host_that_changed_meanwhile_saves_nothing)'`). A changed destination is then not seen.

#### Not checked
- Any run of a test, a fault, a browser, or a real pair of hosts. `describe --with-token` in an `ssh` session signed in with a key on Windows still needs the check by hand.
- What fail2ban really counts for refused keys.
- The code of phase H, except where stage 2 calls it.
- The gate results of stage 2. I saw only that a daemon suite log ends with 2445 passed.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| 1 to 7 and the faults | medium, low | must-fix | small, and in the files of the stage |
| 8 | nit | accepted | the readings go on; only the reason in the log is wrong |

## Fixes applied

- `9da9d0bb6`: findings 1 to 7 and the faults.

## Pending

- `describe --with-token` in an `ssh` session signed in with a key, on a real Windows host, by hand before the release.
