pass-with-fixes

## Reviewer verdict

Reviewer: light, over `5c7c6bd21..993f4cc53` and every check of the three stages.

Verdict: fail, one must-fix. Every check is green in its stamp (all three stamps were for the
HEAD tree) and has a located assertion:

- C1.1: `crates/ralphy-adapter-support/src/agent_state.rs:22`, the `pub use fold::{..}` re-export.
- C1.2–C1.4: `crates/ralphy-cli/src/hook/tests.rs:350-381`.
- C1.5, C1.8, C1.9, C1.15: `crates/ralphy-adapter-support/src/agent_state/tests.rs:97-155`.
- C1.6, C1.7: the Claude fixture row at `agent_state_mapping.json:874`, asserted by
  `crates/ralphy-agent-claude/src/status/tests.rs:46` and `crates/ralphy-daemon/src/agent_state/claude.rs:102`.
- C1.10: `crates/ralphy-daemon/src/agent_state/tests.rs:449`, over the agy fixture rows at :95 and :110.
- C1.11: `crates/ralphy-daemon/src/agent_state/antigravity.rs:44`.
- C1.12, C1.13: `crates/ralphy-daemon/src/session/manager/tests/agent_state/background.rs:41-56`.
- C1.14, C3.13: the exit codes of `oversized --check` and `changelog --check`.
- C2.1–C2.3: `crates/ralphy-daemon/ui-tests/wb-consoles-view-state.test.mjs:138-148`.
- C2.4: `wb-consoles-view.part.html:86`. C2.5: `docs/design-system/consoles-view.md:76`.
- C3.1, C3.2: the OpenCode fixture rows at :184, :202, :220 and :242, asserted by
  `crates/ralphy-agent-opencode/src/status/tests.rs:43` and `crates/ralphy-daemon/src/agent_state/opencode.rs:140`.
- C3.3: `crates/ralphy-daemon/ui-tests/opencode-state-plugin.test.mjs:99-151`.
- C3.4, C3.5: the Codex fixture rows at :273 and :291, asserted by `crates/ralphy-agent-codex/src/status.rs:148`
  and `crates/ralphy-daemon/src/agent_state/codex.rs:116`.
- C3.6: `crates/ralphy-proc-util/src/hook_form/tests.rs:16`.
- C3.7–C3.9: `crates/ralphy-daemon/src/agent_state/copilot.rs:187-240`.
- C3.10–C3.12: `crates/ralphy-cli/src/hook/tests.rs:398-431`.

Scope: all 40 files are in a stage's `Files:` list or a reported deviation. Swept and One-way doors are
honoured. The fold copies and the map copies are equal inside their jscpd markers.

Findings:

1. `crates/ralphy-adapter-support/src/agent_state/fold.rs` `work` / `subagent_end` (the daemon copy too),
   must-fix. `work` swallows a lead `Work` while a background `working` shows and leaves `turn_ended` set.
   With OpenCode (no `TurnStart`), a new lead turn after the lead's idle, then the child's end, gives a
   false `done` in the middle of the turn. The done mark fires. ADR-0085 E4 allows `done` only when no new
   turn started. Copilot and Codex reach the same path when the vendor starts a turn by itself. No test
   covered it.
2. The same lines, should: when Claude or agy start a turn with no prompt event, the background detail
   and the row count stay until that turn's `Stop`. The state is right.
3. `crates/ralphy-agent-codex/src/status.rs:66-67` and the daemon's `codex.rs:52-53`, nice: a subagent that
   `codex exec` ends with no `SubagentStop` stays open until a session boundary. E4 accepts it; the
   operator's Codex live check measures it.
4. No other risk: no new `unwrap`/`expect` in production code, and no ADR in user-visible text.

## Arbiter classification

| `file:line` | Severity | Class | Defect? | Mechanical + in scope? | Reason |
|---|---|---|---|---|---|
| `agent_state/fold.rs` `work`/`subagent_end` | must-fix | must-fix | yes | yes | one obvious design (record that the lead acted); both fold copies and the OpenCode fixture are in the plan's files |
| `agent_state/fold.rs` `work` | should | nice-to-have | no | — | the state is right; only the detail is stale until the next `Stop` |
| `codex.rs:52-53` (both copies) | nice | nice-to-have | no | — | accepted by E4; the live check measures it |

## Fixes applied

- Finding 1, commit `1b4ad2ed0` `fix(agent-state): a subagent end after the lead acted is not done`.
  - `Fold` gains `lead_acted`. `work` sets it on the path that keeps a background `working`.
  - `turn_end`, `TurnStart` and `session_boundary` clear it.
  - `subagent_end` gives `working` (no detail) through the new `after_last_subagent` when the lead acted,
    else `done` as before.
  - Same text in both fold copies.
  - Tests: `a_subagent_end_after_the_lead_acted_is_working` (adapter unit test) and a new OpenCode
    fixture row (both fold copies).
  - Red: before the fix, the unit test and both OpenCode fixture tests failed. Dropping
    `self.lead_acted = true` fails only the unit test, 1 of 107.
  - After the fix, the Final gates ran again at `1b4ad2ed0`, all exit 0: `gate --fast`, the suite
    with 4784 tests passed, the doctests, `changelog --check`, and `verify-all` (23/23, 10/10, 20/20).

## Resolved by the parent

- Finding 2: kept as a recorded note. The ADR amendment's E3 says the next turn end decides again, so a
  stale detail during a turn the vendor started by itself ends at that turn's `Stop`. A later issue can
  clear the detail at the lead's first tool line if the operator wants it.
- Finding 3: kept. The operator's live check on #1390 (plan `## Context`, step 5) records what an
  interactive Codex console sends.

## Pending

None.
