# pass-with-fixes

## Reviewer verdict

Verdict: **fail**

1. **High — `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts:202`; related `wb-desk-restore.ts:175`: Restore discards the authoritative session host.**

   The attach verdict contains the matched live session, but passes only its id/project and the unchanged saved record into `spawnWindow`. The new request construction consequently uses the saved `daemonId`.

   Read-only reproduction through real `createDeskRestore.restoreDesk()` confirmed that a live peer session with a saved null host produces no destination; a saved local host produces the local destination despite the live row naming the peer. With matching ids/projects on both hosts, the former is refused as ambiguous and the latter attaches to the wrong local console. Subsequent takeover or close can therefore affect that local console.

   The current spawn regression supplies the correct saved host directly, so it does not exercise this restore boundary. This leaves Stage 8’s initial-restore acceptance incomplete.

2. **Medium — `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts:225`, `:305`: Project-peer availability still gates a locally hosted console.**

   `peerDaemon` comes from the project prefix, and its group controls terminal start/reconnect even when the known session destination is local.

   Read-only reproduction through real `createTerminal` with `daemon=LOCAL`, `repo=PEER/owner/peer`, and an unavailable project peer produced zero channels and entered hold. The reachable control produced one channel carrying `daemon=LOCAL`. Thus a live local console cannot restore or reconnect while its project peer is unavailable.

   This behavior predates Stage 8 and remains in the touched client owner; it is a retained host/project conflation, not a newly introduced regression.

The shared daemon resolver and forwarding address the original request ambiguity when callers supply the correct host. The Medium project-selection correction remains intact.

Recorded full-gate evidence passes all executed rows; the final wrapper passes 11/11 checks. These browser cases are outside that coverage. Native macOS Cmd+Backspace and Linux/macOS release checks remain pending.

No files changed. Operator PID 24312 remained running with its original executable and start time.

## Arbiter classification

| file:line | Severity | Class | Real defect? | Mechanical and in scope? | Reason |
| --- | --- | --- | --- | --- | --- |
| `crates/ralphy-daemon/assets/ui/wb-desk-restore.ts:175`; related `wb-console-spawn.ts:202` | High | **must-fix** | yes | yes | The matched live row supplies the authoritative host, but restore discards it and spawn uses saved metadata. This violates Stage 8’s explicit initial-restore contract and can select another session. Passing and retaining the existing row host requires no contract decision; both source files and relevant test files are declared. |
| `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts:225,305` | Medium | **must-fix** | yes | yes | Availability and peer-strip decisions capture the project prefix although the existing session has a known host. This incorrectly holds locally hosted sessions when the project’s peer is unavailable. Stage 8 already specifies host authority and unchanged launch semantics. The correction fits the listed client files without changing `peerGate`, fleet ownership or the protocol. |

Reviewer_001 had closed with a pending contract decision. The user then
authorized the new Stage 8 contract and client work. Reviewer_002 is the
first gate for that separately authorized follow-up stage. Its one permitted
fix round was available and was used for these two in-scope findings.

## Fixes applied

### High - Preserve the authoritative restored host

Commit `660a529df10b3172aa260c75da3bd229feb8c7ad` fixes the restore finding.

- `crates/ralphy-daemon/assets/ui/wb-desk-restore.ts:176` carries the matched live row's daemon in the request and overrides stale saved daemon/environment metadata.
- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts:490` retains that destination on the window before any session announcement, including dormant birth and an early close.
- The real restore -> spawn -> terminal owner in `crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs:212` covers absent and stale saved hosts, known anonymous local, dormant wake, early close and reconnect.
- Dropping the live-row host from the restore request and carry fails the owner alone. The complete UI mutation suite has 1,738 passes and exactly that one failure among 1,739 tests. The mutation was reverted.
- Evidence: `target-host-routing/reviewer002-high-alone.log` and `target-host-routing/reviewer002-high-suite.log`.

### Medium - Gate the session host, not the project peer

The same commit fixes availability, strip actions and refusal classification.

- `crates/ralphy-daemon/assets/ui/wb-console-spawn.ts:223` reads the current host at use time. Its strip getter, wake action, refusal decision and `peerGroup` callback at line 311 follow that host.
- Fresh launches retain their project-routing behavior until a session host is known. Unknown and known empty hosts remain distinct; dormant windows keep their known host.
- The real factory/terminal owner in `crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs:294` covers reachable/unreachable hosts, local versus project peer, host Q versus project P, a changed announcement, sleep/wake, strip actions, fallback watch and fresh-launch refusal controls.
- Restoring project-prefix availability gating fails this owner alone. The complete UI mutation suite has 1,738 passes and exactly this one failure among 1,739 tests. The mutation was reverted.
- Evidence: `target-host-routing/reviewer002-medium-alone.log` and `target-host-routing/reviewer002-medium-suite.log`.

### Verification

- Focused UI: 44 passed. Affected types, lint, type-aware lint, format, size, debt and whitespace checks passed.
- Affected daemon source pins passed: 220 selected tests. Their command ran immediately after the commit because the parent's request arrived during the commit operation; it made no source changes.
- The parent reran the full end-to-end verifier after the correction. It exited 0 with 11/11 checks: full gate, eight reports and clean tree.
- Final full gate: all executed rows ok; the documented full-mode source-pins skip remains. UI: 1,739 passed. Rust: 3,657 product/workspace tests plus 297 xtask tests, 3,954 total; 14 existing skips and five existing leaky annotations. Doctests passed.
- Full log: `docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-stage-e2e-full-20261203-201740-857.log`.
- Wrapper: `docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-reviewer-002-final-e2e.log`.
- All eight stage-range audits passed, with Stage 8 audited through the correction commit. Evidence: `docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-reviewer-002-final-audits.json`.
- The fix round changed only the two declared source files and the declared restore owner test. It changed no Stage 5 routing/guard code and no file outside its finding targets. The conditional additional review was not required.

## Pending

No unresolved implementation finding remains. The user-authorized Stage 8
commits `7cce31a8` and `e17fac3b` address reviewer_001's High hosting-daemon
contract finding. Commit `660a529d` addresses both client findings above.
The earlier Medium project-selection fix `943789cd` remains in place.

Release-only platform evidence still needs completion before a tag:

- Native macOS browser check for Cmd+Backspace in the Files tree.
- Linux and macOS release-workflow tests for the changed behavior. No remote workflow result is claimed here.

The operator daemon stayed running: PID 24312, started
2026-11-28 07:46:05, executable `C:/Users/PICHAU/.cargo/bin/ralphy.exe`.
The parent compared the process start time after the final gate against its
baseline and found it unchanged. Snapshots are
`docs/plans/logs/stage-8-operator-daemon-baseline.json` and
`docs/plans/logs/stage-8-operator-daemon-final.json`.
All follow-up Cargo builds used `target-host-routing`; the installed daemon
was neither updated nor restarted.

Reviewer_001 is unchanged and remains historical evidence. This new immutable
sequence records the authorized follow-up, the one fix round and the final
green verification.
