# Review 003 of sealed-secrets-1519-b (third pass, on 7853d2698)

Final verdict: pass-with-fixes

The operator approved a second fix round after review 002, and then asked for the older gap of the required login to be
closed too.

## Reviewer verdict

### Third-pass review of 7853d2698 (phase B, #1521)

#### Verdict: pass-with-notes
R1 to R4 and the clone are settled, and the commit opens no new way in. There is one Medium defect in the "rebuild while the daemon runs" cell. It is older than this commit, but the phase makes it easier to reach. I recommend the small fix before the merge. The other findings are Low.

I read the code only: no cargo command, no jscpd run, no test run. The tree is clean.

#### 1. R1 to R4 and the clone

| Item | Settled | Code | Assertion |
|---|---|---|---|
| R1, order | Yes | `ralphy-cli/src/daemon/shared_host.rs:217-221` only checks that the seed file exists. `serve.rs` `seal_then_read_token` seals before the first read of a login secret. | `ralphy-cli/tests/verbs/daemon_way_out.rs`, `a_required_login_has_a_way_out_of_a_store_key_that_does_not_open`. It uses the real binary; each start names one secret and its action, and the last start answers 401 "login required". |
| R1, text | Yes | `auth/boot.rs` `login_secret` and `with_action` | `auth/boot/tests.rs`, `a_seed_that_does_not_open_keeps_the_login`: 3 binds by 3 secrets, text plus policy still `session`. |
| R1, doctor | Yes | `ralphy-cli/src/doctor/sealing.rs` `login_closed` | `doctor_names_each_login_secret_that_does_not_open_and_asks_with_none` |
| R2 | Yes | `auth/boot.rs` `credentials_in` mints the token; `auth/policy.rs:335-351` returns an error, not `Localhost` | `a_required_login_with_no_token_never_serves_a_stranger` (real start, 401); `compute_policy_gates_loopback_only_when_opted_in` (token `None` and empty) |
| R3 | Yes | `scripts/update-ralphy.ps1:176-190`. The `Read` loop ends at end of file or when the buffer is full. | No automatic test |
| R4 | Yes | `sealed/record.rs` `read`, `sealed/advice.rs` `record_action` | `sealed/tests/way_out.rs`, `a_record_that_does_not_read_has_a_way_out`: "first put it back from a backup" |
| Clone | Yes, by reading | One `list_if_present` (`sealed.rs:279`), used by `leftover.rs:29`, `secret.rs:49` and `relay.rs:79`. It is one rule, and the error text is kept. | jscpd not run by me |

An empty seed file is not a hole in the new existence check. `sealed::open` returns `Reason::Empty` or `Damaged`, never `None`, so the boot refuses.

#### 2. Way in, or lock-out
Call order I followed: `check_login_ready`, then `setup_link::start` (opens no sealed secret), bind, first sealing, `token_at_boot`, announce, `AuthState::boot`, and only then the router. A refused start has a bound port, but it never serves a request.

**Proven from the code (L = require-login, T = require-token):**

| Bind and flags | Store | Result |
|---|---|---|
| Loopback, none | anything, also closed secrets | `Localhost`, with a warning; the default |
| Loopback, L | seed, token absent | token minted, `Session` |
| Loopback, L | seed, token or password closed | start refused, with the action |
| Loopback, L | no seed, setup done | refused by the CLI (`NO_AUTHENTICATOR`) |
| Loopback, L | no seed, setup pending | `Localhost`, but the setup gate refuses all except the page shell and the code trade |
| Loopback, T | no token | refused; the text names `require-token on` |
| Loopback, T | token, with or without seed | `Session` or `Bearer` |
| Loopback, L+T | seed, no token | now minted, then `Session`; before, refused |
| Network, none or T | no token | refused; the text names `daemon setup` |
| Network, L | seed, no token | now minted, then `Session`; before, refused. Nobody knows the new token, so only the login passes. |
| Network, L | no seed, setup done or pending | done: refused by the CLI. Pending: the gate with a token, refused with no token. |

- **Password absent:** the login asks for the TOTP code only, as before.
- **Token from the environment variable:** it is `boot_token`, so nothing is minted over it. A token file that does not open still refuses when the policy needs it. That was so before, and it fails closed.
- **Shared host:** `login_ready` is now true for a closed seed, so `install` registers and starts the daemon. That daemon refuses, and `install` prints a warning that points to `daemon.log`. This is not open, and there is a way out.
- **Rebuild:** when it fails, the live policy stays. If the token file is gone and there is no boot token, a new token is minted: old logins end and nothing opens. Finding F1 is the one bad case.
- **Lock-out:** I found no loop with no way out.

#### 3. Advice texts
- **Token:** safe. It ends logins and disconnects peers that use the old token. On a network bind or with T, and no login, "start it again" is refused once more; that second message names a command that works.
- **Seed:** true and safe. The old text led into the known gap; this one does not. A forgotten setup is refused.
- **Password:** true. Until a new password is set, the login has only the TOTP code. That cannot be avoided, and the text asks for a new password.
- **Record, with and without `store-key`:** true and safe. The backup comes first.
- **Exceptions:** F2 and F3.

#### 4. The known gap
**This commit makes it harder to reach.** The seed advice now says to stop the daemon first and to run `daemon setup`.

But "reachable only by deleting `daemon-totp` under a running daemon" is not correct. In all three cases below the login is on and the daemon is on loopback. All are older than the phase and do not count against the verdict:
- **Console setup under a daemon that holds the setup gate.** `ralphy daemon setup` arms the seed on disk and marks the setup done. The running daemon does not rebuild, so its gate ends and its live policy is still `Localhost` until a rebuild or restart (`ralphy-cli/src/daemon/setup.rs:75`, `setup_gate.rs:39`). It needs a loopback bind with the login on and the setup pending. This is a normal operator action, so please put it in the note to the operator.
- **`POST /api/setup/finish` on the gate with no seed.** `finish_route` (`api_setup.rs:220`) does not check for a seed. It needs the setup cookie.
- **`POST /api/security/totp/revoke`.** This is documented in ADR-0032 §E, and it costs a fresh code.

#### Findings

**F1. Medium, mechanical. Turning the login on can answer "ok" and leave the daemon open.**
- **Where:** `routes/api_security/store.rs:143-152` with `apply_auth_change` (`routes/api_security.rs:345`).
- **Scenario:**
  1. An open loopback daemon runs with a password hash that does not open. This phase allows that state, for example after the store key was replaced and the password was not.
  2. The operator turns require-login on. The route checks the seed and the token, not the password, and writes the marker.
  3. `rebuild` fails on the password. The error is only logged, the live policy stays `Localhost`, and the reply is 200 `{"ok":true}`.
  4. Every request is accepted until the next restart, which then refuses to start.
- **Origin:** the logged rebuild error is on main too. But there a password that did not read also stopped the start, so a running daemon rarely had one. This breaks the R2 ruling "the login on never means open".
- **Fix:** open the password hash in `require_login_at` before the marker is written, as the seed is. Test: seed, closed password, enable gives 400 and no marker.

**F2. Low, small wording choice. A file that cannot be read, or that has an unknown format, is told to be deleted.**
- **Where:** `sealed/advice.rs`, `of_secret`: `Reason::Read` and `Reason::UnknownFormat` go to `secret.replacement()`. The mapping is older, but this commit prints it in the start error.
- **Scenario:** `daemon-totp` belongs to root after a `sudo` setup. The start says "reading …: Permission denied. Stop the daemon, delete the file daemon-totp …". The seed is good, and following the text loses it. For the password it removes a factor for a while. For a file of a newer Ralphy, the right action is to update.
- **Fix:** for `Read`, first say to give this account access to the file; for `UnknownFormat`, first say to update Ralphy.

**F3. Low, mechanical. A failed mint says to delete a file that does not exist.**
- **Where:** `auth/boot.rs` `credentials_in`: the `ensure_token_at` error passes through `with_action`.
- **Scenario:** login on, seed, no token, and the write fails (disk full, or `sealed.lock` not writable). The error is "The daemon token does not open: <write error>. Stop the daemon, delete the file daemon-token …". No such file exists, so the action cannot help. The start is refused, so nothing opens.
- **Fix:** return the mint error without the action.

#### Nice to have
- With a broken store key, doctor now prints the same long action up to four times: once for each login secret and once for the store key.
- `sealed/kept.rs:1-3` says that doctor opens no secret to learn this fact. Doctor now opens three.
- The doc comment of `security_totp_revoke_route` and ADR-0032 §E still say to delete `daemon-totp` for a lost authenticator, without "stop the daemon".

## Arbiter classification

- Section 4 (the older gap, three ways in): fixed at the operator's request.
- F1, F2, F3: defect, mechanical, in scope: must-fix.
- The repeated doctor lines and the comment of `sealed/kept.rs`: nice-to-have.

## Fixes applied

`976afb3fe` fixes section 4 and F1 to F3; its body lists the red mutations.

## Resolved by the parent

- Fault injection ran in place on the committed tree, because the repo guard refuses a scratch worktree: 5 faults, 5 caught.

## Pending

None.
