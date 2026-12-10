# Stage 2 — The guard judges git worktree by subcommand and answers Codex — Post-stage report

**Backlog items:** #1186
**Commit:** _filled by parent in the End-to-end summary table_
**Plan:** worktrees-vault-1184-1004-w2.md

## Files changed
- `crates/ralphy-cli/src/guard.rs` — split first (commit `refactor(cli): split guard.rs by the answer to the
  vendor CLI`, 466 → 369 lines); then: `mod codex; mod worktree;`, the module comment names Codex and the
  worktree rule (the "offer no `PreToolUse` equivalent" line is gone), `denied_by_rules` takes the
  `GuardContext`, and `evaluate_guard` has an `EnterWorktree` arm (`evaluate_enter_worktree`).
- `crates/ralphy-cli/src/guard/answer.rs` — new (split): `run_guard_hook` with one arm per `GuardVendor`,
  `read_stdin`, `denial`, `claude_answer`, the workflow-rule switch and the cost gate.
- `crates/ralphy-cli/src/guard/codex.rs` — new: `answer` prints `{"decision":"block","reason":…}` on a
  denial and nothing on an allow; `reply` returns the line and `ExitCode::SUCCESS` in both cases.
- `crates/ralphy-cli/src/guard/rules.rs` — the Workflow row for `git worktree` now matches
  `git [<global options>] worktree (?P<worktree>add|remove|move|prune)`; `exempt` lets the row pass when
  `worktree::every_add_is_allowed`. The reason text and the four-row pin are unchanged.
- `crates/ralphy-cli/src/guard/worktree.rs` — new: parses `git [-C <dir>]… worktree add [flags] <path>`,
  resolves the path against the payload `cwd` (and each `-C`), compares with the canonical
  `ralphy_core::checkouts::primary(cwd)`, and reads `worktree.allow_outside` with `Settings::load`.
- `crates/ralphy-cli/src/cli/hook.rs` — `GuardVendor::Codex` (`--vendor codex`).
- `crates/ralphy-cli/src/guard/tests.rs` — one `mod worktree;` line (491 → 492).
- `crates/ralphy-cli/src/guard/tests/worktree.rs` — new: the four tests of C2.1, C2.2, C2.3, C2.5.
- `crates/ralphy-agent-claude/src/settings.rs` — the `PreToolUse` matcher ends in `|EnterWorktree`.
- `crates/ralphy-agent-claude/src/settings/tests.rs` — the two matcher pins changed in place, and the new
  test `the_guard_matcher_names_enter_worktree` (C2.4).

## Gate results
- Proofs while working: C2.1–C2.6 pass (`cargo nextest run -p ralphy-cli` and `-p ralphy-agent-claude`
  with the named filters); every `guard::`, `hook` and `worktree` test of ralphy-cli passes (84/84).
- `cargo clippy -p ralphy-cli -p ralphy-agent-claude --all-targets --all-features --locked -- -D warnings`:
  pass. `xtask complexity --check --base main`: pass (`worktree::join` scores 8). `xtask oversized --check`:
  pass. `cargo nextest run -p xtask --locked --no-fail-fast`: 297/297 pass.
- The verify script (one `gate --fast` and the suites of both crates) runs after the commit; its stamp is
  the parent's record.

## Acceptance criteria audit
- [x] C2.1 `git_worktree_is_judged_by_subcommand` — 7 rows, in a fresh `git init` repo.
- [x] C2.2 `add_outside_is_allowed_when_the_repo_setting_is_on` — the setting saved with `Settings::save`.
- [x] C2.3 `enter_worktree_is_allowed` — `{"name": "x"}` allowed (and `{"name": "../x"}` denied).
- [x] C2.4 `the_guard_matcher_names_enter_worktree` — both phases.
- [x] C2.5 `the_codex_answer_blocks_with_json_and_exit_zero`.
- [x] C2.6 `the_workflow_rules_are_the_four_the_adr_names` — unchanged and green.
- [x] C2.7 no `offer no \`PreToolUse\` equivalent` in `guard.rs` or `guard/answer.rs`.

Red runs (each new test alone under one mutation, the guard/hook/worktree tests of ralphy-cli run):
- `rules.rs` adds `list` to the worktree subcommands → only `git_worktree_is_judged_by_subcommand` fails.
- `worktree.rs` `if false && root.allow_outside` → only `add_outside_is_allowed_when_the_repo_setting_is_on`.
- `guard.rs` `evaluate_enter_worktree` returns Deny first → only `enter_worktree_is_allowed`.
- `codex.rs` `"decision": "deny"` → only `the_codex_answer_blocks_with_json_and_exit_zero`.
- `settings.rs` matcher without `EnterWorktree` (the state before the change) → fails
  `the_guard_matcher_names_enter_worktree`; the two exact-string pins fail with it, because any change to the
  matcher string breaks them, so no mutation is caught by the new test alone.

## Deviations from plan
- None outside the file list.
- The first verify run failed the gate's `doc` step: the split moved a doc comment with
  `[`GuardContext`]` into `answer.rs`, where the name is not in scope. The link now reads
  `[`GuardContext`](super::GuardContext)`; the fix is folded into the stage commit.
- `EnterWorktree` is judged by a small rule, not a bare allow: a `name` with `/`, `\` or `..` is denied
  (a bare `"EnterWorktree" => Allow` arm next to `_ => Allow` fails `clippy::match_same_arms`, and a name
  that is a path could climb out of `.claude/worktrees/`).

## Decisions
- **Where the exemption sits:** the `git worktree` row keeps one regex with a named group `worktree`;
  `rules::exempt` calls `worktree::every_add_is_allowed` only for a row with that group. Rejected: a fourth
  tuple field in the rule table — it changes every row and the pin's tuple shape.
- **Fail closed:** the row passes only when every `git worktree` match in the text is an `add` the parser
  reads (the counts must agree), git names the primary, and each target is strictly inside the canonical
  primary root. An `add` in a quoted script (`bash -c "git worktree add …"`), a target with `~`, `$`, `%` or
  a backtick, a target that climbs above the file-system root, and any `add` in a command line that also runs
  `cd`/`pushd`/`Set-Location` are denied (unless `worktree.allow_outside` is on). A drive path (`C:/x`)
  outside Windows is not resolved, so C2.1 holds on Linux and macOS too.
- **Purity:** `evaluate_guard` stays free of IO except for a `git worktree add`, which runs one
  `git worktree list --porcelain` (through `checkouts::primary`) and reads the settings. No other call pays
  a git spawn.
- **Codex payload:** the Codex arm reads the payload through `decide_hook_input`, the shape Claude sends
  (`tool_name`, `tool_input.command`, `cwd`). The codex-cli 0.173.0 payload was not measured in this stage;
  the operator's live probe after the merge confirms it.

## Surprises / notes
- `git worktree add .claude/worktrees/../../x` resolves to `<primary>/x`, which is inside the root, so it is
  allowed: the rule is about the root of the primary, not about `.claude/worktrees/`.
- The regex now also matches git global options before `worktree` (`git -C dir worktree remove x`,
  `git --no-pager worktree prune`), which the old `\bgit\s+worktree\b` row missed.

## Noticed, not touched
- none
