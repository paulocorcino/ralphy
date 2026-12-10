# Stage 2 — The inventory of working trees and the origin record — Post-stage report

**Backlog items:** #1185
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w1.md

## Files changed

- `crates/ralphy-core/src/lib.rs` — `pub mod agent_worktrees;`.
- `crates/ralphy-core/src/agent_worktrees.rs` — new. Public: `OriginId::{Run, Console}` (`Display` gives
  `run:<id>` / `console:<id>`), `TreeKind`, `TreeState` (both serialize kebab-case), `Origin`, `Tree`,
  `inventory(start)`, `open_origin(start, &OriginId, vendor, owner_pid)`,
  `close_origin(start, &OriginId) -> Vec<String>` (the paths of the new trees). Private: `agent_state`
  (origin live, then live lock, then pending changes, then unique commits, else finished),
  `would_lose_commits`, `origin_is_live`, `kind_of`, `checkout_paths`, `attribute`.
- `crates/ralphy-core/src/agent_worktrees/record.rs` — new: `Record`, `OpenOrigin`, `load` (fail-open to an
  empty record on a missing, unreadable, invalid or other-version file), `save` (`NamedTempFile` in
  `.ralphy/`, then `persist`), `drop_unlisted`.
- `crates/ralphy-core/src/agent_worktrees/state.rs` — new: `pending_changes`, `unique_commits`,
  `lock_is_live` (with `pid_in`), `outside_root`.
- `crates/ralphy-core/src/agent_worktrees/tests.rs` — new: the 8 proofs, each on a real repo in a
  `tempfile` dir; the outside tree is in a second, sibling temp dir.

## Gate results

- Proofs C2.1–C2.8: `cargo nextest run -p ralphy-core --locked -E 'test(/agent_worktrees::/)'`: 8 passed.
- `cargo clippy -p ralphy-core --all-targets --locked -- -D warnings`: pass. `cargo fmt`: applied.
- `RUSTDOCFLAGS="-D warnings" cargo doc -p ralphy-core --no-deps`: pass.
- `xtask complexity --check --base main`: pass, no new function at 7 or more.
- `python docs/lint/gate.py added --base main`: 0 sites (run before the commit).
- `gate --fast` and the ralphy-core suite: run by the verify script after the commit.

## Acceptance criteria audit

- [x] C2.1 a primary, a Checkout, a recorded tree and a tree made by hand list as `primary`, `checkout`,
  `agent-worktree`, `operator`.
- [x] C2.2 open `run:r1`, add a tree and a Checkout, close: one entry, origin `run:r1`, vendor kept,
  `branch_created: true`, the origin no longer open.
- [x] C2.3 a tree added after the only origin closed: no origins, kind `operator`, state `not-agent`.
- [x] C2.4 four recorded trees give `pending-changes`, `unique-commits`, `locked-live` (lock reason names
  the test's own pid) and `finished`.
- [x] C2.5 a lock reason with no `pid <n>`, and a bare `locked`, both give `locked-live`.
- [x] C2.6 after `git worktree remove` by hand, the next `open_origin` writes a record with no tree entry.
- [x] C2.7 a tree made while `run:r1` and `console:c1` are open has both origins; while the console is still
  open its state is `origin-live`, and `finished` after it closes.
- [x] C2.8 a tree in a sibling temp dir has `outside_root: true`; one under `<primary>/.claude/worktrees/`
  and the primary have `false`.

Red runs (each mutation alone, against every `agent_worktrees::` test; only the named test failed):
- `agent_worktrees.rs` `kind_of` returns `Operator` for a Checkout → `inventory_sorts_checkout_agent_and_operator_trees`
- `agent_worktrees.rs` `close_origin` drops `&& !checkouts.contains(..)` → `a_closed_origin_records_only_new_trees_that_are_not_checkouts`
- `agent_worktrees.rs` `inventory` computes the agent state for operator trees too → `a_tree_made_by_hand_has_no_origin`
- `state.rs` `unique_commits` returns `false` → `states_name_changes_commits_live_locks_and_finished_trees`
- `state.rs` `lock_is_live` `is_none_or` → `is_some_and` → `an_unreadable_lock_reason_counts_as_alive`
- `record.rs` `drop_unlisted` does nothing → `a_record_entry_whose_tree_git_no_longer_lists_is_dropped`
- `agent_worktrees.rs` the other open origins are filtered out at close → `two_overlapping_origins_both_record_the_tree`
- `state.rs` `outside_root` canonical arm returns `false` → `a_tree_outside_the_primary_root_is_marked_outside`

## Decisions

- **The origin id is an enum, `OriginId::{Run(id), Console(id)}`,** written to the record as its `Display`
  string (`run:<id>`). Rejected: a `&str` parameter, because the set of origins is closed and AGENTS.md
  wants a closed set as an enum; the record keeps strings so its JSON shape is the plan's door.
- **A tree found at the close of one origin also gets every other open origin that did not know the tree
  when it opened** (D5 "a new tree gets both origins"). The tree is then `origin-live` until the last
  origin ends. Rejected: attributing only the origin that closes, because between the two closes the tree
  would read `finished` while the console that may have made it is still running, and the collector of
  Stage 3 would remove it.
- `Origin.created` is the time the closing origin found the tree (the tree was made between the open and
  that time). `branch_created` is true when the tree has a branch and it was not in the origin's
  snapshot of local branches.
- A Checkout whose folder is gone still counts as a Checkout: `checkout_paths` clears `prunable` before
  `select_workbench`, which skips prunable entries for `list`.
- With the folder gone, `would_lose_commits` checks the tree's branch from the primary; a detached tree
  with no folder has nothing left to lose. `pending_changes` is not asked for a missing folder.

## Deviations from plan

- **`unique_commits` uses `--exclude=<own branch>`, not `--exclude=refs/heads/<own branch>`.** Measured
  with git on Windows: with the full ref name the exclude matches nothing, the own branch hides every
  commit, and C2.4's `unique-commits` tree read `finished`. git-rev-list(1) says a pattern before
  `--branches` does not begin with `refs/heads`. A remote-tracking branch of the same name
  (`origin/<b>`) is not excluded, so a pushed commit still counts as kept elsewhere.
- `rev-list` runs with `--max-count=1`: one commit is enough to answer.
- The proofs were written with the implementation in one pass, not each before its code; each was then
  seen red alone by the mutations above.
- No file outside the stage's list changed.

## Surprises / notes

- For Stage 3: `Tree` has no lock reason and no `prunable` flag; the collector can read
  `checkouts::entries` (crate-private) for those, and `Origin.branch_created` for the `branch -d` rule.
  `close_origin` returns the new paths, which W2's end-of-item check can use for D6.
- An origin whose owner died without `close_origin` stays in `open` for good (it is "ended" by D9a's
  pid rule, so it blocks nothing). Nothing drops it yet; the trees it made are never attributed. A later
  stage may want `open_origin`/`close_origin` to close dead origins first.
- The record is read-modify-written without a lock: two processes that close at the same moment can lose
  one write. The plan accepts this (whole-file write by temp file and rename).
