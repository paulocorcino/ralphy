# A blocked issue is skipped until its blocker is CLOSED; this is safe only because runs share one branch

Status: accepted.

Amended by ADR-0112 (proposed: in a project that joined the store of work items, a blocker closed
by hand without a proof is not satisfied).

_Renumbered from 0002 to 0045 (#293): the number 0002 had accidentally collided
with the core/adapter-boundary ADR, which is the canonical 0002. The decision is
unchanged; only the identifier moved._

Ralphy reads each issue's `## Blocked by` section. When an issue declares a blocker
that is still open, the runner **skips** it (no close, no stop — the same path as an
infeasible plan) so unrelated later issues still run, and a future run picks it up
once the blocker clears. A blocker counts as satisfied when it is simply **CLOSED**
on the issue tracker, not when its code is merged to the base branch.

"Closed is enough" is safe **only** because Ralphy works a single persistent branch
(`BranchMode::Current`, or one `afk/run-*` shared by every issue in a `New` run):
a closed blocker necessarily ran on that same branch, so its commits are already
present when the blocked issue runs on top of them. We accept that this couples the
satisfaction rule to the single-branch operating model.

## Considered Options

- **Merged to base** — only treat a blocker as satisfied once its code is on the
  base the dependent is cut from. Rejected: Ralphy closes on green _before_ merge
  (ADR-0001), so this would stall every dependent chain until a human merges,
  defeating an unattended overnight run.
- **Closed AND commits reachable from the run-branch HEAD** — the mode-agnostic rule.
  Deferred, not rejected: it is the correct generalization, but it only earns its
  extra bookkeeping under `BranchMode::New` cross-run, which we do not currently use.

## Consequences

- A forward dependency (a blocker with a _higher_ issue number than its dependent)
  costs one run of latency: ascending order reaches the dependent first, skips it
  while the blocker is open, runs the blocker, and the dependent is picked up next
  run. Correct, just not optimal — no topological reorder is done.
- If Ralphy ever adopts `BranchMode::New` for cross-run dependent work, this rule
  must be upgraded to the "closed AND reachable" variant, or dependents will run on
  a branch missing their blocker's code.

## Amendment (#1549, 2026-12-26): a closed blocker also needs its work on the run branch

The case the last consequence names is real. Measured on 2026-12-25: a run
with `--branch-mode new` closed five issues green on its `afk/run-*` branch and
left them unmerged, as designed. A second run with `--branch-mode new` took an
issue blocked by the last of them, on a branch cut from the base, with none of
that code.

**The rule.** A closed blocker is satisfied unless both are true:

- a run closed it, and the branch that run worked on still exists in this clone;
- HEAD does not have every commit of that branch.

An issue with such a blocker is skipped, as an issue with an open blocker is.
The reason names the blocker and the branch. The operator merges that branch,
or goes on from it with `--branch-mode current`; both make the rule pass.

**Where the facts come from.** The close comment of a green issue names the
branch (`runner/comments.rs` writes it and reads it back; the tracker returns
only trusted comments). Git answers the second point with
`merge-base --is-ancestor`. A blocker with no close comment of a run, closed by
hand or as not planned, is satisfied, as before.

**Why not the deferred rule as written.** "Commits reachable from the run-branch
HEAD" never becomes true after a squash merge: the base gets one new commit,
and the commits of the branch stay outside it. The dependent would be skipped
for ever. So a branch that no longer exists in the clone counts as merged. The
price: after a squash merge, the dependent stays skipped until the operator
deletes the local branch, and the reason on screen names that branch.

**What the rule does not cover.**

- A clone that never had the branch (another machine, a fresh clone) has
  nothing to compare, so the blocker is satisfied there, as before.
- The branch is compared whole. When more commits landed on it after the
  blocker closed, the dependent waits for all of them.
- `ralphy issues` judges against the HEAD of the checkout. A run with
  `--branch-mode new` judges against its new branch, cut from the base. The
  two agree when the checkout is on the base.

**Cost.** One more read of the comments of each closed blocker, in the run and
in `ralphy issues`.

Considered and not taken: compare the content of the branch with the target
(`git cherry`), which also covers a squash merge but is wrong when the base
later changed the same lines; and only warn, which does not stop the executor
from writing the code of the blocker a second time.
