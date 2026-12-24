# Review 004 of sealed-secrets-1519-b (short pass, on 976afb3fe only)

Final verdict: pass-with-fixes

## Reviewer verdict

### Review of 976afb3fe (#1521)

#### Verdict: pass-with-notes
In the daemon the rule holds: I found no ordinary path where the login is on and a stranger is served. F3 is the one rare exception, and it needs a file error. F1 and F2 are normal-use problems around the new behaviour. Both have small fixes, and I recommend them before the merge.

I only read the code: no cargo, no tests run, no file changed. The tree is clean. Paths are relative to `crates/ralphy-daemon/` unless noted.

#### Answers

**1. Is a stranger served with the login on?** Not on loopback or a network bind, with one rare exception (F3).
- **Coverage:** the guard wraps every route, upgrade and fallback (`src/routes.rs`, `require_auth_with_setup`).
- **Seed gone, setup done:** `rebuild_in` refuses before it swaps, so the live `Session` stays (`src/auth/boot.rs`, `lacks_seed` bail). A restart is refused by `check_login_ready` (`crates/ralphy-cli/src/daemon.rs:212`).
- **Section 4, cases 1 and 2:** the console setup now ends in `Session` (`src/routes/guard/setup_gate.rs:39-50`). `finish` with no seed gives 409 (`src/routes/api_setup.rs:225`). `dismiss` is not reachable on the gate.
- **Section 4, case 3:** a revoke turns the login off, so "on" never means open.
- **Older, by design:** a page socket opened before the login was turned on stays connected. Only a new `channel.open` checks the login again (`src/mux/socket.rs`, the comment on `Login`; `src/mux/socket/read.rs:179`).

**2. Is an operator locked out?**

| Case | Result |
|---|---|
| Setup in the ADE, login off | Unchanged. `holds` returns at its first line and nothing is rebuilt. |
| Setup in the ADE on the gate, from step 2 | Works. The confirm arms the seed before `finish`, so there is no 409. |
| Setup in the console under a running daemon | Works. The next request rebuilds to `Session`. |
| Cancelled enrolment | Works. There is no live seed, so the login stays on. |
| Login on and off, restart, dismiss | Works. |
| Remove the app and add it again | No lock-out, but the UI then says the login is on while it is off: **F1** |
| Shared host installed after step 2 was skipped | The browser setup cannot be finished: **F2** |

**3. The rebuild inside `holds`.**
- **Deadlock:** none. The policy write lock is held only for the swap. `StoreLock` is not reentrant, but no path takes it twice.
- **Blocking:** `guard` calls `holds` on the async runtime, so a rebuild there does file reads and may open the store key. If it must mint the token, it waits on `sealed.lock` with no time limit. This only happens while `login_lacks_seed` is true and the setup is done, and one successful rebuild ends it.
- **Denial of service:** if that rebuild keeps failing, every request, with no login needed, repeats the reads and writes one warning line. An example is a console setup that leaves an old password that does not open. It stays closed, and the state is rare. Low, no change required.
- **Race:** rebuilds are not serialized, so a slow one could write an older policy over a newer one. That was already possible, but parallel page requests can now start several. In the new path they all read the same store and give the same result, and a rebuild that finds no seed after the setup is refused. I found no concrete opening. A mutex around `rebuild_in` would remove the question.

**4. Partial failures of the revoke.**
- **The marker cannot be removed:** safe. Nothing changed, and the seed and login stay.
- **The marker is removed and a later delete fails:** not fully safe, see **F4**.

**5. Texts.**
- **Advice for `Read`, `UnknownFormat` and `Write`:** true. The value is no longer the first thing to delete, and a failed write no longer names a delete.
- **ADR-0032 §E:** true. `ralphy daemon setup` does mint a new seed after the file is deleted.
- **ADR-0032 §A:** true in its conclusion, not exact in one part. "A seed that is gone in any other way keeps the live policy" does not hold while the first-run setup is pending: there the policy becomes `Localhost` and the setup gate closes the daemon. Add "or, while the setup is pending, the setup gate takes over".
- **Stale comment:** the header of `setup_gate.rs` still says the gate ends when "the setup is done". It now ends only when the seed is armed or the login is off.

#### Findings

**F1. Medium, mechanical. After "Remove the app" the Security dialog says the login is on while the daemon is open.**
- **Where:** `assets/ui/wb-security-dialog.ts`, `revokeTotp`, with `loginOn` and `loginForced` in `assets/ui/wb-security-login.ts`.
- **Scenario:**
  1. Loopback, login on, the page has policy `session`. The operator removes the app and the daemon becomes `Localhost`.
  2. The page sets `requireLogin: false` but never reads the policy again, so `policy` stays `session`.
  3. `loginForced` is now true. The card says "Ralphy is open to the network, so every browser must log in with the code", "Log in with a code" looks pressed, and "No login" is locked.
  4. The operator adds the app again. The login stays off, and a click on "Log in with a code" does nothing because `chooseLogin` returns early.
  5. This lasts until the page is reloaded. Opening the dialog again does not correct it, because `openSecurity` does not read the policy.
- **Why this commit matters:** the stale policy is older. But before, the marker survived the revoke, so adding the app again really turned the login on. Now the operator can believe in a login that does not exist.
- **Fix:** call `connection.probeSession()` after a successful revoke, as `afterRequireLogin` does. Add a UI test: remove, then add again, shows "No login" and can turn the login on.

**F2. Medium, mechanical. On the gate, a setup whose security step was skipped earlier can never be finished in the browser.**
- **Where:** `assets/ui/wb-setup.ts`, `showState` and `refused`; `assets/ui/wb-setup-steps.ts`, `firstOpenStep` and `backShown`.
- **Scenario:**
  1. The operator runs the daemon, chooses "No login" in step 2 (saved as `skipped`), and leaves the setup pending.
  2. They run `ralphy daemon install` on a shared host. It turns the login on (`crates/ralphy-cli/src/daemon/first_start/install_port.rs:97`), and the daemon restarts on the gate.
  3. The page opens at step 3 or 4. Back is hidden on step 3 on the gate, so step 2 cannot be reached.
  4. The last step posts `finish` and gets the new 409. `refused` treats every 409 as "already done" and closes the page. The text "add the authenticator app first" is never shown, and a reload repeats the same thing.
- **Before this commit:** `finish` succeeded. On loopback that left the daemon open, so the refusal itself is right. The way out is `ralphy daemon setup` on the console, but nothing on the page says so.
- **Fix:** when `gate` is true, open at step 2 at the latest: `Math.min(2, firstOpenStep(state))`. Also show the body of a 409 that has one: the "done" 409 of `setup_done()` has an empty body.

**F3. Low, mechanical. Turning the login on can still answer "ok" when the rebuild fails for another reason.**
- **Where:** `apply_auth_change` (`src/routes/api_security.rs:345`) only logs the error; `security_require_login_route` then answers 200.
- **Scenario:** loopback, open. The seed, password and token open, and the marker is written. Then `rebuild` fails on another read: `daemon-revoked-logins` or `daemon-require-token` cannot be read, or a second read of a secret fails because another program holds the file. The live policy stays `Localhost` and the reply is `{"ok":true}`. This is the rest of the old F1; the password case is fixed.
- **Fix:** in this route, return the rebuild error, and remove the marker again when enabling failed.

**F4. Low, mechanical. A revoke that fails halfway says "refused", but the login is off after the next restart.**
- **Where:** `src/routes/api_security/store.rs`, `revoke_totp_at`; `src/routes/api_security.rs`, the `Err` arm of `security_totp_revoke_route`.
- **Scenario:** the marker is removed, then deleting `daemon-totp` fails, for example because another program holds the file on Windows. The reply is 500 and the dialog shows "The daemon refused (500)". The live policy is still `Session`, so all looks unchanged. After a restart on loopback the daemon is open. If the seed was deleted and a later delete failed, the removed authenticator also works until that restart.
- **Mitigation:** the operator gave a fresh code to remove the factor, so no attacker gains this alone.
- **Fix:** if the seed delete fails, write the marker again. If only a later delete fails, still call `apply_auth_change(state, true)`.

**Note, no severity.** The new password check answers 400 with a reason, but the Security dialog shows only "The daemon refused (400)." (`noteLoginRefusal` in `wb-security-login.ts`). The setup page does get the error text back from the daemon, so I would show it in the dialog too.

## Arbiter classification

- F1, F2, F3, F4: defect, mechanical, in scope: must-fix.
- The 400 text in the Security dialog, the ADR-0032 sentence and the stale comment: fixed with them.
- A lock around `rebuild_in`: not done; the reviewer found no concrete opening.

## Fixes applied

The commit "the pages and the settings follow the required login (#1521)" fixes F1 to F4; its body lists the red mutations.

## Resolved by the parent

None.

## Pending

None.
