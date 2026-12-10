# Stage 1 — One safe removal by path, shared with the Checkout removal — Post-stage report

**Backlog items:** #1185
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w1.md

## Files changed

- `crates/ralphy-core/src/checkouts.rs` — split commit `f01c3f21` moved `remove`, `RemoveError` and
  `branch_kept_why` out (`pub use remove::{remove, RemoveError}` keeps the public paths). Stage commit:
  `Entry.lock_reason: Option<String>`, set by the new `read_lock` (the text after `locked `; a bare `locked`
  gives `None`).
- `crates/ralphy-core/src/checkouts/remove.rs` — new. `pub fn remove(start, name)` keeps its own gates (found
  by name, not locked) and calls `pub(crate) fn remove_tree(primary, path, branch: Option<&str>)`: folder
  exists, clean tree, `unlink_shares`, `git worktree remove <path>` without `--force`, then `branch -d` (in
  `delete_merged_branch`) when a branch is named and still exists. `tree_name` names a refusal after the
  folder.
- `crates/ralphy-core/src/checkouts/tests.rs` — `mod remove_tree;` and `parse_porcelain_keeps_the_lock_reason`.
- `crates/ralphy-core/src/checkouts/tests/remove_tree.rs` — new: `remove_tree_refuses_a_dirty_tree_by_path`
  and `remove_tree_removes_a_clean_tree_by_path_and_keeps_an_unnamed_branch`, both on a tree in a sibling
  temp dir outside the repo.

## Gate results

- Proofs: C1.1, C1.2, C1.3 pass (`cargo nextest run -p ralphy-core --locked -E 'test(/checkouts::/)'`:
  15 passed). C1.4: `remove.rs` names neither `"--force"` nor `"-D"`.
- `cargo clippy -p ralphy-core --all-targets -- -D warnings`, `cargo fmt --check`, `xtask complexity --check
  --base main` (no function over 10; `read_attribute` stays at 7) and `xtask oversized --check`: pass.
- `gate --fast` and the ralphy-core suite: run by the verify script after the commit. Its first run failed
  two rows on the new lines: `doc` (the public doc of `remove` linked the crate-private `remove_tree`) and
  `lint-added` (`entries[0]` is `clippy::indexing_slicing`, a debt rule new lines must meet). Fixed: plain
  backticks, and `entries.first().context(..)`.

## Acceptance criteria audit

- [x] C1.1 a dirty tree by path gives `RemoveError::Dirty`, and the folder and branch stay.
- [x] C1.2 `locked claude session x (pid 4242)` gives `lock_reason` `claude session x (pid 4242)`; a bare
  `locked` gives `None`.
- [x] C1.3 `remove_applies_the_gates_in_order` passes unchanged.
- [x] C1.4 no `--force` and no `-D` in `checkouts/remove.rs`.

## Decisions

- `remove_tree` returns `anyhow::Result<()>`, not `Result<(), RemoveError>`. A refusal is a bare
  `RemoveError` (callers `downcast_ref`, as the CLI and the old tests do). Rejected: `Result<(), RemoveError>`,
  because a git spawn failure inside it (`is_clean_ignoring_ralphy`, `raw`, `base_of`) has no variant to go
  to: it would become `RemoveFailed` and change the errors of `remove`, or need a new variant in the public
  enum. Both break "no change to its errors or its public API".
- A refusal of `remove_tree` is named after the folder (the last path segment). For a Checkout that is its
  name, so every message of `remove` is the same text as before.
- `git worktree remove` now gets the tree's absolute path in git's spelling, not `.ralphy/worktrees/<name>`.
  Git resolves both to the same tree.

## Deviations from plan

- The return type of `remove_tree` (see Decisions).
- One extra test, `remove_tree_removes_a_clean_tree_by_path_and_keeps_an_unnamed_branch`: it proves the
  removal by a path outside the root and that `branch: None` deletes no branch.
- No file outside the stage's list changed.

## Surprises / notes

- For stage 3: `RemoveError::BranchKept` renders `branch '{name}' kept` with the folder name. When an Agent
  worktree's folder and branch names differ, that text names the folder, not the branch. The collector
  reports its own `KeepReason`, so it may not show this text; a change would touch the public enum.
- For stage 3: `remove_tree` gives `NotFound` when the folder is gone; the collector should prune before it
  calls `remove_tree` for such a tree.
- Red runs (each mutation alone, against every `checkouts::` test):
  - `checkouts.rs` `read_lock` sets `lock_reason = None` → only `parse_porcelain_keeps_the_lock_reason` fails.
  - `remove.rs` `Dirty { name: branch.unwrap_or_default() }` → only `remove_tree_refuses_a_dirty_tree_by_path`.
  - `remove.rs` `worktree remove .ralphy/worktrees/<name>` in place of the path → only
    `remove_tree_removes_a_clean_tree_by_path_and_keeps_an_unnamed_branch`.
