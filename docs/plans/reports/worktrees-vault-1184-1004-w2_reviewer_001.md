pass-with-fixes

# W2 (#1186) reviewer gate, run 001

## Reviewer verdict

Level: light. Verdict: pass-with-notes. Every check (C1.1-C3.5) has a located assertion. Scope matches each
stage's Files and listed deviations. The end-of-item check fails only on trees new to the item, reads
`allow_outside` before the agent runs, and never removes a tree; the collector removing a clean tree left
outside at run end does not contradict ADR-0100 D6 or D9 (the tree holds no work; the item's reason names it).

Before the review, the parent's workspace suite caught a regression, fixed in 79a6332c: Stage 3 had put the
guard into the shared `codex_hook_args`, which the daemon's console hooks use.

Findings:

1. `crates/ralphy-cli/src/guard/rules.rs:60-62` - medium - the new row needs `add|remove|move|prune` right
   after `worktree`, so `git worktree "add" ../x`, `'prune'` and a line continuation before `add` are no
   longer denied (the old row denied them).
2. `crates/ralphy-cli/src/guard/worktree.rs:138-157` - medium - shell expansion is not modelled: brace
   expansion, a PowerShell expression, a Unix backslash escape, a drive-relative `C:x`.
3. `crates/ralphy-agent-codex/src/command.rs`, `crates/ralphy-proc-util/src/hook_form/codex.rs` - medium -
   with the project's own Codex hooks the trust flag is off, so the guard most likely never runs, and its `-c`
   may replace the project's own `PreToolUse` hooks.
4. `crates/ralphy-agent-opencode/src/command.rs` - medium - the OpenCode patterns miss `add -b fix ../x`,
   `-C ..`, `cd ..`; the changelog claims more than the rules deliver.
5. `guard/tests/worktree.rs:44` - low - `repair`, `lock`, `unlock` no longer denied.
6. `crates/ralphy-core/tests/queue/agent_worktree.rs:173` - low - no test of a clean tree left outside.
7. `crates/ralphy-core/src/runner/types.rs:119` - low - `SkipReason` lost `Copy` (public API).
8. plan `## End-to-end verification` - low - names an ignored test that Stage 3 did not create.
9. `crates/ralphy-cli/src/guard/answer.rs:31` - low - the Codex payload shape was not measured; another
   `tool_name` would be allowed.

## Arbiter classification

- 1 - must-fix - defect: yes (a regression of the deny rule) - mechanical and in scope: yes.
- 2 - must-fix - defect: yes (a bypass) - mechanical and in scope: yes.
- 3 - must-fix - defect: yes (a project's own hooks may be replaced) - mechanical: yes, by the parent's
  ruling (no hook argument when the project has its own hooks; a warning).
- 4 - must-fix (the changelog wording) - defect: yes (a claim the code does not keep) - mechanical: yes. The
  pattern gaps stay: ADR-0100 D4a relies on the end-of-item check for what a text rule misses.
- 5 - nice-to-have, resolved by fix 1 (every verb other than `list` and a judged `add` is denied).
- 6 - must-fix (cheap, in scope).
- 7 - nice-to-have - `ralphy-core` has no consumer outside the workspace; named in the pull request.
- 8 - nice-to-have - the parent corrects the plan text at close.
- 9 - nice-to-have - a live probe item for the operator after the merge.

## Fixes applied

Commit `4a3ee057 fix(cli): the worktree guard reads every form of git worktree and fails closed`:

- The row fires on any `git ... worktree` (quoted, `-C "a b"`, continued lines, any case); the parser decides:
  `list` allowed, `add` judged, everything else denied, an unreadable segment or an `alias.` option denied.
  Test `every_form_of_git_worktree_is_read`.
- An `add` target with `{ } ( ) * ? [`, a `\` outside Windows, or a drive letter with no separator is
  denied. Test `an_add_target_the_shell_expands_is_refused`.
- A Codex project with its own hooks gets no hook argument and one warning. Test renamed to
  `a_project_with_its_own_hooks_gets_no_hook_arguments`; the parent updated C3.2's proof and claim.
- `changelog.d/1186.md` reworded.
- Test `a_clean_tree_left_outside_fails_the_item_and_is_collected_at_the_end`.

After the fixes: `gate --fast` green, Windows suite 4052 passed, doctests green, Stage 3 proofs 12/12.

## Resolved by the parent

- Finding 3 needed a choice: keep the guard `-c` without the trust flag, or pass nothing. Passing nothing was
  chosen: the guard does not run without the flag, and the `-c` could silently drop the project's own hooks.
  The end-of-item check still catches a tree outside.

## Pending

None. Live probes for the operator after the merge: the Codex payload shape on codex-cli 0.173.0, and the
OpenCode 2.x key (`permission.bash` or `permission.shell`).
