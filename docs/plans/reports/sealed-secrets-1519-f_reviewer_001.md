pass-with-fixes

# Review 001 of phase F, stages 1 and 3 (range 43971a3ca..1cc0057a6, before the rebase on phase H)

## Reviewer verdict

**Verdict: pass-with-notes.** I found no path to a vault that nothing opens, no lock-out of the operator, no login loop and no deadlock. The one defect I would fix before the merge is the relay reply (finding 1). I only read code: I ran no build and no test. Both `.verified` stamps are all PASS.

#### Checks

| Check | Assertion that settles it | Result |
|---|---|---|
| C1.1 | `crates/ralphy-daemon/tests/token_replacement.rs:142` (`authed`), `:145-150` (new token; same login, `iat` and kind), `:152-153` (new cookie works, replaced once) | proven |
| C1.2 | same file `:173`, `:176`, `:179` (each of the 8 new cookies still works) | proven |
| C1.3 | same file `:191` (401), `:192` (no cookie), `:193-195`. The 60 s: `src/routes/guard/replace_token/tests.rs`, `the_old_cookie_works_for_60_seconds` | proven |
| C1.4 | same file `:211`, `:213`, `:214` (file bytes unchanged) | proven |
| C1.5 | `src/serve/peers.rs:270-271` (descriptor has the new token within 2 s) | proven |
| C3.1 | `src/vault/tests/replace_identity.rs:124-131` | proven |
| C3.2 | same file `:144`, `:146-147` | proven |
| C3.3 | same file `:166-171`, for three stop points | proven for those three; two gaps, findings 2 and 3 |
| C3.4 | `src/vault/tests/header.rs`, `every_header_version_opens`: `starts_with(HEADER_V3)`, body equality, `identity_was_replaced(bytes) == replaced` | proven |
| C3.5 | `replace_identity.rs:192-201` | proven |

#### Findings

**1. Medium: `src/routes/ws_command/vault_from_peer.rs:102`, `Relayed::reply`.**
- Case: the main daemon has a live grant. The operator answers the 14-day check. The peer replaces the identity and ends the grants. The reply still says `granted: true` and carries no grant, so the next verb gets `vault-password-again`.
- Fix: the swap in the answer to question 4, plus a test.

**2. Low: `src/vault/capture/vault_file.rs`, `replace_kept`. One stop point is not covered.**
- Case: the daemon stops after the rename of the vault file and before `keep_last`. The state is then `changed`, not `open`. No capture runs until the operator picks a side.
- Nothing is lost: picking `disk` opens with the new identity, and picking `saved` opens through `take_back`.
- The gap exists for every vault write already. But the ADR-0092 amendment says "the next read keeps that one", and step 3 of the C3.3 test uses `write_over`, which does both writes.
- Fix: say it in the ADR and add this stop to the test.

**3. Low (test gap on the most important order): `src/vault/keystore.rs:72-81`, `KeyStore::replace`.**
- The code is correct: old identity set aside first, then the new one kept. No test pins that order, because the C3.3 test simulates the stop by calling `replace` with chosen values.
- In the wrong order, a stop would leave a vault that only the password opens.

**4. Low: `src/vault/capture/vault_file.rs:189-205`, `write_or_undo`, during a password change on a full disk.**
- Case: the vault file is written, its copy fails, and writing back fails too. The change is refused, but the file on the disk is locked with the new password.
- The operator knows both passwords, and the saved copy has the old one, so nothing is lost. I would accept it.

**5. Low: `src/auth/session.rs:244`, `forget_old_cookie`.**
- The only timer compares wall-clock times. If the system clock steps back in those 60 s, the timer erases nothing. The old cookie then works longer by the size of the step, and the old token stays in memory until the restart.
- Fix: let the timer erase the entry without comparing times.

**6. Low: a token given in `RALPHY_DAEMON_TOKEN` that differs from the one in the store.**
- `credentials_in` (`src/auth/boot.rs`) uses the token of the store, and `from_env` stops its replacement. So the token in use is Ralphy's own and is never replaced. The first announcement also carries the wrong token. Stage 1 reported that second half.

**7. Nit:** the doc comment of `conflict::opened` (`src/vault/conflict.rs`) is wrapped badly.

#### The worst outcomes you listed

- **Vault that nothing opens:** the file always holds an identity locked by a password that the operator typed.
  - A `git checkout` or merge in the middle is caught by `still_holds`, and the old identity comes back.
  - A read-only file or a refused rename is undone.
  - A write by another daemon gives `changed`.
- **Identity lost too early:** the old one is deleted only after the vault file was opened again with the password, or after a later read opened with the kept identity.
- **Locks:** the order is typed password, vault writes, relay grants, store lock. For the token it is `changing`, then the store lock. I found no inverse order.
- **Login loop:** the token is replaced once per start. If the record cannot be written, the next start replaces it again, so the other browsers sign in once more per start.
- **Old cookie:** it works for that one login only. A revoke or a logout ends it at once. The security dialog raises the session epoch, which ends it too.
- **Secrets:** I found none in a log, an error or an argument.
- **Older Ralphy:** `has_header` and `split` refuse version 3. It cannot open the vault, create over it or install it. Its operator can still pick `saved`, which puts the old file back, as with any outside change.

**Who can keep the old token:**
- CLI on the same machine: reads the store on each command, so it is fine.
- WSL daemon: writes a new descriptor at once, and its main daemon reads that file again. Fine.
- Service worker: uses the same cookies as the page. Fine.
- Main daemon with a tunnel to the peer: refused until **stage 2**.
- `ralphy daemon rotate-token`: causes one more replacement. **Stage 2** covers it (its ruling 5).
- A main daemon that is not updated, and scripts with a copied token: refused until the host is added again or the token is copied again. Stage 2 cannot fix this, and the changelog does not say it.

#### The decisions of the stage 3 report (it lists seven)

- **New vault keeps version 2:** acceptable. The reason is weak: a new vault becomes version 3 at the next typed password anyway, with little security gain.
- **The 14-day check also replaces (your number 1):** agree. Without it, a vault open on its only host would keep the old identity for good, and D6 says "for another reason". The cost is about 3 s more, once, and other hosts close sooner. The D6 row of ADR-0109 names only two examples; add "the password check".
- **Version 3 keeps its identity on a password change:** agree.
- **No replacement without a store key:** agree.
- **A stop needs no password:** agree, except the window in finding 2.
- **The relay grants end before the write (your number 5):** agree. In the other order, a failure to end them could not be tried again, because version 3 is already written. The cost is one more password after a failed write.
- **Git cannot say if there is a conflict, so the identity stays:** agree.

#### The noticed item in `Relayed::reply`

The claim is **true**. `granted` is read before the verb runs. With a live grant, `||` never calls `grant_made`, but `replace_identity` ended all grants in between. The main daemon then sends the dead grant, is refused and forgets it.

The swap `self.grant_made(&root, &mut reply) || granted` is **correct and safe**. `grant_made` makes a grant only for `create`, `open` and `check`, with an ok reply and not `right: false`.

Two small effects:
- Each right password from a relay now adds a grant. At most 16 are kept, so after many checks the oldest grant of another main daemon can drop out. That daemon then asks for the password.
- If making the new grant fails after a replacement, the reply still says `granted: true`. This is as today, and it is logged.

#### The 3 faults I doubt most

**1.** `crates/ralphy-daemon/src/vault/keystore.rs`, filter `replace_identity`. I expect it to survive. Replace
```
        self.write_identity(&Secret::OldVaultIdentity { id: id.clone() }, old)?;
        self.write_identity(&Secret::VaultIdentity { id }, new)
```
with
```
        self.write_identity(&Secret::VaultIdentity { id: id.clone() }, new)?;
        self.write_identity(&Secret::OldVaultIdentity { id }, old)
```

**2.** `crates/ralphy-daemon/src/vault/capture/vault_file.rs`, filter `replace_identity`. I expect it to survive: the proof that the file opens is then ignored. Replace
```
    opens_again(checkout, password)?;
```
with
```
    let _proved = opens_again(checkout, password);
```

**3.** `crates/ralphy-daemon/src/routes/guard/replace_token.rs`, filter `replace_token`. I expect it to survive: the old token then stays in memory. The test calls `forget_old_cookie` itself, never through the timer. Replace
```
                state.forget_old_cookie(now_unix());
```
with
```
                state.forget_old_cookie(0);
```

I did not compile these replacements.

#### Not checked

- Any run of a test, a fault or a browser, and any real pair of hosts or WSL.
- `a_vault_that_cannot_be_written_keeps_its_identity` runs on Windows only, so the Linux suite of a pull request does not cover the refused write.
- Loss of power on Linux: the renames are not followed by a sync of the folder. The password still opens the vault in that case.
- Stage 2, the outer tree and the UI text.

## Arbiter classification

| Finding | Severity | Class | Reason |
|---|---|---|---|
| 1, 2, 3, 5, 6, 7 and the faults | medium, low | must-fix | small, and in the files of the phase |
| 4 | low | accepted | a password change on a full disk keeps the old password |

## Fixes applied

- `b2533fb18`: every row above that is must-fix.

## Pending

None.
