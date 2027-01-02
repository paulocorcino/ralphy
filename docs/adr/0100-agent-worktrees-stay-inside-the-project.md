# Agent worktrees stay inside the project, and Ralphy collects the finished ones

Status: accepted
Kind: structural
Protects: integrity of change, recoverability

Amended by ADR-0114 (proposed: D4a, Grok Build replaces Cursor, with the guard
on `PreToolUse` in Claude's form).

## Context

An agent can create a working tree of the repo by itself: `git worktree add
../x` from a shell, or a native tool such as Claude Code's `EnterWorktree`
(listed in the tools of Claude Code 2.1.312,
`crates/ralphy-agent-claude/tests/fixtures/stream_json_done.jsonl:3`). A tree
outside the project folder is outside every place the operator and Ralphy
look, and nothing removes it when its work is done.

What exists today (read on 2026-12-06):

- The `ralphy hook guard` `PreToolUse` hook denies every `git worktree`
  command, `list` included (`crates/ralphy-cli/src/guard/rules.rs:55`). Only
  the Claude and Antigravity adapters install the hook. Its Claude matcher is
  `Bash|PowerShell|Edit|Write|MultiEdit|NotebookEdit`
  (`crates/ralphy-agent-claude/src/settings.rs:26`), so `EnterWorktree` is not
  judged. The other vendor CLIs have no `PreToolUse` equivalent.
- The workflow rules, the worktree rule included, are skipped in a console
  the daemon marked (`crates/ralphy-cli/src/guard.rs:406`, ADR-0093 D3).
- No Ralphy flow asks an agent to run `git worktree`; every call is in
  orchestrator code (`crates/ralphy-core/src/checkouts.rs`).
- No step of a queue run inspects git state after the agent exits.
  `QueueRun::issue` runs execute, then the protocol and verify gates
  (`crates/ralphy-core/src/runner/queue_run.rs:88-122`).
- `checkouts::remove` (`crates/ralphy-core/src/checkouts.rs:317`) removes a
  **Checkout** by name with safe gates: a clean tree, `git worktree remove`
  without `--force`, and `branch -d`, never `-D`. It takes a name under
  `.ralphy/worktrees/`, not a path.
- A console knows its working directory and repo (`session.rs:314`). Its
  creation and end pass through `SessionManager::spawn_attached`, `close` and
  `retire`. A shell console with no repo opens in the home folder with the
  repo label `"~"`.

Measured on Windows on 2026-12-06, in a throwaway clone of the lab repo:

- Claude Code 2.1.337 fires `PreToolUse` for `EnterWorktree`. Its
  `tool_input` is `{"name": "<name>"}`, with no path. The tree is created at
  `<primary>/.claude/worktrees/<name>`, on branch `worktree-<name>`, and is
  **locked** with the reason `claude session <name> (pid <pid>)`. The
  `.claude/` folder then shows as untracked in `git status`.
- `git worktree remove` without `--force` refuses a locked tree. After
  `git worktree unlock`, it removes the tree, and `branch -d` deletes its
  branch.
- codex-cli 0.173.0 has `PreToolUse`, and Ralphy already registers a status
  hook on it (`crates/ralphy-proc-util/src/hook_form.rs:402`). A hook that
  exits 2 is reported as `Failed` and the command runs. A hook that prints
  `{"decision": "block", "reason": "..."}` and exits 0 blocks the command.
- Antigravity: the guard already judges `run_command` on every
  `PreToolUse` (ADR-0086, `docs/spike/live/antigravity-784-hooks.log`). No
  worktree tool appears in its tool list. Not run again.
- Every adapter starts its CLI with full permissions (`-s
  danger-full-access`, `--force`, `--allow-all-tools`,
  `--dangerously-skip-permissions`), so no vendor sandbox stops a tree
  outside the project.
- Copilot CLI 1.0.121, with the flags the adapter passes (`--allow-all-tools`,
  no `--allow-all-paths`), refuses a shell command that names a path outside
  the folder: "Denied, no one to approve shell path (../outside-copilot)".
  `cd .. ; git -C repo worktree add C:/...` was refused the same way. Its
  repository hooks (`.github/hooks`) are skipped in a folder that is not in
  its `trustedFolders`, so they were not exercised.
- OpenCode 2.3.2 with `--standalone --auto` created a tree outside the
  folder. A 2.x plugin only reads events and cannot block a tool. A
  permission rule in `OPENCODE_CONFIG_CONTENT`,
  `{"permission": {"shell": {"git worktree add*": "deny"}}}`, refused the
  command ("Permission denied: shell") and let `git worktree list` run. The
  rule is a text pattern, not a resolved path.
- Cursor was not run: the account hit its usage limit. ADR-0042 measured
  that only `beforeShellExecution` fires in the headless CLI. Read in the
  installed bundle of cursor-agent 2026.12.04 (`index.js`, not run): a
  `beforeShellExecution` answer `{"permission": "deny", "user_message":
  "..."}` throws before the command runs; a hook fails open unless its entry
  sets `"failClosed": true`; `permissions.deny` takes `Shell(...)` entries
  from `~/.cursor/cli-config.json` and `.cursor/cli.json`, checked as a
  "hard deny". Whether `--force` skips that hard deny is not read. The
  online docs now redirect to another product's site and were not used.
  Kimi was not probed.

## Decision

**D1.** An **Agent worktree** is a working tree that an agent created, that
is not a **Checkout**. One inside the root of the **primary** is allowed. One
outside it is a violation, unless the repo setting of D3 allows it.

**D2.** The list of working trees is the one git keeps (`git worktree list
--porcelain`). Ralphy keeps no list of its own.

**D3.** Each repo has one setting, "allow Agent worktrees outside the
project". It is off by default. It turns off the blocking of D4 and the
failure of D6, and nothing else: detection, the attention list and the
collector still apply.

**D4.** The guard judges `git worktree` by its subcommand (amended
2026-12-12). `list` and `prune` are allowed. `add` and `move` are allowed
when their target is inside the root of the primary, and denied outside it.
`remove` is allowed, in any place, unless it has `--force` or the tree holds
a directory link: on Windows, git follows a junction and deletes the folder
it points at, such as the primary's shared `node_modules` (measured
2026-09-16). Those trees are removed from the ADE or with
`ralphy worktree gc --path`, which unlink the shares first. Why: the
operator wants an agent to clean up a tree it no longer needs; the first
rule denied every removal. After a `cd` in the same command, a full path is
judged as before and a relative one is denied; a console's guard says which
rule refused the command (amended 2026-12-26). Native worktree tools of a vendor CLI are in the
hook's matcher and are judged by the same target rule. `EnterWorktree` has
no path and always creates inside the primary, so it is allowed.

**D4a.** The guard runs on every vendor CLI that has a blocking
`PreToolUse`: Claude, Antigravity, and Codex. For Codex, the guard answers
with a JSON block decision on stdout, not exit 2. Copilot needs no guard:
its own path check refuses a path outside the folder, and the adapter never
passes `--allow-all-paths` or `--allow-all`. OpenCode gets deny rules in the
config the adapter already injects: `git worktree remove*`, and `add` or
`move` with a target that starts with `..`, a drive, `/` or `~`. A rule of
OpenCode reads only the text of the command and cannot see a link in a
tree, so every `remove` stays denied there (amended 2026-12-12). Cursor gets
the guard on `beforeShellExecution`, with `"failClosed": true` and the answer
in Cursor's shape (amended 2027-01-01). The hook is in a plugin folder in the
scratch config folder of the run, given with `--plugin-dir`, so nothing is
written in the project. Measured with cursor-agent 2026.12.29 under
`--force`: a hook in such a folder that answers `deny`, or that breaks, stops
the command; without `failClosed`, a hook that breaks lets it run. On a
Windows computer with no PowerShell the hooks of Cursor do not run
(ADR-0042 D20), so the guard is left out there and D6 applies. Kimi relies on
D6 until measured, and so does any command a text rule misses.

**D5.** Ralphy learns who created a tree by comparison: it lists the trees
when a queue run or a console starts, and again when it ends. Each new tree
that is not a Checkout is an Agent worktree. Its origin (run or console id,
vendor, time) is written to a small record in `.ralphy/` of the primary. The
record holds origin only; an entry whose tree git no longer lists is
dropped. When a run and a console of one repo overlap, a new tree gets both
origins.

**D5a.** While an origin is open and its process is alive, a tree it did not
list when it opened, and that has no origin in the record, is shown as its
Agent worktree, in the state "origin live". The record does not change until
the origin closes. A dead origin that never closed gives no tree: a tree made
by hand after the process died stays the operator's (D7).

**D6.** In a queue run, the comparison runs after execute and before the
protocol gate. An Agent worktree outside the root makes the item non-green,
with a reason that names the path. The check does not remove the tree: it can
hold work. When the run or the console ends, the collector removes it if it
is finished (D8, D9): a tree that holds no work is not kept. In a console,
the same finding is a notice on the attention list, not a failure, and the
notice says when the tree is already removed (amended 2027-01-01). For a
Claude, Codex or Grok Build console, D15 blocks the command first, so
the notice is left for the vendors with no guard and for a command the
guard misses.

**D7.** A tree that is not a Checkout and has no origin in the record
belongs to the operator. The collector never removes it. The operator may
remove it from the ADE or with `ralphy worktree gc --path`. Without
`--discard`, only a clean, unlocked tree goes, without `--force`. With
`--discard`, the tree goes with `--force` and its changes are lost: the
choice is the operator's, and the ADE asks first and names what would be
lost. Its branch always stays (amended 2026-12-11; discard allowed
2026-12-13). Why: the operator saw trees made outside Ralphy that only git
by hand could remove.

**D8.** An Agent worktree is finished when its origin has ended, it has no
pending change (tracked or untracked), and no commit would be lost: its
branch is merged into the default branch, or its HEAD is on another branch.

**D9.** The collector removes finished Agent worktrees: `git worktree
remove` without `--force`, then `branch -d` for a branch the agent created.
It runs `git worktree prune` for a tree whose folder is gone. It never
removes a tree that is not finished; it lists it on the attention list with
the reason. It never touches a Checkout or a tree of the operator.

**D9a.** A locked tree is finished only when the process its lock reason
names is no longer alive. The collector then runs `git worktree unlock`
before the removal. It never uses `--force`. A lock reason it cannot read
counts as alive.

**D10.** The collector runs when a queue run ends, when a console ends, and
once per registered repo when the daemon starts. It also runs on request:
`ralphy worktree gc` (with `--dry-run`) and the ADE. There is no timer.

**D11.** The safe removal gates of D9 (clean tree, no `--force`, `branch
-d`) are one rule with `checkouts::remove`: one function by path, called by
both. They are not copied.

**D12.** In the ADE, the `⋯` menu of a project has one item, "Worktrees",
with a badge of the finished count. It opens a modal that lists every tree
with its kind, origin and state, a Remove button per row, and "Clean
finished (N)". Remove on a finished tree acts at once. On a tree with
pending changes or commits found nowhere else, it asks first and says what
would be lost. A tree of the operator also has a checkbox, with "Select
all" and "Remove N selected". Its Remove and "Remove N selected" always ask
first, name the trees that would lose work, and discard them after a yes
(D7). The listing gives the state of the operator's tree too: uncommitted
changes, or commits no branch holds. Each row names its branch, or the
commit of a detached tree, the age and subject of its last commit, and a
badge when the tree is outside the project. "Select folder" ticks every
tree of the operator in one folder. A tree with a
live console or run in it has the button turned off. The setting of D3 is
in the repo settings, not in this menu.

**D13.** A console with no repo (the `"~"` label, a peer console in the home
folder) has no comparison: there is no project root. The guard of D15 still
runs in a Claude, Codex or Grok Build console there, and with no primary it refuses
every `add` (amended 2026-12-10).

**D14.** Detection lives in `ralphy-core`, which owns git and the run. The
guard rule lives in `ralphy-cli`. The vendor matcher lives in each adapter
that has a hook. The console comparison is called by `ralphy-daemon` at
console start and end. No vendor name appears in the core.

**D15.** A Claude, Codex or Grok Build console runs the guard on `PreToolUse` with
`--scope worktree` (amended 2026-12-10). In that scope the guard judges only
the rule of D4 and `EnterWorktree`; every other call runs, so a console keeps
the commands ADR-0093 D6 leaves to the operator. The denial tells the agent
to create the tree inside the project. The Claude matcher is
`Bash|PowerShell|EnterWorktree`. The guard comes after the status hook's
entry for Claude, and first in the one `PreToolUse` value for Codex. A
Codex console in a project with Codex hooks of its own gets no hook at all
(ADR-0085), so D6 still applies to it. Why: the operator saw a Claude
console create `../byo-chat-2` and wanted the command stopped, not noticed.
Measured on 2026-12-10 with Claude Code 2.1.345 on Windows, `claude -p`
with the console's settings entry: `git worktree add ../outside-probe` was
blocked and no tree was made; `git worktree add
.claude/worktrees/inside-probe` ran.

## Consequences

- A vendor with no hook can still create a tree outside the project. It is
  found only at the end of the run, so the item fails after the agent did the
  work. The spike measures how often that can happen.
- Codex gets the guard on its `PreToolUse`, so the module comment of
  `crates/ralphy-cli/src/guard.rs` ("the other vendor CLIs offer no
  `PreToolUse` equivalent") changes with the code. The comment at
  `crates/ralphy-proc-util/src/hook_form.rs:397` ("only exit 2 blocks") does
  not match codex-cli 0.173.0 and is measured again in that change.
- `checkouts::remove` is cut into a path-based removal it calls, with no
  change to its behavior or public API.
- The record of D5 is a new file format in `.ralphy/`.

## Considered options

- **A `git` wrapper on the child's `PATH`.** It would block every vendor at
  the moment of the call. It is rejected: an agent can call git by its full
  path, so it is not a guarantee, and it changes the environment of the
  child, which ADR-0072 guards. Detection at the end gives the same final
  result to every vendor.
- **A setting per vendor.** The native case that motivated it, a tree inside
  the project, is already allowed by D1.
- **A periodic collector.** A tree that is not finished waits for the
  operator; a timer adds nothing to D10.

## Compliance

- D2: not checked by code: manual, reviewed in the PR.
- D4: not checked by code as a boundary; the guard's own tests pin the rule
  (`a_remove_is_refused_when_forced_or_when_the_tree_holds_a_link`,
  `a_full_path_is_judged_after_a_cd_and_a_refusal_says_why`).
- D15: checked by `crates/ralphy-cli/src/guard/tests/worktree.rs`
  (`the_console_scope_judges_only_the_worktree_rule`) and
  `crates/ralphy-daemon/src/agent_state/tests.rs`
  (`a_console_runs_the_worktree_guard_before_a_tool_call`).
- D11: not checked by code: manual, reviewed in the PR (jscpd catches a
  literal copy only).
- D14: not checked by code: manual; the core's existing no-vendor-dependency
  check covers the crate graph, not names in strings.
