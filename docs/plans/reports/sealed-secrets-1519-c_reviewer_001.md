pass-with-fixes

# Review 001 of phase C (range 04af93b8d..1dbd0627b)

## Reviewer verdict

**Verdict: pass-with-notes.** Range 04af93b8d..1dbd0627b (HEAD). I read only: nothing edited, built or tested.

I found no case that loses a secret, overwrites one in silence, or shows or logs one. All 13 checks have a located assertion. C3.4 has a hole. There is one real regression (F1). Fix F1, F2, F3 and F4 in the fix round; the rest are small.

### Checks
The three stamps are green, and the stage 3 stamp is on the last stage commit.

| Check | Assertion that settles it | Result |
|---|---|---|
| C1.1 | grep zero `std::fs\|File::open` in `ralphy-telegram/src`; I ran it again: no match | proven |
| C1.2 | `sealed/first/tests/settings.rs:76` `assert_eq!(text_of(telegram.toml), BOT)` at the stop; `:80-81` all done, `assert_moved` after the next run | proven |
| C1.3 | `ralphy-cli/src/events/config.rs:426, 428, 433`: `sink_of`, `load` and `shown` name the failure | proven for these functions. No test covers the warning line in `run/lifecycle.rs:196`; the code is right by reading |
| C1.4 | `sealed/first/tests/settings.rs:107, 109, 111`: both kinds moved and recorded; the daemon token is not written again | proven |
| C1.5 | `events/config.rs:404, 406, 409`: the file equals the URL-only text; `store == parse(OLD)` | proven |
| C2.1 | `storage-gdrive/src/tests/token.rs:136-137` `reads == 1`, `!path.exists()` | proven |
| C2.2 | same file `:152` `Err(Refused(why))` holds the reason, for `status` and `disconnect` | proven |
| C2.3 | same file `:173, 176` the file is gone, through one more write | proven. `daemon/cloud.rs` itself has no test; `remove_sealed` has its own |
| C3.1 | `peer/tests/token.rs:36, 38` no `token` in the TOML, no clear bytes in the sealed file | proven |
| C3.2 | `auth/token/tests.rs:72-85` `None` with a damaged token; an error with each of the two markers; the token when it opens. The network case is at `:95-103` | proven |
| C3.3 | `peer/tests/token.rs:50` `accepted == [host(OTHER)]`, then `ClosedToken` | proven |
| C3.4 | `tests/sealed_files.rs:81` `assert_eq!(named_outside(), allowed)` | proven for the code it scans; see F2 |
| C3.5 | `host/pair/tests/remove.rs:269-270` the token and the descriptor are gone | proven |

### Findings

**F1, medium, regression. `auth/token.rs:106`, `auth/boot.rs:184`, used by `daemon/confirm.rs` (`read_sessions`) and `daemon/stop.rs` (`post_clean_stop`).** This is point a.
- `loopback_token` reads the policy on disk, not the policy of the daemon that runs.
- `ralphy daemon require-token off` prints "run `ralphy daemon restart` to apply the change". That restart then gets 401 twice.
- It says the consoles could not be counted, and ends the daemon by force, so the screens of the consoles are not saved. With no terminal and no `--yes` it refuses, even when no console is open.
- With systemd or launchd, only the count of the consoles is lost.
- `ralphy vault` also gets 401 until the restart.
- Smallest fix: in `bearer.rs`, one helper for these two callers. When the reply is 401 and no token was sent because the store asks for none, open the stored token and ask once more. Add one test. The token still stays closed in every normal case.

**F2, medium-low. `ralphy-daemon/src/tests/sealed_files.rs:15`.**
- `take_while(!starts_with("#[cfg(test)]"))` stops at the first such line, also when it marks one `use`, one `static` or `mod x;`.
- So the pin does not read `ralphy-cli/src/events/config.rs` after line 30 of 475. It also skips most of `ralphy-cli/src/daemon.rs`, `config.rs` and `host/pair.rs`, and `ralphy-daemon/src/auth.rs`, `serve.rs`, `lib.rs`, `peer.rs`, `routes.rs` and `vault/capture.rs`.
- A new `join("events.tokens")` there would pass. I searched all of `src` by hand: no production code breaks the rule today.
- Fix: stop only at a `#[cfg(test)]` whose item is an inline module (`mod … {`).

**F3, medium-low. No test for the events step.** This is point d.

**F4, low-medium. `ralphy-cli/src/telegram.rs:61, 138`.** This is point b.

**F5, low. The events tokens of a folder that is not the daemon store are never sealed.** The plan Context says that the store key is the one of the daemon store. `join_tokens` and `save_to` use the folder of `events.toml` as the store.
- With `RALPHY_EVENTS_DIR`, or with `RALPHY_DAEMON_DIR` set to another folder, `events.tokens` stays plain and owner-only for good.
- Doctor and the attention list do not say it, and `docs/events.md` and `docs/configuration.md` say "which the daemon seals".
- The stage 1 report names it as a surprise, not as a deviation. It is not worse than before.
- Fix: one sentence in those two docs, and record the ruling in the plan.

**F6, low. `sealed/settings.rs`, `value()`.** After the kind is recorded, a clear value in the settings that is equal to the sealed one is accepted with no word. Nothing ever removes it. Case: an older CLI runs `telegram setup` again with the same token. The stage 1 report says such a token is refused; that is true only when it differs. An easy refusal would give false errors while a move runs, so I would only correct the text.

**F7, low. `sealed/secret.rs`, `again()` for Telegram.** The advice is "Delete the file telegram.token…, then run `ralphy telegram setup`". With no stored token and no environment variable, that command fails and asks for `--token`. Fix: write ``run `ralphy telegram setup --token <token>` ``.

**F8, low. `storage-gdrive/src/token.rs`, `read`.** A Drive file that opens but does not parse is `Refused` with no action. The seal opened, so the attention list and doctor do not list it; only the log has it. Connecting again repairs it. Fix: add "connect Google Drive again" to the reason.

**F9, low. `routes/api_fleet/nudge.rs:32`.** A nudge of a host whose token does not open answers "No peer is announced as …". `unknown_daemon` already has the right text. Fix: use the rejects there too.

### Points a to g
- **a. Defect** for `require-token off` (F1).
  - `require-login off`: no gap. Only the security route changes it, and it rebuilds the live policy.
  - Bind address: the only production writer is `daemon install`. It writes a network address and turns the login on, so the CLI sends a token that the old daemon accepts. Only a hand edit of `daemon.toml` or a marker deleted by hand opens the gap, and the F1 fix covers those.
  - The gap after `rotate-token` is older than this phase. The CLI sends the new token and the daemon still wants the old one. The F1 fix does not repair it.
- **b. Defect, low-medium.** The operator is not locked out: Settings can save or remove the bot, and deleting the file works. But the two commands that replace or remove the token need the old one, and the CLI error names no action. Also, a stop between the two writes can leave `telegram.token` with no `telegram.toml`. `disable` then says "nothing to remove" and leaves the token.
  - Fix: `setup` reads the stored token only when `--token` is absent. `disable` always calls `config::delete()`, and uses the read only to choose its text.
- **c. Not a defect that blocks.** The ADE shows a failed status as "Not connected" and offers Connect, not Disconnect. Connect works: it writes the new token without opening the old one.
  - The disconnect route answers 502 and keeps the file. That is right: removing it would hide that the access at Google was not revoked.
  - What is left: the old access stays valid at Google. Smallest fix: the Drive advice also says to remove Ralphy in the Google account.
- **d. A real test gap, medium-low.** If the step is lost, the first sealing finds no `events.tokens` and records the kind as sealed. The tokens then stay in clear in `events.toml`, and every run in a repo with an events URL sends no event (`LeftInSettings`). The compiler does not see it.
  - Fix: one test in `crates/ralphy-cli/tests/verbs/`. Start the real daemon on a scratch store with an old `events.toml`, wait for `events.tokens`, and check that the TOML has no token.
- **e. Not a leak today; a latent risk.** The only `Debug` output of a peer I found in production is `?reject` in `shared_host.rs`, and `ClosedToken.host` has an empty token there. The two derives are older than this phase. The new `Sink` (`events/config.rs:74`) has the same derive.
  - Fix: a hand-written `Debug` for the three, as `Bot` and `TokenFile` have.
- **f. Defect, low, older than this phase.** `daemon/status.rs:22` stops after the first two lines, so the operator loses the listener, tray and autostart lines when the store has a problem. The seed and the password lines do the same.
  - Fix: use `try_exists` on the path, as `shared_host::authenticator_armed` does.
- **g. Not a defect.** Under the policy that asks for no token, the daemon accepts any request, and `actor_of` looks only at the presence of the header. The word gives fewer rights than sending nothing, is not a secret, and works with an older daemon. When the daemon does ask, the word is refused with 401.

### Read and found right
- **Store lock:** no step of the first sealing takes it again.
- **Stops:** each move can stop at any write. The value leaves the settings last, and the record comes after it.
- **Races:** readers read the settings first and the record before the sealed file, so a move that runs at the same time is not seen as "not set".
- **Closed peers:** a host with a closed token can still be removed or added again, and its port stays reserved.
- **WSL:** descriptors do not change, and writing one takes no lock.
- **Unsealed store:** it still reads old plain settings. The first save moves the token to a plain owner-only file beside them.
- **Older version:** an older daemon that still runs does not find a token that the new CLI wrote. The Telegram bot is off and a new host reads as malformed until the restart. An older `ralphy run` posts events with no token. This follows from the approved file layout.

### Scope, sweep and doors
- **Files:** the ones outside the lists are in the stage reports, each with a cause. The two rulings added to the plan match the code.
- **Doors:** all four are kept.
- **Sweep:** the rows hold. The "authorization" row misses the F1 gap. The row "C1.3: attention list and doctor" is true for the events tokens only at a start of the daemon, and the advice says so.
- **Network address:** this third case for the CLI token is a right addition, and the ADR amendment records it.
- **Changelog:** within the limit.

### Not checked
- I ran no test and injected no fault. For "green" I rely on the stamps.
- macOS and Linux behaviour, real DPAPI, Telegram, Google and SSH.
- The ADE in a browser; I read only the cloud and Telegram parts of the page.
- The commit bodies (the `red:` lines), and the split commits line by line.
- The plan's manual step with a real bot and a test events server.

## Arbiter classification

| Finding | Severity | Class | Defect? / mechanical and in scope? | Reason |
|---|---|---|---|---|
| F1 | medium | must-fix | yes / yes | a restart ended the daemon by force |
| F2 | medium-low | must-fix | yes / yes | the pin skipped code |
| F3, point d | medium-low | must-fix | yes / yes | a lost step leaves tokens in clear |
| F4, point b | low-medium | must-fix | yes / yes | two commands needed the token they replace |
| F5 | low | must-fix | yes / yes | two docs said more than is true |
| F6 | low | nice-to-have | no / - | a refusal would give false errors while a move runs |
| F7, F8, F9, points c, e, f | low | must-fix | yes / yes | texts, `Debug`, and `ralphy daemon status` |
| point g | - | nice-to-have | no / - | the fixed word gives fewer rights than no bearer |

## Fixes applied

- `b84403c0d`: F1 to F5, F7 to F9, points c, e, f, and the clone ratchet from 22 to 21.
- `e14084ede`: the four other callers of F1, and the `Debug` of `EventsEntry`.

## Resolved by the parent

- F6 stays: the value is equal to the sealed one, and the plan of the store does not change.

## Pending

None.
