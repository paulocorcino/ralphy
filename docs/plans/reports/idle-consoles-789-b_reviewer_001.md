pass-with-pending

# Reviewer gate 001: idle-consoles-789-b (deep)

Range `c3a59734b..HEAD` (HEAD `febb21f85`), branch `feat/789-console-start`.

## Reviewer verdict

**Verdict: pass-with-notes.** All 37 checks are proven at HEAD. One fault-injection mutant survived (F2). No
finding blocks the merge. F1 is the one with real risk for the operator, and it needs a design choice.

### Findings (ranked)

| # | file:line | Severity | Finding | Suggested class |
|---|---|---|---|---|
| F1 | `crates/ralphy-daemon/src/session/manager/custody.rs:266-283` (called from `session/manager.rs` `continuing`, `routes.rs:206`) | high | The start-up pass treats every entry that is not `ended` and whose root is alive as an orphan. It does not check that the daemon that wrote the entry is gone. A second daemon on the same store (for example `ralphy daemon --port 7999` started by hand from a checkout, without `RALPHY_DAEMON_DIR`) reads the live daemon's `custody.json`. Each live console matches on PID, creation time and executable, so the second daemon ends the operator's running consoles. The pid file is advisory and is no lock (`serve.rs:220`), and the port bind only stops a second daemon on the same port. A fix would record the writing daemon's PID and creation time in the file and skip the pass while that daemon lives, or take a lock on the store. | open (defect; the fix is a design choice and changes a one-way door shape) |
| F2 | `crates/ralphy-daemon/src/serve.rs:167-181` | medium | No test covers the clean-stop save in `serve`. I replaced `sessions.save_screens()` with `drop(sessions)` and every serve and stop test still passed (see Fault injection). C5.1 proves `save_screens` itself. Nothing proves that the drain path calls it, or that it runs before the trees end. | open (a test seam over `serve` is a design choice) |
| F3 | `crates/ralphy-daemon/src/session/manager/custody.rs:80-96, 263-283` | low | Custody entries only accumulate. `end_orphans` marks entries ended but never removes them. A record that is relaunched gets a new entry each time, and `forget` removes only the session that was closed. So `custody.json` grows with every relaunch and every daemon restart, and it is rewritten whole, synchronously, on each spawn and end. | open (a pruning rule is a lifecycle choice) |
| F4 | `crates/ralphy-daemon/src/session/manager/custody.rs:276-281` | low | The orphan log line names the PID and the session, but not the executable. `## Swept`/observability asks for "one log line per ended orphan, with PID and executable". The C4.2 test does not assert the log line that the check text names (`a_matching_orphan_is_ended_at_start` asserts the ended root and the process exit). | must-fix for the field (add `exe = ?root.exe`, mechanical, in a plan file); the log assertion is nice-to-have |
| F5 | `crates/ralphy-cli/src/daemon/stop.rs:183-185` | low | `ask_then_kill` kills by PID after the 10 s wait without proving again that the PID is the daemon. The proof came before the wait. The risk is a PID reused between the last 100 ms poll and the kill, which is negligible but not zero. The ask also goes only to `127.0.0.1:<port>`. A daemon bound to another address, or to a socket only, is not asked and falls back to the kill (no screens saved), which matches today's behavior. | nice-to-have |
| F6 | `crates/ralphy-daemon/src/routes/api_sessions.rs:216-229`, `custody.rs:173-184` | low | The screen route reads the file and runs a fresh terminal emulator on the async runtime, without `spawn_blocking`. The file is written by the daemon only (owner-only), so it is a cost, not an attack surface. | nice-to-have |
| F7 | `crates/ralphy-daemon/src/routes/ws_session/console_launch.rs:65-69`, `agent_launch.rs:164` | low | The record claim is taken before `admit`. A click on a record whose Background start is waiting in the queue waits on that claim, so the click does not overtake that one start. This is correct (no double spawn), but C3.2's priority does not apply to the same record. | nice-to-have |

Security points the brief asked about:
- `POST /api/daemon/stop`: it sits behind the global guard. The token and session policy are in `routes/guard.rs`, and the same guard refuses a cross-origin POST (`guard.rs:148-151, 225-227`). The audit layer writes the request line with the actor (`api_daemon.rs:52-58` asserts `path` and `actor`). The handler logs and calls `request_stop` (`notify_one`, which keeps the permit). OK.
- Screen path from a record id: `custody.rs:137-145` accepts only `[A-Za-z0-9_-]{1,128}` and joins that name under the consoles folder. A path traversal is not possible, and an empty or oversized id gives `None`, which the route answers with 404. OK.
- Custody pass and the operator's daemon: the match needs all three values (`Root::matches`, `custody.rs:27-29`), and on Unix the creation time is `None`, so nothing is ended there. A PID that was reused is safe (proven, and the mutant was killed). The open risk is F1: a live daemon's consoles are not orphans, but nothing tells the two apart.
- Always on pass with no page: `spawn_start_always_on` returns when there is no store folder (`always_on.rs:120`) or no runtime. It runs once per `build_router`, which production calls once (`serve.rs:159`). Each record waits for a `Background` permit, and the record claim stops a double spawn (`the_start_pass_starts_each_record_once`). A free console relaunches `record.agent` as its command. That is the same request the page made before, from the same token-guarded desk file, so the trust zone is the same.
- Start permit leaks: the permit is RAII. Every early return in `agent_launch` and `console_launch` after `admit` drops it. A cancelled waiter passes its slot on (`start_queue.rs:96-114`). `hand_start_permit` drops the permit at once for an unknown id. `hold_until_started` releases at the first output, at the session's end (the watch sender is dropped, so `wait_for` returns an error), or after 15 s. A failed spawn drops the permit inside `open_spawned`. I found no leak.
- Stop and restart fall back to the kill after 10 s: `ask_then_kill` kills when the ask is refused or fails, or when the PID is still alive at the end of the wait (`stop_asks_the_daemon_before_it_kills`). The restart path keeps its old identity proof before the ask. See F5.
- Extra files the parent accepted: `src/tests/stage_fences.rs` (pin renamed to `gearBtn`), `xtask/tests/ratchets/failure_free_text.rs` (180 to 178, the count goes down), `xtask/tests/ui_contract/shared_replies.rs` (two non-JSON routes excluded, with the reason in a comment). Each is consistent with the plan's notes. Every other changed file is listed in a stage block or in a stage report.

### Check table

The Rust proofs ran in one `cargo nextest run --locked -p ralphy-daemon -p ralphy-cli` (23 tests, 23 passed). The UI
proofs ran in `node --test crates/ralphy-daemon/ui-tests` (2137 pass, 1 fail). The one failure is
`wb-viewer-scripts.test.mjs` "a second click ends the token…". The range does not touch that file, and it passed 3 out
of 3 when run alone, so it is flaky under load and has nothing to do with this phase.

| Check | Proof run | Evidence (file:line, assertion) | Result |
|---|---|---|---|
| C1.1 | nextest `a_desk_change_sets_always_on` | `desk/apply/tests.rs:261` `assert!(on.desk.windows[0].always_on)`; `:263` `text.contains("alwaysOn = true")` | pass |
| C1.2 | nextest `always_on_off_is_not_written` | `desk/apply/tests.rs:272` `!text.contains("alwaysOn")` | pass |
| C1.3 | nextest `every_shared_case_gives_the_desk_the_browser_expects` | `desk/apply/tests.rs:32` `assert_eq!(without_ts(out.desk), without_ts(expect))` | pass |
| C1.4 | node "every shared case gives the desk the daemon gives" | ok 1542 | pass |
| C2.1 | node "the title bar has a gear and no restart button" | ok 341 (`wb-stage-chrome.test.mjs`) | pass |
| C2.2 | node "the gear menu lists restart and always on" | ok 342 | pass |
| C2.3 | node "the always on switch writes the record" | ok 344 | pass |
| C2.4 | node "restart from the consoles view restarts the console" | ok 1830 | pass |
| C2.5 | grep `console-gear-menu\.md` in DESIGN-SYSTEM.md | match found | pass |
| C3.1 | nextest `the_start_queue_runs_two_at_most` | `start_queue.rs:161` `assert!(held.len() <= 2)` | pass |
| C3.2 | nextest `a_click_goes_before_a_waiting_background_start` | `start_queue.rs:180` `assert!(clicked.is_finished())`; `:181` | pass |
| C3.3 | nextest `a_start_ends_at_the_first_output_or_after_15_seconds` | `start_queue.rs:206-207` `holder.is_finished()`, `waiter.is_finished()`; `:211` (the 15 s branch) | pass |
| C3.4 | grep `.admit(` in the three launch files | `agent_launch.rs:164`, `console_launch.rs:69`, `peer_console.rs:192` | pass |
| C4.1 | nextest `the_custody_record_follows_spawn_and_end` | `custody/tests.rs:65` `root.pid == pid`; `:68` `root.created == process_created(pid)`; `:66` exe | pass |
| C4.2 | nextest `a_matching_orphan_is_ended_at_start` | `custody/tests.rs:172` ended PIDs `== [child.id()]`; `:177` `entries[0].ended` (the log line is not asserted, F4) | pass (partial on the log) |
| C4.3 | nextest `a_reused_pid_is_not_touched` | `custody/tests.rs:189` `ended.is_empty() && alive` | pass |
| C4.4 | nextest `closing_a_console_forgets_its_custody_entry` | `custody/tests.rs:84-96` close then the entry is gone, `!custody_file.exists()` | pass |
| C4.5 | nextest `a_bad_custody_file_is_set_aside` | `custody/tests.rs:108` `bad == b"{ not json"`; `:109` the record is empty | pass |
| C5.1 | nextest `save_screens_writes_each_console_screen` | `custody/tests.rs:202` `screen.is_file()`; `:203` `consoles[0].screen` | pass |
| C5.2 | nextest `a_saved_screen_reads_back_as_its_text` | `custody/tests.rs:218` `saved_screen_text("rec-1") == Some(text)` | pass |
| C5.3 | nextest `the_stop_route_asks_for_a_clean_stop` | `api_daemon.rs:52` `status == ACCEPTED`; `:58` audit `actor`; `:60` `shutdown_signal` resolves | pass |
| C5.4 | nextest `stop_asks_the_daemon_before_it_kills` | `stop.rs` clean_stop_tests: `clean == ["ask"]`, `stuck == ["ask","kill"]`, `took >= WAIT` | pass |
| C5.5 | nextest `forgetting_an_entry_deletes_its_screen` | `custody/tests.rs:234` `!file.exists()` | pass |
| C6.1 | nextest `the_start_pass_picks_local_always_on_records` | `always_on.rs:211` `starts(..) == ["plain","mine"]` | pass |
| C6.2 | nextest `the_start_pass_starts_each_record_once` | `always_on.rs:223` records `== ["w1"]` after two runs | pass |
| C6.3 | nextest `an_always_on_console_runs_with_no_page` | `always_on.rs:289` records `== ["w-always"]` | pass |
| C6.4 | nextest `a_record_whose_repo_is_gone_is_skipped` | `always_on.rs:240` records `== ["home"]` | pass |
| C7.1 | node "a page load starts no console" | ok 1486 | pass |
| C7.2 | grep `relaunch_on_load\|relaunchesAgents` in assets/ui | 0 hits | pass |
| C7.3 | node "a returning peer starts no console by itself" | ok 631 | pass |
| C7.4 | nextest `the_relaunch_setting_is_gone` | `tests/console_clicks.rs:113-129` absence asserts | pass |
| C8.1 | nextest `the_screen_route_returns_the_saved_text` | `api_sessions.rs:334` OK; `:336` content-type; `:344` text | pass |
| C8.2 | nextest `the_screen_route_answers_404_without_a_screen` | `api_sessions.rs:351` `NOT_FOUND` | pass |
| C8.3 | node "the placeholder shows the saved screen under the veil" | ok 2134 | pass |
| C8.4 | node "a click shows starting until the session opens" | ok 2136 | pass |
| C8.5 | grep `console-veil\.md` in DESIGN-SYSTEM.md | match found | pass |
| C8.6 | `cargo run -q -p xtask -- changelog --check` | exit 0, `789-console-start Feature` | pass |

### Fault injection

Scratch worktree `789-b-scratch` at HEAD, sharing the main target folder. It was removed afterwards. The four Rust
faults were applied together and built once. Each sits on its own assertion surface, and each proof reads only its
own surface.

| # | Surface | Fault | Proof | Result |
|---|---|---|---|---|
| M1 | start queue priority | `Waiting::next` pops `background` before `clicked` | `a_click_goes_before_a_waiting_background_start` | FAILED (killed) |
| M2 | custody orphan match | `Root::matches` compares only the PID (`self.pid == live.pid`) | `a_reused_pid_is_not_touched` | FAILED (killed) |
| M3 | clean-stop screen save | `serve.rs` `sessions.save_screens()` replaced by `drop(sessions)` | every `serve::` test, `the_stop_route_asks_for_a_clean_stop`, `save_screens_writes_each_console_screen` | all PASSED: **survived** (F2) |
| M4 | Always on start pass | `starts` filter drops `record.always_on` | `the_start_pass_picks_local_always_on_records` | FAILED (killed) |
| M5 | page-load no-start rule | `reconcileDesk` gives `relaunch` for a free console | node "a page load starts no console" | FAILED (killed) |

### Not run here

The known accepted facts apply. Linux and macOS code was not run here (the Unix SIGTERM arm in `serve.rs:374-386` and
the Unix `live_root` arm are not exercised). I did not run the full gate again: the parent recorded that `gate --fast`
passes at HEAD.

## Arbiter classification

| Finding | Severity | Class | Defect? | Mechanical and in scope? | Reason |
|---|---|---|---|---|---|
| F1 `custody.rs:266-283` | high | open | yes | no | the guard needed a choice of what to record |
| F2 `serve.rs:167-181` | medium | open | yes | no | a test of the stop path needs a seam over `serve` |
| F3 `custody.rs:80-96` | low | open | yes | no | when to prune ended entries is a choice |
| F4 `custody.rs:276-281` | low | must-fix | yes | yes | add the `exe` field to the log line |
| F5 `stop.rs:183-185` | low | nice-to-have | no | - | a PID reused within 10 s is very unlikely |
| F6 `api_sessions.rs:216-229` | low | nice-to-have | no | - | one small file read per request |
| F7 `console_launch.rs:65-69` | low | nice-to-have | no | - | correct; only the order of one rare case |

## Fixes applied

- F4: the log line of an ended orphan names `exe` (`custody.rs:328`, commit 967564ab3).

## Resolved by the parent

- F1: the parent chose the smallest guard that only prevents an end. The custody file records its writer
  (`"daemon": {"pid", "created"}`, optional, version 1). At start, when that writer is another live process,
  the pass ends nothing and keeps the file. Test `a_live_daemon_keeps_its_consoles_from_a_second_start`
  (red without the guard). Commit 967564ab3. What is left goes to Pending.

## Pending

- `custody.rs` (F1, the rest): a second daemon on the same store still keeps the first daemon's entries in
  memory and writes them as its own at its next spawn. Criterion: high-risk (two daemons on one store).
  Decide: lock the store, or refuse a second daemon on a store that a live daemon owns.
- `serve.rs:167-181` (F2): "no test covers the screen save at a clean stop". Criterion: regression (a later
  change could drop the save unseen). Decide: add a test seam over `serve` for the clean-stop path.
- `custody.rs:80-96` (F3): "entries only accumulate". Criterion: data lifecycle. Decide when ended entries
  are pruned (at start, or when the window record is gone).
