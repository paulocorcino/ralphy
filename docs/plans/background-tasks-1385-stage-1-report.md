# Stage 1 — The fold keeps a console working while a background task runs (Claude, agy) — Post-stage report

**Backlog items:** #1386 (hook, fold, agent block), #1387
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** background-tasks-1385.md

## Files changed

Split commit (`refactor(agent-state): split the fold files before the background rule`, no behaviour change):
- `crates/ralphy-adapter-support/src/agent_state.rs` — the jscpd-marked fold block moved out; `mod fold;` and
  `pub use fold::{Cause, Fold, MapFn, Observed, Signal, State, StatusLine, WaitKind};` keep every public path.
  The jscpd comment over `read_lines` now names `ralphy-daemon/src/agent_state/tail.rs`.
- `crates/ralphy-adapter-support/src/agent_state/fold.rs` — new: the moved fold block.
- `crates/ralphy-daemon/src/agent_state/fold.rs` — the daemon-only part after `jscpd:ignore-end` moved out;
  `mod console;` and `pub use console::APPROVED;`. Its comment names the adapter's new `agent_state/fold.rs`.
- `crates/ralphy-daemon/src/agent_state/fold/console.rs` — new: `APPROVED`, `operator_input`, `apply_line`,
  `model`, `tool`, `lead`, `next_tool`.
- `crates/ralphy-daemon/src/agent_state.rs` — `Tail` and its impl moved out; `mod tail; pub use tail::Tail;`.
- `crates/ralphy-daemon/src/agent_state/tail.rs` — new: the moved `Tail`, its jscpd-marked `read_lines` included.
- `crates/ralphy-daemon/src/agent_state/tests.rs` — consequence: `use std::path::{Path, PathBuf};` (it took
  `PathBuf` from the parent's import, which moved to `tail.rs`). The verify script lists this file for the split.

Feature commit (`feat(agent-state): a background task keeps the console working`):
- Both fold copies (`ralphy-adapter-support/src/agent_state/fold.rs`, `ralphy-daemon/src/agent_state/fold.rs`),
  the same text inside the jscpd markers: `StatusLine.background`, `.background_subagents`, `.background_busy`
  (parsed as a JSON number and a JSON bool); `Signal::SubagentStart` and `Signal::SubagentEnd`, matched before the
  `_ if !self.is_lead(line)` arm; `Shown.background`; `Fold.subagents` (`BTreeSet<String>`) and `Fold.turn_ended`.
  Small functions: `background_of`, `tasks`, `Shown::background`, `Fold::session_boundary`, `turn_end`,
  `open_subagents`, `subagent_start`, `subagent_end`, `shows_background`, `behind_wait`; `work` reuses
  `behind_wait`.
- `crates/ralphy-daemon/src/agent_state/fold/console.rs` — `Fold::background()` beside `model()`; `next_tool` keeps
  the tool on `SubagentStart` and `SubagentEnd`; `operator_input`'s `Shown` gains `background: None`.
- `crates/ralphy-daemon/src/agent_state.rs` — `AgentState.background: Option<u32>`
  (`#[serde(default, skip_serializing_if = "Option::is_none")]`), `None` in `unreported` and `render`.
- `crates/ralphy-daemon/src/session/manager/agent_status.rs` — `shown_at` copies `fold.background()` into
  `block.background` only when `block.state` is `working`.
- `crates/ralphy-cli/src/hook.rs` — `status_line` extends the line's object with `background_fields`:
  `claude_background` (`background` = length of `background_tasks`, `background_subagents` = entries with `type`
  `subagent`) and `antigravity_background` (`fullyIdle: false` gives `background: null`, `background_busy: true`).
  No key when the vendor did not send the field. `antigravity_fields` carries `fullyIdle` through.
- `crates/ralphy-cli/src/hook/tests.rs` — C1.2, C1.3, C1.4.
- `crates/ralphy-adapter-support/src/agent_state/tests.rs` — C1.5, C1.8, C1.9, C1.15 (a map with subagent events).
- `crates/ralphy-agent-claude/tests/fixtures/agent_state_mapping.json` — one D7.7 row (C1.6, C1.7).
- `crates/ralphy-daemon/tests/fixtures/antigravity_agent_state_mapping.json` — two rows (C1.10).
- `crates/ralphy-daemon/src/agent_state/antigravity.rs` — `#[cfg(test)] mod tests` with C1.11; the map is unchanged.
- `crates/ralphy-daemon/src/session/manager/tests/agent_state.rs` — one line: `mod background;`.
- `crates/ralphy-daemon/src/session/manager/tests/agent_state/background.rs` — new: C1.12, C1.13.
- `crates/ralphy-daemon/src/attention/tests.rs` — consequence: the `AgentState` literal gains `background: None`.

## Gate results

Run before the commit; the verify script runs them again after it.
- `cargo fmt --all --check`: pass
- `cargo clippy --locked -p ralphy-adapter-support -p ralphy-agent-claude -p ralphy-cli -p ralphy-daemon --all-targets --all-features -- -D warnings`: pass
- `cargo run -q -p xtask -- oversized --check`: pass
- `cargo run -q -p xtask -- complexity --check --base main`: pass (no function over 10, 0 exceptions)
- `npx -y jscpd@5.4.3 --baseline-from-ref main --fail-on-new-clones 0 crates`: pass
- nextest with the verify script's filter: 351 run, 351 passed
- Split commit: `cargo nextest run --locked -p ralphy-adapter-support -p ralphy-daemon -E "test(/agent_state/)"`
  41 passed; `-p ralphy-agent-claude -p ralphy-adapter-support` 229 passed

## Acceptance criteria audit

Each new test was seen red alone: with each mutation, only its own test failed (351 run, 350 passed).
- [x] C1.1 `pub use fold::` in the adapter's `agent_state.rs`
- [x] C1.2 `the_status_line_counts_claude_background_tasks` (red: count every task as a subagent)
- [x] C1.3 `a_stop_without_background_tasks_writes_no_background_key` (red: always insert `background`)
- [x] C1.4 `an_agy_stop_that_is_not_fully_idle_is_busy` (red: drop the `background_busy` insert)
- [x] C1.5 `a_turn_end_with_background_tasks_keeps_working` (red: shells counted as 0 in `tasks`)
- [x] C1.6 `fold_matches_the_shared_mapping_fixture` (red: adapter parse reads `background_subagent`)
- [x] C1.7 `fold_matches_the_claude_mapping_fixture` (red: daemon parse reads `background_subagent`)
- [x] C1.8 `the_last_subagent_end_after_the_turn_end_is_done` (red: `!self.turn_ended` inverted)
- [x] C1.9 `a_session_boundary_closes_open_subagents` (red: no `subagents.clear()`)
- [x] C1.10 `the_antigravity_map_matches_its_fixture` (red: daemon `work` ignores `shows_background`)
- [x] C1.11 `a_stop_that_is_not_fully_idle_reads_background_task` (red: detail "background")
- [x] C1.12 `the_agent_block_carries_the_background_count` (red: `shown_at` sets no count)
- [x] C1.13 `a_stop_with_background_tasks_is_not_a_turn_end` (red: a working after working counts as a turn end)
- [x] C1.14 `oversized --check`
- [x] C1.15 `a_subagent_end_behind_a_wait_keeps_the_wait` (red: `subagent_end` skips `behind_wait`)

## Deviations from plan

- `crates/ralphy-daemon/src/agent_state/tests.rs` is touched by the split commit (cause: its `PathBuf` came from
  the parent's import, which moved to `tail.rs`). It is outside the stage's file list but inside the verify
  script's split list.

## Decisions

- **A late tool line after a background turn end changes nothing.** C1.10 needs the late `PostToolUse` of `agy`'s
  background command (mapped to `Work`) to change nothing, but `Work` gave `working` with no detail, which is a
  new detail. Shape: `Fold::work` returns `None` while no wait is open and `shows_background()` holds (the lead's
  turn ended and the shown state is a `working` with a detail); a `Work` line in any other case clears
  `turn_ended`, because a lead tool line after a `done` is a new turn (`agy` has no `TurnStart`). Rejected: a
  change in the `agy` map — the plan fixes the map, and a `MapFn` has no memory. Rejected: `Work` never clearing
  `turn_ended` — `agy` would then keep every later turn "ended", and a subagent's end in a later turn (E4) would
  give `done` in the middle of that turn. Consequence: during a turn the vendor starts by itself with no
  `UserPromptSubmit` (Claude, after a background task ends), the background detail stays until that turn's
  `Stop`.
- A non-last subagent end after the turn ended updates the count ("2 subagents" to "1 subagent"); the plan only
  fixed the last one.

## Surprises / notes

- Stage 3 maps OpenCode, Copilot and Codex to `SubagentStart` / `SubagentEnd`. `Fold::work` clears
  `turn_ended` on a lead `Work` after a `done`, so a vendor whose new turn starts with a `Work` line (no
  `TurnStart`) is handled.
