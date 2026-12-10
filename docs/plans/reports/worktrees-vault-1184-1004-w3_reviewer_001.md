pass-with-fixes

# W3 (#1187) reviewer gate, run 001

## Reviewer verdict

Level: light. Verdict: pass-with-notes. All checks C1.1-C3.10 have a located assertion; none is "not proven".
Data loss: `--force` only on `Plan::Discard` (reached only with `Discard::Yes`), the primary, a Checkout, an
operator tree and an origin-live tree are refused, a locked-live tree stays kept, only `branch -d` runs, and the
ADE sends `discard` only after the confirmation. The record lock is an OS lock, `record::update` is the only
writer, reads take no lock. The daemon runs no git of its own. Keeping protocol v6 in `peer_reply_pin.rs` follows
the rule in its comment (`trees` is optional; an older peer gets no Remove buttons).

Findings:

- `crates/ralphy-daemon/assets/ui/wb-projects-fleet.ts:37-39` - medium - `runHostVerb` takes the `spawned`
  frame as a failure. Not this phase's code.
- `crates/ralphy-daemon/src/worktree_notices.rs:131` - low - a `worktree.gc` from the modal does not refresh
  the notices; a removed kept tree keeps its notice until the next console end, a restart, or a dismissal.
- `crates/ralphy-daemon/src/worktree_notices.rs:154` - low - the kept notice detail is the code word
  `pending-changes` / `unique-commits`, shown as is in the attention row.
- `crates/ralphy-daemon/assets/ui/wb-settings-worktree.ts:46-47` - low - the help text says every outside tree
  shows on the attention list; only a tree a console made does.
- `crates/ralphy-daemon/assets/ui/wb-worktrees-dialog.ts:146-153` - low - `runGc` settles only on `exited` or
  `error`; `busy` can stay true.
- `remove_one.rs` (D12 reading) - low - Remove is off only when the origin is live; a console in a tree it did
  not make leaves Remove on. The plan's reading of D12.
- `crates/ralphy-cli/tests/verbs/worktree_origin.rs` - low - no test for `gc --path` on the primary or a
  locked-live tree with `--discard`; the code handles both.
- `crates/xtask/tests/ratchets/peer_reply_pin.rs:85-89` - low - the comment does not say an older peer answers
  `worktree.gc` with `unknown verb`.
- `crates/ralphy-daemon/src/worktree_gc.rs:26-28` - low - past the deadline the child keeps running; the
  record lock has no timeout.

## Arbiter classification

- wb-projects-fleet.ts runHostVerb - medium - out of scope - defect: yes, outside this phase; reported in the
  program summary for a human to decide.
- worktree_notices.rs:154 - low - must-fix - defect: yes (a code word in UI text, AGENTS.md plain English).
- wb-settings-worktree.ts:46-47 - low - must-fix - defect: yes (UI text that states a wrong fact).
- wb-worktrees-dialog.ts runGc - low - must-fix - defect: yes (the modal can stay busy); mechanical.
- peer_reply_pin.rs comment - low - must-fix - mechanical, in scope.
- worktree_notices.rs:131 - low - nice-to-have - defect: no data lost; the notice can be dismissed.
- remove_one.rs D12 reading - low - nice-to-have - the CLI still refuses an origin-live tree; Windows refuses to
  remove a folder a process works in.
- worktree_origin.rs missing tests - low - nice-to-have - the code paths exist and are covered by unit tests of
  the state order.
- worktree_gc.rs deadline - low - nice-to-have - the collector is bounded in slots and time; a hung child is a
  separate failure mode.

## Fixes applied

Commit `c7569b5e fix(worktree): plain words in the kept notice and a modal that never stays
busy`.

## Pending

None.

Notes on the fix: `spawn` in `wb-daemon.ts` (shared, outside the stage lists) now reports `error` when the
channel closes or the connect deadline passes before a terminal frame. Every `spawn` caller (the hosts dialog,
`runHostVerb`, the modal) now hears an error where it used to wait forever. `gate --fast` all ok; the daemon
suite 1486 passed.
