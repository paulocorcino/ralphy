# Stage 5 — Serve live sessions under the current project key — Post-stage report

**Backlog items:** #1135 (daemon replies, routing and attention)
**Commit:** _filled by parent_
**Plan:** ade-fixes-and-lint-pins-1132-1137.md

## Files changed
| File and location | Change |
| --- | --- |
| `crates/ralphy-daemon/src/rekey.rs:192` | Share pure canonical-key lookup with desk normalization. |
| `crates/ralphy-daemon/src/routes/api_desk.rs:112` | Preserve exact local and cached peer keys when building aliases. |
| `crates/ralphy-daemon/src/routes/api_sessions.rs:86` | Normalize local and peer replies; compare close ownership by canonical key; forward the repo to the peer; test exact-key precedence at line 365. |
| `crates/ralphy-daemon/src/routes/ws_session.rs:169` | Forward the existing peer cache in SessionHost. |
| `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs:136` | Match canonical request and stored keys before selecting local ownership. |
| `crates/ralphy-daemon/src/routes/ws_session/reattach.rs:38` | Refuse unmatched ownership through the existing watch and attach error paths. |
| `crates/ralphy-daemon/src/mux/socket/tests.rs:38` | Supply the cache in the host fixture. |
| `crates/ralphy-daemon/src/mux/socket/read/tests.rs:38` | Supply the cache in the host fixture. |
| `crates/ralphy-daemon/src/routes/api_attention.rs:56` | Normalize console repo keys in local and federated reads. |
| `crates/ralphy-daemon/src/attention/tick.rs:99` | Share console normalization with the tick's Telegram input; observe repo changes in Seen; extend the existing push test at line 304. |
| `crates/ralphy-daemon/src/routes/ws_command.rs:108` | Supply registry-derived aliases to local one-shot commands. |
| `crates/ralphy-daemon/src/routes/api_peer.rs:111` | Supply aliases to peer one-shot commands. |
| `crates/ralphy-daemon/src/routes/ws_command/oneshot.rs:169` | Carry aliases in OneshotRepo without changing SessionManager. |
| `crates/ralphy-daemon/src/routes/ws_command/oneshot/collect.rs:149` | Compare canonical repo keys and checkout names in the live-console guard. |
| `crates/ralphy-daemon/tests/sessions/console_reattach.rs:138` | Extend the live local owner and add peer-rekey/colliding-id coverage at line 340. |
| `crates/ralphy-daemon/tests/command_worktree_remove.rs:215` | Extend the live guard owner with attention, takeover and metadata-preservation checks in a scratch store. |
| `docs/adr/0036-workbench-daemon-integration-protocol.md:773` | Replace the accepted live-console transient and describe local, peer and cold-cache behavior. |
| `docs/ARCHITECTURE.md:228` | Record canonical session and console attention keys in the fact index. |
| `changelog.d/ade-fixes-1132-1137.md:4` | Include consoles surviving project renames in the track capability. |
| `docs/plans/ade-fixes-and-lint-pins-1132-1137.md` | Include the approved peer caller and support edits in the Stage 5 scope and inventory. |
| `docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-5.py` | Synchronize its allowlist with the approved scope. |
| This report | Replace the incomplete scope-stop report with completed evidence. |

## Gate results
| Check | Result |
| --- | --- |
| `cargo build --locked --workspace` | Passed, exit 0. |
| Stage verifier: focused daemon suite | Passed, exit 0: 1,444 passed, two existing skips. |
| Stage verifier: `gate --fast` | Passed, exit 0; every executed row was ok. Workspace tests and doctests were skipped by this mode, then run separately below. |
| UI suite in the fast gate | 1,736 passed, none failed or skipped. |
| Ratchets and source checks | 297 ratchets passed; 220 selected source checks passed. |
| Initial Windows workspace suite | Assertion failure, nextest exit 100, `timed_out=False`: `a_lagged_receiver_sends_the_screen_again_from_a_new_offset` failed at `crates/ralphy-daemon/src/routes/ws_session/bridge/tests/watcher.rs:240`, message `the shell wrote`. 3,195 passed; 757 were not run after cancellation. |
| Isolated watcher rerun | Passed, exit 0, 0.120 s. No source change. |
| Exact workspace retry: `cargo nextest run --workspace --locked` | Passed, exit 0: 3,953 passed, 14 existing skips, 77.044 s. |
| `cargo test --doc --workspace --locked` | Passed, exit 0. |

The initial verifier stopped at the workspace assertion failure. Its already-green
focused and fast checks were retained; the exact failed workspace command and
the remaining doctest command were run as authorized by the parent. The bridge
test and its production code were not changed. The successful focused and
workspace runs reported five existing leaky tests.

Full logs are under `docs/plans/logs/` with prefix
`ade-fixes-and-lint-pins-1132-1137-stage-5-`: `focused-1-20261203-075350-642.log`,
`fast-20261203-075539-053.log`, `windows-suite-20261203-080011-640.log`,
`watcher-retry.log`, `windows-suite-retry.log` and `doctests.log`.
Initial lint findings were corrected within scope; no baseline or exception
count was changed.

## Acceptance criteria audit
- Sessions expose canonical local and peer keys, including the local-only reply.
- Console attention requests use canonical keys. Request ids, dismissals and run/report identities are unchanged. A changed repo is observable by the attention tick.
- Former and current keys select the same live session for watch, reattach and takeover. Unrelated repo keys are refused.
- Equal numeric ids remain isolated: the real two-daemon fixture keeps local id 1 and peer id 1 distinct; a locally hosted free console referring to the peer project remains local id 2.
- Cold peer cache behavior is preserved until a fleet read supplies aliases. Exact registered local and peer keys win over former-slug claims.
- The worktree guard refuses both keys while its console lives, permits an unrelated checkout, and permits removal after close. SessionManager's public console_in signature is unchanged.
- Native Rust helper children and scratch registries were used. A live session keeps its id, PTY output, checkout and record across the persisted rekey without a daemon restart. Metadata is compared independently of the repo projection.

All final mutation runs failed alone and had exactly one failing owner in the
full daemon suite (1,443 passed, one expected failure, two existing skips).
Production was restored after each mutation. Evidence is in
`target/stage-5-mutations/<case>-alone.log` and `<case>-suite.log`.

| Case | Production mutation | Failing owner |
| --- | --- | --- |
| exact | Remove local exact-key protection in api_desk.rs. | registered_keys_win_over_local_and_peer_aliases |
| peer-cache | Omit peer cache aliases from Open ownership in upgrade.rs. | a_peer_rekey_keeps_colliding_session_ids_on_their_own_daemons |
| local-list | Skip normalization for local-only session rows. | console_session_reattaches_with_scrollback_then_closes |
| close-owner | Allow an unrelated repo to close the numeric local id. | console_session_reattaches_with_scrollback_then_closes |
| attention | Skip local console attention normalization. | worktree_remove_is_refused_while_a_console_lives_in_it_and_proceeds_after_close |
| seen-repo | Ignore repo in Seen's comparison. | attention_push_fires_only_on_a_change |
| worktree | Restore the guard's exact launch-key comparison. | worktree_remove_is_refused_while_a_console_lives_in_it_and_proceeds_after_close |

## Deviations from plan
The first attempt stopped before source edits because api_peer.rs also
constructs OneshotRepo. The user approved adding that file, this plan and the
verifier to Stage 5. Those parent-prepared scope edits are included here.
The earlier stop report is preserved under the ignored logs directory.

No executor name or email was supplied. The co-author trailer is omitted as
instructed by the parent; no identity was invented.

## Surprises / notes
Stage 6 still owns the automatic project-read trigger and live-page refresh.
This backend stage alone does not close #1135. No operator daemon update,
push or pull request was performed. No out-of-scope source file was changed.
