# Stage 2 - The Consoles view row shows the background count - Post-stage report

**Backlog items:** #1386
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** background-tasks-1385.md

## Files changed
- `docs/design-system/consoles-view.md`: the `.console-row-count` entry.
- `crates/ralphy-daemon/assets/ui/globals-sessions.d.ts`: `AgentStateBlock.background?`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view-state.ts`: `agentOf` returns `background`; new `countText`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.ts`: `rows()` adds `count`.
- `crates/ralphy-daemon/assets/ui/wb-consoles-view.part.html`: the count span before the state slot.
- `crates/ralphy-daemon/assets/ui/styles/02-rail-sidebar.css`: `.console-row-count` rule.
- `crates/ralphy-daemon/ui-tests/wb-consoles-view-state.test.mjs`: C2.1-C2.3.

## Gate results
Whole ui-tests suite: 2061 pass, 0 fail. Other gates run by the verify script.

## Acceptance criteria audit
C2.1-C2.3 pass as ui-tests; C2.4 and C2.5 by grep.

## Deviations from plan
None.

## Surprises / notes
None.
