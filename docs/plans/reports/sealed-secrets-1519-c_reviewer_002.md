pass-with-fixes

# Review 002 of phase C, the fixes (range 1dbd0627b..e14084ede)

## Reviewer verdict

**Verdict: pass-with-notes.** Range 1dbd0627b..e14084ede. I only read; nothing was edited, built or run. Every finding is closed. There is one new defect to fix or to accept in writing (N1), and three small notes.

### Findings

| Finding | Closed? | Proof |
|---|---|---|
| F1 | yes | One helper, `daemon/bearer.rs` `ask` / `ask_with`. The CLI callers I found that send the daemon token to this computer's daemon all use it: confirm, stop, vault, console, doctor get and post, host nudge. Unit test `the_stored_token_is_sent_once_to_a_daemon_that_asks_for_it`: 2 sends on a 401 with no token; 1 send on a 200, on a 401 with a token sent, and with a closed token (its reason is kept). Real daemon: `tests/verbs/daemon_stop.rs` `a_command_reaches_a_daemon_that_still_asks_for_the_token` asserts `vault list`, `console list`, a stop with no `--yes`, and `ended.success()` (not killed). Doctor and host nudge have no test of their own on this path; their code is the same shape. |
| F2 | yes | `tests/sealed_files.rs` uses the shared `production_cut`. `the_code_after_a_test_item_is_read` asserts `[true, false, false]`. The allowed list did not grow. |
| F3 | yes | `tests/verbs/daemon_first_start.rs` `the_daemon_moves_the_events_tokens_to_their_sealed_file`: the TOML equals the URL-only text, the file starts with `RALPHY-SEALED`, and it opens to the old value. The wait is sound: sealing ends before the daemon answers a request. |
| F4 | yes | `telegram.rs` `a_setup_with_a_token_leaves_the_stored_one_closed`; `tests/verbs/telegram_disable.rs` asserts that both files are gone, for a damaged token and for a token with no settings. See N2. |
| F5 | yes | One statement each in `docs/events.md` and `docs/configuration.md`, and the ruling in the plan. Text only. |
| F7 | yes | `sealed/secret.rs:219`. No test holds the text. |
| F8 | yes | `storage-gdrive/src/tests/token.rs`: `assert_eq!(why, "the token file does not read: connect Google Drive again")`. |
| F9 | yes | `tests/fleet_routes.rs` `api_fleet_nudge_404s_a_daemon_it_cannot_use_and_says_why`: exact text for an unknown host and for a host with no usable token. |
| c | yes | `sealed/secret.rs:227`; removing Ralphy at Google comes before the new connection, the right order. No test holds the text. |
| e | yes | `peer/tests/token.rs` `the_debug_text_of_a_peer_has_no_token` (both peer types); `events/config.rs` asserts the exact `Debug` of `Sink`. `EventsEntry` also got a hand-written `Debug`, with no assertion. |
| f | yes | `status_names_each_secret_without_opening_it`: three damaged files still give the three lines and the listener line. |

The ADR-0109 amendment describes the second request. The clone count is 21 in both `ci.yml` and `steps.rs`; I did not run jscpd.

### New findings

**N1, low-medium. `crates/ralphy-cli/src/daemon/bearer.rs:42-49`: a 401 from any program on the port now gets the stored token.**
- Before these commits, a store that asks for no token never sent it. Now the 401 alone makes the CLI open and send it, and nothing checks who answered.
- Case: two accounts on one computer. The daemon of account A is off and its store asks for no token. The daemon of account B holds the same port with the login on (ADR-0032, the shared host amendment, describes this port conflict). A runs `ralphy console list`, `ralphy vault list` or `ralphy host add`. B's daemon answers 401, and A's token goes to B. A hostile program that listens on the port gets it too.
- `confirm` and the doctor reads ask `describe::answers` first. That checks the daemon socket on Unix, but only a TCP connect on Windows. `console`, `vault` and the host nudge check nothing.
- When the store does ask for the token, the CLI already sent it with no check. That is older. Only the "asks for none" case is new.
- Smallest fix: ask again only when `describe::own_daemon_alive(&store)` is true (pid file, live process, same program). It exists and is `pub(crate)`. The daemon that F1 is about always passes it. It does not prove who owns the port, but it closes the case where the own daemon is off. Add one unit case: own daemon not alive, 401, 1 send, token not opened.
- If you do not fix it, write the risk in the ADR amendment.

**N2, low. `crates/ralphy-cli/src/telegram.rs`, `disable`.** With `telegram.token` and no `telegram.toml`, it deletes a bot token and prints only "Telegram was not configured." The result is right, but the text does not say that a token was removed. The test fixes this wording. Smallest fix: "Telegram was not configured. Any file left from a setup was removed."

**N3, low. `crates/ralphy-cli/src/vault/client.rs`, `send`.** A token that is needed and does not open now fails at the first request, not when `Daemon` is built. So `vault set` reads the value from stdin first, then fails. Nothing is lost or sent. No fix needed.

**N4, info. `sealed_files.rs`.** The commit says the pin "reads each production line". It still stops at the first inline test module, so production code after one is not read. This is the shared rule of the ratchets; only the sentence is too strong.

### Looked for and not found
- **An effect twice:** the second request goes out only after a 401. For the routes the CLI calls, the 401 comes from the guard, before the handler. A wrong vault password comes back inside a 200 reply. No loop is possible.
- **A token opened with no reason:** on a 200 it stays closed. The 401 of the setup gate happens only with the login on, where the token is already asked for.
- **A hidden failure:** a closed token gives its reason through `refused` or `missed` in every caller. `disable` ignores a read error only to choose its text; a failed delete is still an error.
- **The old Telegram file:** `setup --token` no longer copies it, but the new settings stop a later copy, and the first sealing deletes it.

### Not checked
- No test, gate or fault injection was run; the `red:` lines are taken from the commit bodies.
- macOS and Linux behaviour, real Telegram, Google and SSH, and the ADE in a browser.
- Whether the Google account page names the app exactly "Ralphy".

## Arbiter classification

| Finding | Severity | Class | Defect? / mechanical and in scope? | Reason |
|---|---|---|---|---|
| N1 | low-medium | must-fix | yes / yes | a stranger on the port could get the token |
| N2 | low | must-fix | yes / yes | the text did not say that a file is removed |
| N3, N4 | low | nice-to-have | no / - | nothing is lost; only a sentence of a commit is too strong |

## Fixes applied

- `ecdbe3083`: N1, with a test where another program holds the port, and N2.

## Resolved by the parent

None.

## Pending

None.
