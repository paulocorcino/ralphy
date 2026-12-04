# fail

## Reviewer verdict

Verdict: **fail**

1. **High — `crates/ralphy-daemon/src/routes/api_sessions.rs:152`; related `src/routes/ws_session/upgrade.rs:155`: Same-id sessions for the same peer project remain indistinguishable across hosts.**
   Create a locally hosted free console for peer project `P/path-old` with local id `1`, and a peer-hosted session for that project with peer id `1`. After rekey, both listing rows have repo `P/owner/new`, but different `daemon_id` values. Closing the peer session sends `id=1&repo=P/owner/new`; the local canonical comparison succeeds first and terminates the local console. Watch/reattach/takeover similarly selects the local session through `locally_owned`, bypassing peer relay.

   The current input cannot distinguish these intentions: `CloseQuery` contains only `id`/`repo`; `SessionQuery` has no hosting-daemon discriminator, and its record is ignored for id reattach. `wb-console-spawn.ts:421` passes only id and project ref to `closeUrl`; `wb-session-route.ts:208` likewise serializes reattach without the known host identity. This ambiguity existed for equal exact keys before this delivery; the modified alias comparisons preserve it across rekey and leave Stage 5’s collision-isolation acceptance incomplete. The new integration fixture avoids this topology by giving the local peer-project console id `2` while the peer session has id `1`. Correct ownership requires a contract decision; the existing request carries insufficient information.

2. **Medium — `crates/ralphy-daemon/assets/ui/wb-projects-rekey.ts:30`: Peer selection does not follow locally hosted peer-project consoles.**
   `openAfterSessions` requires the session host to equal the daemon prefix of the selected project. A locally hosted free console legitimately has `daemon_id=local` and `repo=peer/path-old`, so this filter excludes it.

   Reproduced read-only with the actual `loadShell`, `projectsStore.refreshLive()` and `loadFleet()`: supply that old session, then the same host/id/record with canonical repo `peer/owner/new`, and a canonical fleet row. The result is `openSlug=peer/path-old`, a project list containing only `peer/owner/new`, and `hasOpen() === false`. The console remains live, but the selected project loses its row and associated panels. This violates Stage 6’s peer-selection acceptance. Its new test covers only peer-hosted sessions, missing the supported local-host topology.

Platform evidence remains pending as documented: native macOS Cmd+Backspace and Linux/macOS release checks. The recorded final Windows gate passes.

## Arbiter classification

| file:line | Severity | Class | Defect? | Mechanical and in scope? | Reason |
| --- | --- | --- | --- | --- | --- |
| `crates/ralphy-daemon/src/routes/api_sessions.rs:152`; `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs:155` | High | human-judgment | yes | no | The current request cannot identify the intended host. Correct isolation needs a contract decision and callers outside the Stage 5 scope. |
| `crates/ralphy-daemon/assets/ui/wb-projects-rekey.ts:30` | Medium | must-fix | yes | yes | Match session rows by their existing host, id and record, independently of the peer project's prefix. Both source and owner test are in the Stage 6 scope. |

## Fixes applied

The one permitted fix round corrected the Medium finding in commit
`943789cdf6bb7cb33da6ae5ac88612ac0233d10f`.

- `crates/ralphy-daemon/assets/ui/wb-projects-rekey.ts:30`: find the old row with its actual host and match the new row to that same host. Keep the project prefix, session id and record controls. This fixes the reviewer's locally hosted peer-project selection case.
- `crates/ralphy-daemon/ui-tests/wb-projects-rekey.test.mjs:66`: extend the existing read-order owner with locally hosted consoles and host, id, record, prefix and ambiguity controls.
- The regression failed alone on the original production rule. With that rule restored, the full UI suite had 1,737 passes and exactly this owner failed. The corrected focused file passes all seven tests.
- Mutation evidence: `target/review-rekey-mutation-focused.log` and `target/review-rekey-mutation-ui.log`.
- Affected type, lint, complexity, type-aware lint, format, size and whitespace checks passed.
- The parent reran the complete end-to-end verifier after the fix. It exited 0 with 10/10 checks: full gate, seven reports and a clean tree. Full log: `docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-stage-e2e-full-20261203-111453-554.log`; wrapper: `docs/plans/logs/ade-fixes-and-lint-pins-1132-1137-post-fix-e2e.log`.
- No Stage 5 routing or guard code changed in the fix round, and neither file was outside the finding's declared targets. The conditional second reviewer pass was therefore not required.

## Pending

### High: hosting-daemon ambiguity

- Locations: `crates/ralphy-daemon/src/routes/api_sessions.rs:152` and `crates/ralphy-daemon/src/routes/ws_session/upgrade.rs:155`.
- Original finding: "Same-id sessions for the same peer project remain indistinguishable across hosts."
- A locally hosted free console and a peer-hosted session can share both their numeric id and project ref. The current close or reattach request then cannot express which hosting daemon the user selected. The local comparison can close or select the local console when the intended target was remote.
- Arbiter reason: this is a real contract defect, and its fix requires a design decision and callers beyond Stage 5's declared files. The existing exact-key ambiguity predates this delivery, but the delivery's ownership acceptance remains incomplete.
- Suggested action: decide the hosting-daemon discriminator and compatibility behavior for close, watch, reattach and takeover requests; approve the expanded client, route, protocol-documentation and regression-test scope before implementation. The relevant client construction is in `wb-session-route.ts:208`, `wb-session-route.ts:318` and `wb-console-spawn.ts:421`.
- This unresolved High finding blocks the plan. No routing-contract change was made during the fix round.

Native macOS Cmd+Backspace and the Linux/macOS release checks remain pending
before release, as recorded in the stage reports. No remote workflow was
dispatched, no code was pushed, and the installed daemon was not updated.

The original seven-stage delivery ends at
`2bd1f7fa2e55e19e18ba94cec7f5cd73f80a8bc7`. All seven stage-range audits
passed before the review fix. The final automated gate is green; the review
verdict remains fail because the High ownership finding is unresolved.
