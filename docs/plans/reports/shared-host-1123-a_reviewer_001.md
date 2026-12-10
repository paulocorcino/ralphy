pass-with-fixes

## Reviewer verdict
Light review, diff 25f7e301..01edcbb4: **fail** (one must-fix). Every check has a located assertion.

| Check | Evidence | Result |
|---|---|---|
| C1.1 | `daemon/locate.rs` `daemon_port_reads_the_recorded_port`: `== 7300` and `7301` | proven |
| C1.2 | `locate.rs` `daemon_port_defaults_to_7257`: `== 7257` | proven |
| C1.3 | `port_from_args` gone from every caller; `daemon.rs` re-exports `locate::daemon_port` | proven |
| C1.4 | `first_start.rs` no longer names `DEFAULT_PORT` | proven |
| C2.1 | `ralphy-daemon/src/listen.rs` `store_port_keeps_the_identity_keys`: port `Some(7261)`, identity unchanged | proven |
| C2.2 | `identity.rs` `baptize_keeps_the_stored_port`: `port == Some(7261)` | proven |
| C2.3 | `identity.rs` `a_daemon_toml_with_only_a_port_has_no_identity`: `None` | proven |
| C2.4 | `locate.rs` `daemon_port_reads_the_stored_port`: `== 7262` | proven |
| C2.5–C2.7, C2.9 | `crates/ralphy-cli/tests/verbs/daemon_port.rs`, the named tests | proven |
| C2.8 | `listen.rs` `the_port_range_is_7257_to_7266`: `7257..=7266`, count 10 | proven |
| C3.1 | `install_port.rs` `choose_port_keeps_the_stored_port`: `== 7262` (killed by dropping the stored branch) | proven |
| C3.2 | `choose_port_keeps_the_running_daemons_port`: `== 7257` | proven |
| C3.3 | `choose_port_takes_the_first_free_port_of_the_range`: `== 7259` | proven |
| C3.4 | `choose_port_fails_when_the_range_is_full`: error names 7257 and 7266 | proven |
| C3.5 | `settle_port_writes_the_port_into_daemon_toml`: `== 7258`, file has `port = 7258` | proven |
| C3.6 | `tests/verbs/daemon_cli.rs` `describe_reports_the_stored_port`: `port == 7263` | proven |
| C3.7 | `changelog.d/1124.md`, `kind: feature` | proven |
| C4.1–C4.4 | `scripts/update-ralphy.ps1` `Get-DaemonPort`; the ps-port helper; the only caller passes `-StoreDir` | proven |

Scope matches the `Files:` lists; one-way doors honoured (`port` top-level integer, `PORT_RANGE`/`LAST_PORT` in
`ralphy-daemon/src/lib.rs`, `--port` is `Option<u16>`). No ADR or issue in user text.

Points judged: `setup` keeps `port` (`save_to` re-adds foreign keys; `store_port` keeps every key); a Windows
`WSAEACCES` on the probe lets the start go on and the daemon's own bind then fails (no silent fallback);
`daemon status` now prints the real port, which fixes a wrong line.

Findings:
1. `daemon/first_start/install_port.rs` `settle_port` with `daemon/describe.rs:35-38,82-88` (must-fix): on Windows
   `describe::answers` is a plain TCP connect, so a second account on a shared host with no stored port and no pid
   file sees the first account's daemon on 7257, stores 7257, and its start fails.
2. `daemon/locate.rs` `listen_port` (low): `PermissionDenied` on the probe goes on; the message is less helpful.
3. `install_port.rs` tests (note): no case pins stored over running.
4. `daemon.rs:180` vs `configured_port` (note): two paths to the store dir that agree today.

## Arbiter classification
| file:line | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `install_port.rs` `settle_port` | high | must-fix | yes (correctness) | yes | the plan's Context fixes the rule: this account's own running daemon |
| `locate.rs` `listen_port` | low | nice-to-have | no | - | the start still fails, only the message differs |
| `install_port.rs` tests | note | must-fix (folded into item 1) | yes (unpinned rule) | yes | one test, same file |
| `daemon.rs:180` | note | nice-to-have | no | - | consistent today |

## Fixes applied
Commit 004148ce `fix(cli): install keeps only this account's own running port`:
- `install_port.rs:17-22` new `own_daemon_answers(store, port)` = `describe::own_daemon_alive(store) &&
  describe::answers(store, port)`; `first_start.rs:73` passes it to `settle_port`; `describe.rs:59`
  `own_daemon_alive` is `pub(crate)`.
- Test `another_accounts_daemon_is_not_this_accounts_daemon` (no pid file, a listener on `127.0.0.1:0`, expects
  false). Red: `own_daemon_answers` drops `own_daemon_alive`.
- Test `choose_port_prefers_the_stored_port_to_the_running_one` (`== 7262`). Red: `running.or(stored)`.
Gates after the fix: Stage 3 verify green, workspace suite 4021/4021, doctests, `changelog --check`, `verify-all`.
No re-review: no stage is `critical` and the fix stayed in the finding's files.

## Resolved by the parent
None open.

## Pending
None.
