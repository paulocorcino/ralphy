# Stage 1 — The queue run fails an item whose agent left a tree outside the project — Post-stage report

**Backlog items:** #1186
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w2.md

## Files changed
- `crates/ralphy-cli/src/runstate/event.rs` — split commit `6fef1ac1`: the five skip arms moved to
  `event/skip.rs`; the main match falls through to `skip::skip_runevent`, then `run_level_runevent`.
- `crates/ralphy-core/src/runner/queue_run.rs` — `mod worktree_check;`; `QueueRun::issue` takes
  `trees_outside_before()` right before `execute` and calls `check_trees_outside` after
  `stop_if_requested`, before `protocol`.
- `crates/ralphy-core/src/runner/queue_run/worktree_check.rs` — new: the setting is read before
  execute (so the agent cannot turn it on for its own item); the list is the trees outside the root at
  the start of the item; a new one ends the item `Skipped` with `AgentWorktreeOutside { path }` and
  `Early::Next`. A failed listing logs a warning and passes.
- `crates/ralphy-core/src/runner/types.rs` — `SkipReason::AgentWorktreeOutside { path: String }`, wire
  `agent_worktree_outside`; `SkipReason` is no longer `Copy`.
- `crates/ralphy-core/src/repo.rs` — `Repo::worktree_paths` (default empty) returns the paths of the
  trees outside the root of the primary; `GitRepo` reads them from `agent_worktrees::inventory`
  (`Tree.outside_root`), so the outside rule stays in one place.
- `crates/ralphy-core/src/emit.rs` — `AGENT_WORKTREE_OUTSIDE_MSG` ("the agent left a working tree
  outside the project") and `agent_worktree_outside(number, path)`.
- `crates/ralphy-cli/src/runstate/roundtrip/issue.rs` — the round trip row of the new event.
- `crates/ralphy-core/tests/queue/agent_worktree.rs` — `OutsideTreeAgent` and the four tests of
  C1.1–C1.4.

## Gate results
- `cargo clippy -p ralphy-core -p ralphy-cli --all-targets --locked -- -D warnings`: pass.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297 passed.
- `xtask oversized --check`: pass. `xtask complexity --check --base main`: pass, no new function at 7+.
- Proofs C1.1–C1.5: pass (see the verify stamp for the run after the commit).

## Acceptance criteria audit
- C1.1 `an_item_that_left_a_tree_outside_ends_non_green_with_its_path`: status `Skipped`, not closed,
  `AgentWorktreeOutside { path }` whose path ends with the tree's folder name in git's spelling.
- C1.2 `the_tree_left_outside_is_still_there_after_the_item`: the tree's file stays and `inventory`
  (git's list) still names the tree.
- C1.3 `with_allow_outside_on_the_same_item_ends_green_and_is_recorded`: `Done`, closed, no skip; the
  record gives the tree the origin `run:<stamp>` and marks it outside.
- C1.4 `a_tree_left_by_an_earlier_item_does_not_fail_the_next`: the setting is on for item 1, whose
  agent turns it off after it leaves its tree; item 2 runs with the check on and closes green. With the
  setting on for both items the test could not fail, so the agent turns it off.
- C1.5 `every_decoder_arm_has_a_pin`: pass; the new message is in `EMIT_OWNED_MESSAGES`.

Red runs (one mutation each, undone by editing back):
- `worktree_check.rs` `path` → `String::new()` fails only C1.1.
- `worktree_check.rs` an added `remove_file(<tree>/draft.txt)` fails only C1.2.
- `worktree_check.rs` `if allowed` → `if allowed && false` fails C1.3 (and C1.4).
- `worktree_check.rs` `!before.contains(p)` → `![].contains(p)` fails only C1.4.
- `event/skip.rs` new arm kind → `SkipKind::VerifyFailed` fails `roundtrip_skip_reasons`.

## Deviations from plan
Decision: the child module of the split is `event/skip.rs`, not `event/worktree.rs`. The family of
arms the decoder already had is the skip events; a module named `worktree` holding the blocked-by,
stop-before, human-return and verify arms would name none of them. The new arm is a skip, so it joins
that module. Rejected: `event/worktree.rs` — its name does not match the arms it holds.

Consequences outside the file list (no design choice):
- `crates/ralphy-cli/src/runstate/event/skip.rs` — the child module of the split (replaces
  `event/worktree.rs`), with the new decoder arm.
- `crates/ralphy-cli/src/runstate/capture/tests.rs` — the pin `every_decoder_arm_has_a_pin` counts the
  arms of both decoder files (split commit) and pins the new message literal; its counts in comments.
- `crates/ralphy-cli/src/runstate.rs` — `SkipKind::AgentWorktreeOutside` and its wire name: the decoder
  arm needs a kind.
- `crates/ralphy-cli/src/ui/render/line.rs` — the exhaustive `skip_label` match: "skipped (working tree
  left outside the project)".
- `crates/ralphy-cli/src/run/summary.rs` — `r.skip.as_ref().map(SkipReason::wire)`: `SkipReason` is no
  longer `Copy`.
- `docs/events.md` — the `issue.skipped` kind list names `agent_worktree_outside`.

## Surprises / notes
- The collector at the end of the run removes a finished outside tree (clean, no unique commits). The
  tests make the agent leave a file in the tree, which is what makes the tree hold work; a clean tree
  left outside still fails the item, and the collector then removes it.
- `Repo::worktree_paths` runs `inventory`, which also reads the state of each Agent worktree (one
  `git status` per tree), twice per item while the setting is off.
- The `RunEvent::Skipped` event carries no path; the path is in the log line's `path` field and in the
  run's `IssueResult`.
