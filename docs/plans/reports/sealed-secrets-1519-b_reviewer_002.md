# Review 002 of sealed-secrets-1519-b (second pass)

Final verdict: fail

## Reviewer verdict

### Second-pass review of phase B (#1521), f1f439416..6c4cfdf24

#### Verdict: fail
Two High defects, both on daemons that require a login. Following the printed advice either loops for good (R1) or removes the login (R2). The rest of the fix round is good. R1 needs a small choice and R2 a few lines.

**No mutation ran.** The guard also refused `git worktree add --detach C:/Dev/ralphy/.claude/worktrees/sealed-review HEAD` ("a worktree outside the project folder is blocked"). As you instructed, I looked for no other way. I ran no cargo command, so I did not wait for the `.done` file. The tree is clean at 6c4cfdf24 and no scratch worktree exists. R1 and R2 are argued from the code; an existing test pins the policy result behind R2.

#### New defects

##### R1. High. The F1 way out does not work when the login is required
- **Where:** `crates/ralphy-cli/src/daemon.rs:212` calls `shared_host::check_login_ready` before the daemon runs. That opens the TOTP seed (`shared_host.rs:218-228`). The first sealing, which makes the new store key, runs only later (`crates/ralphy-daemon/src/serve.rs:201-211`).
- **Scenario:** require-login is on (every shared host) and DPAPI refuses the store key.
  1. The operator deletes `store-key` and `sealing.json` and starts the daemon, as told.
  2. The seed is still a sealed file, so `check_login_ready` fails with "the authenticator seed cannot be used: the store key is missing".
  3. The process exits, so no new store key is ever made.
  4. `ralphy doctor` then prints the store key advice again: delete the same two files. This loops.
- **Nothing names the file to delete.** The start error carries no action, because `SealedError`'s Display has none. Doctor adds only the token.
- **The next step has the same hole.** Once a new store key exists, a closed seed or password hash stops the start under any policy that needs login secrets (`boot.rs:119-129`), and nothing names its action.
- **Why the test misses it:** `sealed/tests/way_out.rs` calls `first::run` directly and never sets the require-login marker.
- **Fix:** a small choice.
  - Order: run the first sealing before the check, or let the check ask only whether the seed file exists. `boot` still refuses a seed that does not open.
  - Action: print `advice()` in the start error, or let doctor open each login secret itself.
  - Extend the test with require-login on.

##### R2. High. The advice for a damaged daemon token turns the login off
- **Where:** the text is in `sealed/secret.rs:125` ("Stop the daemon, delete the file daemon-token ..., and start it again"). The effect is at `auth/policy.rs:335-347`.
- **Scenario:** a loopback daemon with require-login, a good seed and a dev tunnel in front. `daemon-token` is damaged, or was sealed with another store key.
  1. The daemon correctly refuses to start, and doctor prints the text above.
  2. The operator follows it. `login_ready` passes, because the seed is armed.
  3. `token_at_boot` returns `None`. On a loopback start only the `--peer-store` announce mints a token (`serve/peers.rs:167`).
  4. The policy is computed from (login on, no token, seed) and becomes `Localhost`, so every request is accepted.
- **No other gate or warning:** `login_lacks_seed` is false, so the setup gate does not hold, and no log line says the login is off.
- **Evidence:** `compute_policy_gates_loopback_only_when_opted_in` (`auth/policy/tests.rs:112-131`) asserts exactly this result and calls it "transient". After this advice it lasts until something mints a token and the policy is rebuilt.
- **Origin:** the policy rule is older than this phase. This phase is what sends the operator into it. The R1 way out also passes through this step.
- **Fix:** mechanical. When require-login is on and the seed is armed, open or mint the token before the policy is computed. It mints only when the file is absent. Test: a store with the marker and a seed but no token must boot to `session`.

##### R3. Low. `scripts/update-ralphy.ps1:181` needs PowerShell 7.3
- `Stream.ReadAtLeast` came with .NET 7. The script says `#Requires -Version 7.2`, which runs on .NET 6.
- On 7.2, `-Rollback` and any run without `-Yes` would stop with a missing-method error once a secret file exists.
- I ran a copy of only this function on a temporary folder with 7.6.11: the sealed, short, empty, plain and missing cases are all correct. I did not run the script, and I had no 7.2 to test on.
- **Fix:** mechanical. Loop over `Read`, or raise the required version.

##### R4. Low. Wrong advice when the record does not read and `store-key` is missing too
- `sealed.rs:197-202` reports `Record` first, so the text is "delete sealing.json ... Keep the file store-key", although there is no such file.
- **Scenario:** a partly restored store. Following the text makes a new store key, and each secret then asks to be deleted. Nobody says that putting `store-key` back from a backup would have opened them all.
- **Fix:** mechanical. Say "put store-key back from a backup first" when the file is absent.

#### F1 to F9 and N1
Paths are under `crates/ralphy-daemon/src/` unless said.

| Item | Settled? | Where and what asserts it |
|---|---|---|
| F1 | **Partly** | Works with no required login: `sealed/tests/way_out.rs:60-114` (writes fail before; each of the five secrets is replaced after). Text order and single entry: `kept/tests.rs:55-82`. Unreadable record: `way_out.rs:117-136`, `kept/tests.rs:87`. Fails with require-login: R1. `llms.txt:163-166` repeats the same way out |
| F2 | **For the token, yes** | `ralphy-cli/src/doctor/sealing.rs:54-65`; `ralphy-cli/tests/verbs/doctor.rs:131` (no daemon) and `:137` (daemon, no bearer sent). A closed seed or password hash that stops the daemon is still not named: R1 |
| F2, vault ruling | Yes | `ralphy-cli/src/vault/client.rs:100` with `daemon/bearer.rs:64-69`; test `a_request_that_needs_the_token_fails_without_it` |
| F3 | Yes | `sealed/first.rs:154-176`, `kept.rs:92`; `a_record_that_cannot_be_written_closes_no_secret` (`closed` is empty, `undone` names the kind), `a_store_that_cannot_be_written_is_not_listed` |
| F4 | Yes | `sealed/leftover.rs`, called at `first.rs:90` under the lock and before the store key opens; four tests: old, young, near name, folder |
| F5 | Yes | `advice.rs:44-47`, `secret.rs:125`; `an_old_vault_identity_asks_for_a_start` and the text test of F1 |
| F6 | Yes | `changelog.d/1521.md:5`, under 140 characters, no "on Windows" |
| F7 | Yes, apart from R3 | `scripts/update-ralphy.ps1:176-190, 342, 365`; no automatic test |
| F8 | Yes | `sealed.rs:59-71, 107-148`; `a_value_that_does_not_read_is_listed_once_from_its_first_time` |
| F9 | Yes | `assets/ui/styles/02-rail-sidebar.css:176`, `docs/DESIGN-SYSTEM.md`; the UI test pins the CSS text, not a real layout |
| N1 | Yes | `crates/ralphy-daemon/tests/first_sealing.rs:87`: only `keep_standing` finds `vaults/a.old.identity`, and only the tick lists it. The commit records red for both mutations |

#### Mutations: argued, none run
| Mutation | Test I expect to fail |
|---|---|
| `auth/boot.rs:181`: drop `if !needed` | `a_seed_that_does_not_open_keeps_the_login`, at its `unwrap_err()` |
| `sealed.rs:227`: drop the only-sealed refusal | `a_store_key_that_does_not_open_has_a_way_out`, last assertion (`Reason::Plain`) |
| `sealed/first.rs:151`: record the kind despite a failure | `a_damaged_sealed_file_is_never_sealed_again` (`get("daemon-token").is_none()`) |
| `step_up.rs:79` and `:113`: read a closed factor as absent | `a_factor_that_does_not_open_refuses_the_step_up` |
| `serve.rs:212`: remove `keep_standing` | `a_secret_that_does_not_open_is_in_the_attention_reply` (first pass expected this to survive) |

#### Checked in the fix diff and found sound
- **Sweep:** exact names only, 32-hex vault ids, no links or folders, and a file with a future date stays. It cannot match a live secret, `store-key` or `sealing.json`.
- **Requests with no bearer:** a daemon that needs the token still answers 401. On an open loopback daemon the caller already had that access. `ralphy vault` always sends a bearer or fails.
- **Leaks:** no secret bytes in the new errors, warnings, advice texts or script output.
- **Crash safety:** the split into `Closed` and `Unwritten` keeps the order: file, check, then record.
- **Unreadable record:** deleting only `sealing.json` runs the one-time steps again, which is harmless.

#### Nice to have
- With a broken store key and a running daemon, doctor prints the same long action twice: once for the token, once for the store key.
- `llms.txt` no longer lists the three protection-level phrases that doctor prints.
- One `red:` line of 988e91a03 names a test by its old name (`an_unreadable_record_does_not_ask_to_delete_the_store_key`).

## Arbiter classification

- R1: defect, small choice: human-required. Confirmed in `crates/ralphy-cli/src/daemon.rs` (`check_login_ready` before serve).
- R2: defect, mechanical, but it changes when the login applies: human-required. Confirmed in `auth/policy.rs`
  (`_ => Ok(AuthPolicy::Localhost)` with login on, a seed and no token).
- R3, R4: defect, mechanical, in scope: must-fix, held with the halt.

## Fixes applied

None. The plan allows one fix round, and it was used.

## Resolved by the parent

None.

## Pending

- R1 and R2. Criterion: a high-risk change (security). Decision asked: a second fix round. Recommendation: yes. R1: run the
  first sealing before the login check, and print the action in the start error. R2: with the login on, open or mint the
  token before the policy is computed, and never start open when the login is on.
