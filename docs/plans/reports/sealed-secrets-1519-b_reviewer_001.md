# Review 001 of sealed-secrets-1519-b

Final verdict: pass-with-fixes

## Reviewer verdict

### Deep review of phase B (#1521), range 081b04dbc..f1f439416

#### Verdict: pass-with-notes

The crypto, the first sealing and the login policy are sound. I found no path where a secret that fails to open is read as absent, or opens a login, a bind or a step-up.

**Fix or rule on F1 to F4 before the pull request merges.** They break ADR-0109 D5 when the store key itself does not open. No check in the plan covers that case beyond "a named error".

**Fault injection did not run.** The PreToolUse Ralphy guard refused `git worktree add --detach C:/Dev/ralphy/worktrees/sealed-review`: "a worktree outside the project folder is blocked". It also blocks `worktree remove --force`. As you instructed, I argued from the code and mutated nothing. The guard message names `.claude/worktrees/<name>` as an allowed place, if you want to run it there.

I created no files, the tree is clean at HEAD, and I reran no tests. "Green" below comes from the stamps and logs you named.

#### Check table
All paths are under `crates/ralphy-daemon/src/` unless said. Each proof is the test the plan names.

| Id | Assertion that settles it | Result |
|---|---|---|
| C1.1 | `sealed/tests.rs:57-60`: not in clear, owner-only, `opened == VALUE` for every kind | proven |
| C1.2 | `sealed/tests.rs:108`: `matches!(reason, Reason::Damaged)` for every from/to pair | proven |
| C1.3 | `sealed/tests.rs:136,138`: `is_err()` for each flipped byte and each cut (kind recorded) | proven |
| C1.4 | `sealed/tests.rs:153-157`: `OtherStoreKey` and the exact text | proven |
| C1.5 | `sealed/tests.rs:315`: `results == ["false:{kept}", "true:{kept}"]`, two real processes | proven |
| C1.6 | `sealed/tests.rs:352-366`: level `System`, `dpapi` header, key not in the file, changed blob gives `Mechanism(_)` | proven |
| C1.7 | `sealed/tests.rs:323-331`: `owner-only` header, owner-only file, not replaced later | proven |
| C2.1 | `sealed/tests.rs:253-266`: sealed, same file on the second mint, kept when damaged | proven |
| C2.2 | `auth/token/tests.rs`, `an_empty_token_file_is_refused_and_kept`: exact error, file unchanged | proven |
| C2.3 | `auth/boot/tests.rs:41-49`: `unwrap_err()` text and policy still `session`; 3 secrets × 3 policies | proven |
| C2.4 | `vault/tests/keystore.rs`: `old_identity` opens and `read_body(...)` succeeds after `set_aside`; `take_back` too | proven |
| C2.5 | same file: `state == "closed"`, `open_vaults == []`, `BodyError::Closed`, file unchanged, password reopens | proven for a damaged file; not when the store key fails (F1) |
| C3.1 | `sealed/first/tests.rs:152-174`: `is_sealed`, values equal, full record JSON | proven |
| C3.2 | `sealed/first/tests.rs:194-213`: values open after each cut and after the resume; `stops == 23` | proven |
| C3.3 | `sealed/first/tests.rs:228-229`: `Reason::Plain`, file unchanged, also at the next start | proven |
| C3.4 | `sealed/first/tests.rs:280-287`: scratch store keeps the old file; operator store deletes it after the copy | proven |
| C3.5 | `sealed/first/tests.rs:299,303`: `held() == 0`; a later grant still holds | proven |
| C3.6 | `crates/ralphy-daemon/tests/first_sealing.rs:58-67`: 401 with no cookie, 200 with the old one, sealed files, two starts | proven |
| C4.1 | `attention/sealed/tests.rs:33-47`: one request, not dismissable, secret + reason + action | proven |
| C4.2 | `crates/ralphy-cli/src/doctor/sealing/tests.rs:23-41`: level line and closed line | **renderer only**; the real probe loses the failures (F2) |
| C4.3 | `ui-tests/wb-settings-dialog.test.mjs:361`: `protectionLine === line` for each level | proven |
| C4.4 | `crates/ralphy-cli/src/uninstall/tests.rs`: `!key.exists()`, `!sealed.exists()` | proven |

#### Scope, reports, sweep and doors
- **Scope:** every file outside the lists is under `Deviations` with a cause.
- **Reports:** they match the code, except the "one action" claim (F1, F3).
- **Doors:** all honoured except one. "The changelog says it" is not done (F6).
- **Sweep:** "observability" does not hold when the token or the store key fails (F2).

#### Mutations (argued, not run)
1. `auth/boot.rs`: `login_secret` drops `if !needed`. C2.3 fails at its `unwrap_err()`.
2. `sealed.rs:225`: remove the `only_sealed` refusal. `a_recorded_kind_refuses_a_plain_file` and C3.3 fail.
3. `sealed/first.rs:142`: record the kind even with failures. `a_damaged_sealed_file_is_never_sealed_again` fails at tests.rs:257.
4. `routes/api_security/step_up.rs`: back to `.ok().flatten()`. `a_factor_that_does_not_open_refuses_the_step_up` fails.
5. `attention/tick.rs:79`: delete `runs.sealed = ...`. **I expect it to survive.** Every test fills `RunsRead` or calls `keep_standing` itself, and the same holds for `serve.rs:212`. See N1.

The commit bodies already list one red mutation per new test; I did not reproduce them.

#### Findings: defects

**F1. High. A store key that does not open cannot be recovered, and each text tells the operator to do something that fails.**
- **Where:** `sealed.rs:245` (`write` calls `store_key::open(store)?`), `sealed.rs:199-202`, `sealed/secret.rs:108-138`, `sealed/kept.rs:60`, `vault/verbs/open.rs:100`.
- **Scenario:** an administrator resets the Windows password, or the store is copied to a new computer. DPAPI refuses, so every secret is closed.
- **The advised actions all fail:** deleting `daemon-token` and starting again, enrolling again, setting a new password, or typing the vault password. Each one ends in `write`, which returns the store key error.
- **Deleting `store-key` does not help:** the record names kinds, so the result is `Missing` for good.
- **Only way out:** delete `store-key`, `sealing.json` and every sealed file by hand. Nothing says so.
- **Contradicts:** ADR-0109 D5 ("the one action that replaces it", "a vault ... asks for its password") and its Consequences ("signing in, pairing ... opening each vault with its password").
- **Evidence:** `a_lost_store_key_is_an_error_and_is_not_made_again` already asserts that the write fails. I found no recovery in the later phase plans.
- **Fix:** design choice (a command or a documented step that starts the sealed part again). At minimum, correct the texts when the reason is the store key.

**F2. High. `ralphy doctor` says all is well when the token or the store key does not open.**
- **Where:** `ralphy-cli/src/doctor/sealing.rs:52-63` and `ralphy-cli/src/doctor/probe.rs:193`.
- **Cause:** `read_daemon_json` runs `effective_token()?` first. A token that does not open is an error there, and `daemon_closed` turns it into an empty list with a `debug` log line.
- **Scenario:** DPAPI refuses. Doctor prints only "Protected by the system", as ok, because the header still says `dpapi`.
- **Second case:** with require-login, require-token or a network bind, the daemon correctly refuses to start. Then neither the ADE nor doctor names the secret.
- **Related:** `daemon/stop.rs`, `daemon/confirm.rs:124` and `vault/client.rs:99` fail the same way, although a plain loopback daemon accepts any token. `daemon stop` then kills the process instead of asking it to stop, so the consoles are not saved. Phase C decision 4 fixes only part of this.
- **Fix:** mostly mechanical, in the phase's doctor files. Report the token's own `SealedError` as a line, and ask the daemon with no token. The no-daemon case is a small choice.

**F3. Medium. A failed write of `sealing.json` tells the operator to delete good vault identities.**
- **Where:** `sealed/first.rs:142-146` with `sealed.rs:166-172` and `sealed/secret.rs:125-128`.
- **Scenario:** the disk is full, or a scanner blocks the rename, while the vault-identity kind is recorded. `closed` gets `VaultIdentity { id: "" }`.
- **Effect:** `keep_standing` keeps that entry, and no later open can clear it, because no real secret has an empty id. The attention list shows a request that cannot be dismissed: "Delete the files of the vault identities ... then open each vault with its password". Every identity is fine. An operator who forgot the vault password loses access by following it.
- **Fix:** mechanical, in `sealed.rs` / `sealed/`. Keep only failures to open, and log a failure to write.

**F4. Medium. Plain copies stay in `<file>.tmp-<pid>-<n>`. Yes, the first sealing should remove them.**
- **Where:** `owner_only.rs:118-129`; nothing in `sealed/first.rs` or `vault_identities` looks for them.
- **Scenario:** an older daemon was killed between `write_all` and the rename. The clear token or vault identity stays in the store, and a copied backup opens it.
- **Safe way:**
  - Sweep at each start, inside `Sealing` while it holds `StoreLock`, before a kind is recorded. Phase C's kinds then get it too.
  - Look only in the folder of each `Secret::path_in`. Match the exact name plus `.tmp-<digits>-<digits>`; in `vaults`, match `<id>.identity`, `<id>.old.identity` and `peers.grants.json`.
  - Accept regular files only. Never read or adopt the content.
  - Skip files younger than about one minute, for an older binary still writing. This version's writers of these secrets all hold the lock.
  - A failed delete goes to `undone` and stops nothing. The worst race makes one other write fail; the old value stays.
- **Fix:** mechanical, in the stage 3 files.

**F5. Low-medium. Attention requests stay after the operator did the advised action.**
- **Where:** `sealed/kept.rs:95-96` and `vault/keystore.rs:161` (`forget_old`).
- `OldVaultIdentity`: the advice is to delete the file, but only a conflict or a vault open reads that identity again.
- Store key: putting `store-key` back never clears `Subject::StoreKey` or sets the level until a restart, and the text does not say to restart.
- Both contradict "it lasts while the failure lasts".
- **Fix:** mechanical. Recheck the listed entries, or add the restart to the text.

**F6. Low-medium. The changelog does not say that an older Ralphy cannot read the store.**
- **Where:** `changelog.d/1521.md`. The One-way doors section and program decision 8 both require it.
- "Sealed on Windows" is also incomplete: Linux and macOS files are sealed too, with an owner-only key, so a rollback breaks there as well.
- **Fix:** mechanical; mind the 140-character limit.

**F7. Medium. `scripts/update-ralphy.ps1` still depends on plain secrets.**
- **Where:** lines 343-346 read `daemon-token` raw and send it as the bearer. After sealing it is binary. The likely result is an invalid header, so consoles "could not be counted", and a run with no terminal and no `-Yes` stops with exit 1. I did not run it.
- It breaks the phase invariant that no code outside `sealed` reads a listed file.
- `-Rollback`, and the automatic restore after a failed start, put back a binary that cannot read the sealed token. If the policy needs the token, that daemon does not start.
- **Fix:** outside the file lists, and a choice (ask the `ralphy` CLI; warn before a rollback). No later phase plan names this file for a change.

**F8. Low. Values that open but do not parse are reported badly.**
- **Where:** `sealed.rs:129-141`. `open_text` first notes "opened", then "failed", so `since` restarts on each read, against `kept.rs:100-101`.
- `ensure_token_at`, `ensure_seed_at` and `DeviceKey::load_or_create` call `parse_text`, which notes nothing. A device key that is not hex turns device cookies off, and only the log says it.
- **Fix:** mechanical, in the listed files.

#### Risk, not measured
**R1. Adding or refreshing a Windows peer over ssh.** `daemon/describe.rs:113` opens the sealed token inside the ssh session. A key sign-in may have no DPAPI there, and then "add host" fails. Phase F stage 2 uses the same step. The spike did not measure DPAPI over ssh on Windows, so measure it before phase F.

#### What I looked at and found sound
- **Format and keys:** associated data is length-prefixed and covers header, key id, kind and id. The 24-byte nonce is new from the OS for each write. The key is 32 OS bytes.
- **DPAPI:** `UI_FORBIDDEN`, error read at once, output overwritten and freed on every path, no fallback when opening.
- **Crash safety:** sync then rename for each file; the record comes last; the resume opens files that are already sealed.
- **Locking:** the lock covers every write and mint. `pidfile::own_store` also refuses a second daemon on one store. I found no lock-order deadlock in this phase.
- **Leaks:** no secret bytes in errors, logs, replies or Debug output. `StoreKey` has no `Debug`.
- **Operator files:** on Windows no test or scratch store reaches them, because the check uses the known folder. Narrow case on Linux: `HOME` moved, `RALPHY_DAEMON_DIR` unset and `XDG_CONFIG_HOME` set would now delete the real old Telegram config. I found no test that does this.

#### Nice to have
- **N1.** One test through `serve` and `/api/attention` that fails when `tick.rs:79` or `serve.rs:212` is removed.
- **N2.** `sealed/level.rs:1` says Settings takes its words from there, but `wb-settings-dialog.ts` has its own copy.
- **N3.** On unix, sync the folder after `store-key` is renamed.

## Arbiter classification

- F1: defect, needs a design choice: open, answered below.
- F2, F3, F4, F5, F6, F8: defect, mechanical, in scope: must-fix.
- F7: defect, outside the file lists: open, answered below.
- R1: not measured: open, answered below.
- N1: must-fix, because the reviewer expects the mutation to survive. N2, N3: nice-to-have.

## Fixes applied

`988e91a03` fixes F1 to F9 and N1; its body lists the red mutations. `6c4cfdf24` gives a record that does not read its own
way out: delete `sealing.json` only.

## Resolved by the parent

- F1: no new command. Without `store-key` and `sealing.json` the next start makes a new store key, and each secret names its
  own action. Proof: `sealed/tests/way_out.rs`.
- F7: the script sends no bearer for a sealed token, and warns before `-Rollback`.
- F9 (found by the parent in the browser check): the action of a closed secret was cut at two lines in the attention list.
- `ralphy vault` with a token that does not open fails and names the token: a request with no bearer would count as the
  operator's.
- R1: measured before phase F starts.

## Pending

None. Fault injection did not run: the guard of the repo refuses a scratch worktree.
