# Stage 1 — The CLI records a console's trees and removes one tree on request — Post-stage report

**Backlog items:** #1187
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w3.md

## Files changed
- `crates/ralphy-cli/src/mutate.rs` — `WorktreeCommand::Origin(OriginCommand)` (a subcommand), dispatched to
  `worktree_origin::origin`.
- `crates/ralphy-cli/src/mutate/worktree_origin.rs` — new: `origin start --repo --id --vendor --owner-pid` over
  `open_origin`, `origin end --repo --id [--format json]` over `close_origin`; the JSON is
  `{"trees": [{"path", "outside_root", "vendor"}]}`, read from the inventory after the close. `--id` is
  `console:<id>` or `run:<id>`. No run-lock guard: a console works beside a queue run.
- `crates/ralphy-cli/src/mutate/worktree_gc.rs` — `--path <p>` and `--discard` (`requires = "path"`); with `--path`
  the verb calls `remove_one` instead of `collect`, and prints the same `CollectReport` (text or JSON).
- `crates/ralphy-core/src/agent_worktrees.rs` — `mod remove_one; pub use remove_one::{remove_one, Discard};`;
  `open_origin` and `close_origin` change the record through `record::update` (the close body moved to `close_in`).
- `crates/ralphy-core/src/agent_worktrees/remove_one.rs` — new: `remove_one(start, path, Discard, Mode)`. It refuses
  (an error, so the CLI exits non-zero) the primary, a Checkout, a tree of the operator, and an Agent worktree in state
  `origin-live`. Otherwise it takes the collector's `step`: without `Discard::Yes` a tree kept for its changes or
  commits stays in `kept` with its reason; a finished tree goes through the collector's `remove_finished`. With
  `Discard::Yes` a tree kept for `pending-changes` or `unique-commits` is removed: unlock a dead lock, unlink the
  shared links, `git worktree remove --force <path>`, then `branch -d` (never `-D`) for a branch every origin created;
  a refused `-d` goes to `branches_kept`. A `locked-live` tree stays kept even with `--discard`.
- `crates/ralphy-cli/tests/verbs/worktree_origin.rs` — new: the seven proofs C1.1–C1.7.
- `crates/ralphy-cli/tests/verbs/main.rs` — `mod worktree_origin;`.

## Gate results
- Proofs while working: C1.1–C1.7 pass (`cargo nextest run -p ralphy-cli --locked -E 'binary(verbs) &
  test(/origin|gc_path/)'`, 8 run, 8 passed); `racing_writers_keep_every_update` passes.
- `cargo clippy -p ralphy-core -p ralphy-cli --all-targets`: clean. `cargo fmt --all`: applied.
- `xtask complexity --check --base main`: pass, no new function at 7 or more. `xtask oversized --check`: pass.
- `cargo nextest run -p xtask --locked --no-fail-fast`: 297 passed.
- `gate --fast` and the crate suites: in the verify script's stamp.

## Acceptance criteria audit
- [x] C1.1 `origin_end_lists_a_tree_made_since_origin_start` — red: vendor mapped to an empty string.
- [x] C1.2 `origin_end_marks_a_tree_outside_the_primary` — red: `outside_root: false`.
- [x] C1.3 `gc_path_refuses_a_tree_of_the_operator` — red: the Operator refusal returns `Ok`.
- [x] C1.4 `gc_path_refuses_a_checkout` — red: the Checkout refusal returns `Ok`.
- [x] C1.5 `gc_path_without_discard_keeps_a_tree_with_changes` — red: `Discard::No` plans a discard. The reason is
  asserted as the JSON word `pending-changes`, the word `gc` already prints for that reason.
- [x] C1.6 `gc_path_with_discard_removes_it_and_keeps_an_unmerged_branch` — red: `branch -D`.
- [x] C1.7 `gc_path_refuses_a_tree_whose_origin_is_live` — red: the origin-live refusal returns `Ok`.
- [x] Parent ruling (W1 learning): `racing_writers_keep_every_update` — red: `update` takes no lock.
Each mutation failed only its own test among the `worktree_origin` and `worktree_gc` modules.

## Decisions
- `remove_one` takes a `Mode` beside `Discard` (`remove_one(start, path, discard, mode)`), so `gc --path p --dry-run`
  reports without changing the repo, as `gc --dry-run` does. Rejected: refusing `--dry-run` with `--path` — Stage 2's
  closed params carry `dryRun` beside `path`, and a refusal could not express that preview.
- `gc --path` prints the collector's `CollectReport` shape (`removed`, `pruned`, `kept`, `refused`,
  `branches_kept`), and a refusal (primary, Checkout, operator, live origin) is a non-zero exit with one stderr line.
  Rejected: a new JSON shape for one tree — the daemon's notices read one shape for both `gc` forms.
- The record lock is `.ralphy/agent-worktrees.json.lock`, held with `std::fs::File::lock` (exclusive, blocking)
  around load, change and save; the record is saved only when it changed. Rejected: a retry on a changed file — it
  needs a version stamp in the persisted schema; the lock leaves the schema as it is.

## Deviations from plan
Consequences of the parent ruling (serialize the read-modify-write of the origin record, with a racing-writers test):
- `crates/ralphy-core/src/agent_worktrees/record.rs` — `update` takes the lock file and saves when the record changed;
  `save` is private now; the test `racing_writers_keep_every_update`.
- `crates/ralphy-core/src/agent_worktrees/collect.rs` — `forget_removed` goes through `record::update`; `Step`,
  `step`, `remove_finished`, `created_branch` and `forget_removed` are `pub(super)`, so `remove_one` reuses the
  collector's safe removal (W1's) instead of a copy.

## Surprises / notes
- `gc` (the collector) no longer writes the record when nothing changed, and now creates the lock file
  `.ralphy/agent-worktrees.json.lock` beside the record. `.ralphy/` is ignored by the pending-changes check, so the
  lock file never makes a tree look changed.
- Stage 2 can spawn `ralphy worktree origin start --repo <p> --id console:<id> --vendor <name> --owner-pid <pid>` and
  `ralphy worktree origin end --repo <p> --id console:<id> --format json`; `gc --path` exits non-zero on a refusal
  with the reason on stderr, and exits 0 with the tree in `kept` when it keeps the tree for a reason.

## Noticed, not touched
- none
