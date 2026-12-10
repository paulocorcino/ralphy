# Stage 3 — The collector, and the queue run records and collects its trees — Post-stage report

**Backlog items:** #1185
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w1.md

## Files changed

- `crates/ralphy-core/src/agent_worktrees/collect.rs` — new. Public: `collect(start, Mode) -> Result<CollectReport>`,
  `Mode::{Apply, DryRun}`, `KeepReason::{PendingChanges, UniqueCommits, LockedLive, OriginLive, Checkout, Operator}`
  (kebab-case in JSON), `Kept {path, reason}`, `Refused {path, error}`, `KeptBranch {branch, why}`,
  `CollectReport {removed, pruned, kept, refused, branches_kept}` (all `Serialize`). Private: `step` (one tree →
  remove, prune or keep), `keep_reason`, `remove_finished` (unlock when locked, then `checkouts::remove_tree`;
  `RemoveError::BranchKept` → removed plus a `KeptBranch` named by the branch), `created_branch` (the branch only
  when every origin saw it created), `forget_removed` (drops record entries git no longer lists, saved only on a
  change).
- `crates/ralphy-core/src/agent_worktrees.rs` — `mod collect;` and
  `pub use collect::{collect, CollectReport, KeepReason, Kept, KeptBranch, Mode, Refused}`; module doc names
  `collect`.
- `crates/ralphy-core/src/agent_worktrees/tests.rs` — one `mod collect;` line.
- `crates/ralphy-core/src/agent_worktrees/tests/collect.rs` — new: C3.1–C3.5, on real repos in `tempfile` dirs.
- `crates/ralphy-core/src/repo.rs` — `Repo::open_worktree_origin(run_id, vendor)` and
  `Repo::close_worktree_origin_and_collect(run_id) -> Result<CollectReport>`, neutral defaults; `GitRepo` calls
  `open_origin` (owner pid = this process), then `close_origin` + `collect(Mode::Apply)`.
- `crates/ralphy-core/src/runner.rs` — `run_queue_with` opens `run:<stamp>` after `prepare_branch` (after the undo
  tag); after the loop, and before returning an `Early::Fail`, it calls `collect_agent_worktrees`, before
  `close_branch`. Both helpers log a failure with `warn!` and never fail the run; the report is logged per tree.
- `crates/ralphy-core/tests/queue/agent_worktree.rs` — new: C3.7, C3.8, with a `TreeMakingAgent` that wraps
  `ScriptedAgent` and adds `.claude/worktrees/agent-x` on a new branch at `HEAD` after the scripted commit.
- `crates/ralphy-core/tests/queue/main.rs` — one `mod agent_worktree;` line.
- `crates/ralphy-core/src/checkouts.rs` — consequence: `pub(crate) use remove::remove_tree;` so the collector can
  call the one removal by path (the module `remove` is private).

## Gate results

- Proofs C3.1–C3.5, C3.7, C3.8: `cargo nextest run -p ralphy-core --locked -E 'test(/collect::|agent_worktree::/)'`:
  7 passed. The Stage 2 proofs (`agent_worktrees::`) still pass: 13 passed.
- C3.6: no `"--force"` or `"-D"` in `crates/ralphy-core/src/agent_worktrees/`.
- `cargo clippy -p ralphy-core --all-targets --locked -- -D warnings`: pass. `cargo fmt --check`: pass.
- `RUSTDOCFLAGS="-D warnings" cargo doc -p ralphy-core --no-deps`: pass.
- `xtask complexity --check --base main`: pass (`collect` scores 7). `xtask oversized --check`: pass.
- `python docs/lint/gate.py added --base main`: 0 sites.
- `gate --fast` and the ralphy-core suite: run by the verify script after the commit.

## Acceptance criteria audit

- [x] C3.1 a finished recorded tree on a branch it created and that is merged: removed, folder gone, not listed,
  branch gone.
- [x] C3.2 a dirty tree, a tree with a unique commit, a tree locked by this process, a Checkout and a tree made by
  hand: each in `kept` with its reason, each still on disk, `removed` empty.
- [x] C3.3 a tree locked `agent session (pid <exited git child>)`: unlocked and removed.
- [x] C3.4 a finished tree whose folder was deleted: in `pruned`, and `git worktree list` no longer names it.
- [x] C3.5 `Mode::DryRun`: the tree is in `removed`, its folder, its entry and its branch stay.
- [x] C3.6 no `--force`, no `-D` in `agent_worktrees`.
- [x] C3.7 a run whose agent made one (dirty, so kept) tree: the inventory gives it the origin `run:stamp-aw-record`
  and vendor `scripted`.
- [x] C3.8 a run whose agent made a clean tree on a branch at the run's `HEAD`: the folder is gone and git no longer
  lists it when `run_queue` returns.

Red, each alone (all 7 proofs run under each mutation, only the named one failed):
- `collect.rs` `created_branch(tree)` → `None` fails C3.1.
- `collect.rs` Checkout → `KeepReason::Operator` fails C3.2.
- `collect.rs` `if locked` → `if false` fails C3.3.
- `collect.rs` `if !report.pruned.is_empty()` → `if false` fails C3.4.
- `collect.rs` `if mode == Mode::DryRun` → `if false` fails C3.5.
- `repo.rs` `open_origin(.., vendor, ..)` → `"agent"` fails C3.7.
- `repo.rs` `collect(&self.repo_root, Mode::Apply)` → `Ok(CollectReport::default())` fails C3.8.
Before the code, a stub `collect` that returned an empty report failed C3.1–C3.5 on their report asserts, and a
runner without the open call failed C3.7 and C3.8.

## Decisions

- **The run id is `QueueConfig::stamp`.** The core has no other run id: the CLI's `runid` ULID never reaches
  `run_queue`, and the stamp already names the run branch `afk/run-<stamp>`. Rejected: a new `run_id` field on
  `QueueConfig` — a change to the public API that no check asks for.
- **`Repo`'s two methods have neutral defaults (no-op, empty report), and `GitRepo` calls the real functions.**
  The brief said the defaults call the real functions. A default cannot: the trait has no repo root, and a default
  that ran git would run it in every `FakeRepo` test. The trait's own rule is neutral defaults, so `FakeRepo` and
  the runner tests are unchanged.
- **`CollectReport` has two fields beyond the door's `removed`, `pruned`, `kept`:** `refused` (a finished tree that
  a gate or git refused at removal time, still on disk, with the error) and `branches_kept` (a branch `branch -d`
  refused after its tree went, named by the branch, with why). The door's three fields keep their shape; Stage 4
  decides whether the JSON prints the other two. Rejected: an extra `KeepReason` for a refusal — a refusal carries
  text that a closed enum cannot hold.
- **Only a finished Agent worktree with no folder is pruned.** One with unique commits on its branch, a live
  origin or a live lock stays in `kept` with its reason. `git worktree prune` has no per-path form: when it runs,
  git also drops the entry of any other tree whose folder is gone and that is not locked (a Checkout or a tree of
  the operator too). That entry holds no work (the branch stays); git's own `gc` does the same.
- **The branch is deleted only when every origin of the tree saw it created** (`all`, not `any`), so a branch that
  existed before one of the origins opened is never deleted.
- **`collect` drops the record entries of the trees it removed** (saved only when one went), so a tree made later
  at the same path does not inherit their origins and count as an Agent worktree.
- **A run that fails (`Early::Fail`) also closes and collects** before it returns the error, so its origin does
  not stay open in the record.

## Deviations from plan

- `crates/ralphy-core/src/checkouts.rs` — one line, `pub(crate) use remove::remove_tree;`: a consequence, the call
  site the collector needs (the module `remove` is private).
- `Repo` defaults are no-ops, not calls to the real functions (see Decisions).

## Surprises / notes

- A pruned tree's branch is not deleted: `checkouts::remove_tree` returns `NotFound` for a gone folder and holds
  the only `branch -d` path; deleting it in the collector would copy the gate (D11). A merged branch of a pruned
  tree stays until the operator deletes it.
- In the queue test, the tree lives under `.claude/worktrees/`, and the test adds `.claude/` to
  `.git/info/exclude`, so the primary stays clean and the scripted `git add .` of a later issue does not pick the
  tree up as a gitlink.
- Every existing `run_queue` test now writes `.ralphy/agent-worktrees.json` in its repo; `init_repo` ignores
  `.ralphy/`.
