# Stage 3 - OpenCode, Copilot and Codex fold subagents by start and end - Post-stage report

**Backlog items:** #1388, #1389, #1390
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** background-tasks-1385.md

## Files changed
- `crates/ralphy-daemon/src/agent_state/opencode.rs`, `crates/ralphy-agent-opencode/src/status.rs`: a child's `session.status` is `SubagentStart`, its `session.idle` is `SubagentEnd`.
- `crates/ralphy-agent-opencode/tests/fixtures/agent_state_mapping.json`: four D7.7 rows.
- `crates/ralphy-daemon/ui-tests/opencode-state-plugin.test.mjs`: the child-lines test for the 1.x and 2.x plugins. Both plugins already wrote `agent_id`, so no plugin changed.
- `crates/ralphy-daemon/src/agent_state/codex.rs`, `crates/ralphy-agent-codex/src/status.rs`: `SubagentStart` and `SubagentStop` arms, doc comment.
- `crates/ralphy-agent-codex/tests/fixtures/agent_state_mapping.json`: two D7.7 rows.
- `crates/ralphy-proc-util/src/hook_form.rs`, `hook_form/tests.rs`: `CODEX_STATUS_EVENTS` is `[&str; 9]`.
- `crates/ralphy-daemon/src/agent_state/copilot.rs`: two events, two arms, `--event` handlers, three tests.
- `crates/ralphy-cli/src/cli/hook.rs`, `main.rs`, `hook.rs`, `hook/tests.rs`: `--event` flag and `status_line_for_event`.
- `changelog.d/1385.md`: fix fragment.

## Gate results
Targeted tests pass; the verify script runs the gates.

## Acceptance criteria audit
C3.1-C3.13 each have a named passing proof.

## Deviations from plan
None. Tests were written after the maps; red was shown by mutation instead.

## Surprises / notes
Mutations seen red alone: Copilot `SubagentStop` arm removed, `--event` omitted from handler, `.or(event)` removed, payload/argument order swapped, `SubagentStop` dropped from the Codex list, OpenCode child idle arm removed, Codex `SubagentStart` arm removed.
