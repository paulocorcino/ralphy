# Read-only git facts have one definition, shared by core and the daemon

Status: accepted
Kind: structural
Protects: integrity of change, responsiveness

## Context

ADR-0068 D5 says a platform has one owner. git is a platform. Today the same
git facts are computed in several places, and the answers differ
(`docs/architecture-diagnosis-2026-09-30.md` §4, §5):

- **Current branch: three readers.** `crates/ralphy-core/src/sync.rs:71`
  (`symbolic-ref`; a short sha when detached),
  `crates/ralphy-core/src/git.rs:108` (`rev-parse`; `"HEAD"` when detached),
  and `crates/ralphy-daemon/src/registry.rs:70` (reads `.git/HEAD` bytes;
  `None` when detached or in a linked worktree). The ADE sidebar and the
  branch chip use different ones.
- **Dirty working tree: two definitions.** Core's change set leaves out
  `.ralphy/` (`crates/ralphy-core/src/changes.rs:169`). The daemon runs its
  own `git status --porcelain` (`registry.rs:82`) and counts `.ralphy/`.
  CONTEXT.md calls the change set the single definition.
- **The `.git` pointer file: four parsers** that accept different input:
  `crates/ralphy-daemon/src/tree/ignored.rs:149`,
  `crates/ralphy-daemon/src/checkout.rs:127`,
  `crates/ralphy-usage-scan/src/attribution.rs:62`, and
  `crates/ralphy-core/src/checkouts/carry.rs:151` (through git).
- **`git config user.email`: eight copies**, seven in `ralphy-usage-scan` and
  one in `crates/ralphy-core/src/git.rs:182`.

The daemon runs these reads on every `GET /api/repos`
(`crates/ralphy-daemon/src/routes/api_read.rs:89-103`), and through
`ralphy-usage-scan` when it serves usage. ADR-0036 §3 says the daemon "may
not interpret" the repo, and its HEAD-watch amendment says the daemon "never
reads `HEAD` and never runs git". The code breaks both, and no check noticed.

The risk ADR-0036 §3 guards against is a daemon that **changes** the repo
while a run holds it. A read of git plumbing changes nothing. The harm that
was measured is different: several definitions of one fact that disagree.

## Decision

**D1. One crate holds the read-only git facts.** A new leaf crate,
`ralphy-git-read`, is the only implementation of: the current head (the
`Head` type now in `sync.rs`: `Branch { name }` or `Detached { sha }`),
whether the working tree is dirty (by the change-set rule, so `.ralphy/`
never counts), the `origin` URL, the resolution of a `.git` pointer file to
the git directory, and the repo's `user.email`. It depends on no other
Ralphy crate.

**D2. The crate only reads.** It never runs a git command that changes the
repo, the index or the config. Every write to a repo stays a `ralphy`
invocation, under the run lock.

**D3. Core, the daemon and `ralphy-usage-scan` use the crate** for these
facts, and keep no copy of their own.

**D4. The daemon runs no git command of its own.** It reads git facts only
through `ralphy-git-read`. Anything beyond D1's list is still a `ralphy`
invocation, as ADR-0036 §3 says.

## Consequences

- This amends ADR-0036 §3: "may not interpret the repo" now allows the
  read-only facts of D1, through this crate only. The HEAD-watch amendment's
  "never reads `HEAD` and never runs git" is replaced by D4.
- This replaces the eight separate `user.email` reads, including the seven
  in `ralphy-usage-scan` (ADR-0033). ADR-0033 kept that crate a leaf; it stays
  a leaf, because `ralphy-git-read` is a leaf too.
- The sidebar and the branch chip show the same answer for a detached HEAD.
- `GET /api/repos` still costs git work per repo per request. This ADR fixes
  who defines the facts, not how often they are read.

## Amendment (2026-12-10, #1266): a read is shared, kept a short time, and has a budget

The last consequence above ("`GET /api/repos` still costs git work per repo
per request") is decided here.

- **A1. One read serves every caller.** The git facts of a repo (D1) are
  read once for all the callers that ask at the same time: the repo list,
  the fleet, the tree socket and the presence push. The result is kept for
  at most 5 s. A push that says the repo changed (`repos.dirty`, a HEAD
  change, a change set push) drops the kept value, so a change Ralphy knows
  about never waits for the 5 s.
- **A2. The repo list answers inside a budget.** `GET /api/repos` waits at
  most 800 ms for the reads of its repos, which run in parallel. A row whose
  read is not done in time carries its last value, the time of that read
  (`read_at`) and `current: false`. When the late read ends, the daemon
  pushes `repos.dirty` once.
- **A3. A repo is read by its learned cost.** The daemon keeps the time each
  repo's read takes. A repo whose reads take more than 250 ms is
  **expensive**: it is read in the background every 60 s and never on a
  request, and its row is served from the last read.
- **A4. A cheaper dirty read only with proof.** The dirty bit may come from a
  cheaper read than `git status` only if a test shows that it gives the same
  answer as `status` for a change of stat data only, an untracked file and a
  change of content. Without that proof, `status` stays.
- **A5. A peer's answer is shared too.** The daemon asks a peer once for the
  callers of the same moment and keeps the answer for at most 1 s. A peer
  that did not answer is "not answered" everywhere, never "nothing there".

These rules change how often a fact is read, not who defines it: D1 to D4
stay as they are. The page shows a row with `current: false` as ADR-0070 D3
says. The fact index (`docs/ARCHITECTURE.md` §7, rows "Projects" and "Change
set") names the ages.

## Considered options

- **The daemon never runs git; it asks `ralphy … --json`** (ADR-0036 §3 as
  written). Rejected: it adds a `ralphy` process for every page load, for
  reads that cannot corrupt anything.
- **Allow the daemon its own git module by amendment.** Rejected: it keeps
  two definitions of the same facts, which is the defect that was measured.

## Compliance

- D1 (leaf crate): checked by `core_and_adapters_keep_their_dependency_edges`
  (`crates/xtask/tests/crate_dependencies.rs`): `ralphy-git-read` depends on
  no workspace crate.
- D1, D3 (one definition): a second implementation of a fact cannot be found
  reliably by a pattern, so this is reviewed in the PR. The dirty rule is
  checked by `run_directory_only_change_is_clean_for_core_and_git_read`
  (`crates/ralphy-core/src/changes.rs`): the core change set and the crate's
  dirty bit agree that a change under `.ralphy/` only is clean. D4's check
  catches the most likely case.
- D2: checked by `every_read_is_on_the_read_only_list`
  (`crates/ralphy-git-read/src/lib.rs`): every git argv the crate can build
  starts with a prefix from a fixed read-only list, and `run` refuses any
  other.
- D4: checked by the ADR-0068 D5 spawn ratchet
  (`spawn_sites_match_the_baseline`, `crates/xtask/tests/ratchets/`):
  `crates/ralphy-daemon/src` and `crates/ralphy-usage-scan/src` have zero
  `Command::new("git")` sites in production code, and the crate has one.
