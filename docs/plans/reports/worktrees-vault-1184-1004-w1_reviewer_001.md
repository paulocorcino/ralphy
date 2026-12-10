pass-with-fixes

# W1 (#1185) reviewer gate, run 001

## Reviewer verdict

Level: light. Verdict: pass-with-notes. All 27 checks (C1.1-C4.7) have a located assertion; none is "not
proven". The collector never uses `--force` or `-D`, never removes a Checkout, a tree of the operator, a tree
with pending changes or a tree with unique commits. The four one-way doors are honoured.

Findings:

- `crates/ralphy-cli/src/mutate/worktree_gc.rs:82` - medium - `worktree list --format json` fails as a whole
  when `inventory` fails (one Agent worktree whose folder and branch are gone), so the ADE loses `primary` and
  `worktrees` too.
- `crates/ralphy-core/src/agent_worktrees/collect.rs:97-98` - low - `git worktree prune` acts on the whole
  repo and also drops entries of Checkouts and operator trees whose folder is gone; nothing is lost.
- `crates/ralphy-core/src/agent_worktrees.rs:127-179`, `collect.rs:177-187` - low - the origin record is
  read, changed and saved without a lock between processes; a lost update fails safe.
- `crates/ralphy-core/src/agent_worktrees/collect.rs:108-117` - low - the collector ignores `allow_outside`
  until W2 makes the setting count.
- `crates/ralphy-cli/src/mutate/worktree_gc.rs:68-73` - low - `reason_text` drops a serde error.
- `crates/ralphy-cli/src/mutate/worktree_gc.rs:57,60` - low - text lines carry the path before the reason.
- `crates/ralphy-cli/src/config/write.rs:136-139` - low - no test refuses a non-bool value.
- `crates/ralphy-core/src/checkouts/remove.rs:81` - info - `git worktree remove` deletes ignored files, as
  the Checkout removal does.

## Arbiter classification

- worktree_gc.rs:82 - medium - must-fix - defect: yes (a regression of the list the ADE reads) - mechanical
  and in scope: yes.
- worktree_gc.rs:68-73 - low - must-fix - defect: yes (an ignored error, AGENTS.md) - mechanical and in scope:
  yes.
- collect.rs:97-98 - low - nice-to-have - defect: no (no data lost; documented in the Stage 3 report).
- agent_worktrees.rs record lock - low - open - defect: possible, not mechanical: W3 adds the second writer.
- collect.rs:108-117 - low - nice-to-have - defect: no (W2 owns the setting).
- worktree_gc.rs:57,60 - low - nice-to-have - defect: no (more than the door asks).
- config/write.rs:136-139 - low - nice-to-have - defect: no (the code enforces it).
- remove.rs:81 - info - nice-to-have - defect: no (D11 behavior).

## Fixes applied

Commit `9cc4549f fix(cli): worktree list answers when the inventory fails`:

- worktree_gc.rs `list_json` (about lines 80-104): on an inventory error it warns on stderr and prints
  `primary` and `worktrees` without `trees`, exit 0. Test
  `worktree_list_json_keeps_the_old_fields_when_the_inventory_fails` (seen red first).
- worktree_gc.rs `reason_text` (about lines 67-79): an exhaustive `match` on `KeepReason` with the same
  strings; no error path.

After the fixes: `gate --fast` green (fix subagent), Stage 4 proofs and the Windows suite re-run by the parent.

## Resolved by the parent

- The record has no lock between processes. Answer: in W1 the only writer is a queue run, and the run lock
  serializes runs of one repo. W3 adds the console as a second writer; the parent puts the finding into W3's
  plan when W3 starts.

## Pending

None.
