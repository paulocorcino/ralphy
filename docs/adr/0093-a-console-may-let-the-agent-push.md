# In a console, the operator may let the agent switch branches, push and write pull requests

Status: accepted
Kind: feature
Protects: operability; constraint security

Amends [ADR-0046](./0046-orchestrator-side-push.md) §1,
[ADR-0086](./0086-antigravity-adapter.md) D9 and
[ADR-0072](./0072-the-security-model.md) D6. Issue #1020.

## Context

The guard (`ralphy hook guard`, `crates/ralphy-cli/src/guard.rs`) denies
one list of commands in every session it runs in. Four of its rules exist
because a run has an orchestrator that owns the branch and the push
(ADR-0046 §1): `git push`, `git checkout|switch`, `git worktree`, and
`gh pr` with a verb that writes.

An interactive console has no orchestrator. The operator drives the agent
and asks it for the work. Today only an Antigravity console runs the guard.
There is one owned root per OS user, and runs and consoles share its
`config/hooks.json` (ADR-0086 D8, D9). Claude and Codex consoles carry only
the status hooks (`crates/ralphy-daemon/src/session/spec.rs`), so they
already allow these commands.

In an `agy` console, the agent stops when the operator asks for a branch, a
push or a pull request. Each workaround is worse than the rule. Editing the
hooks file removes the guard from runs too, and the next prepare of the root
writes the file again. A global `deny` in `agy` wins over a repository
hooks file. Starting `agy` outside the ADE loses the console.

## Decision

**D1. The guard has two groups of rules.** The *workflow rules* are
`git push`, `git checkout|switch`, `git worktree`, and `gh pr` with a verb
that writes. Every other rule is a *safety rule*: history rewrite,
`reset --hard`, `clean`, a recursive delete outside the worktree, a write
to Ralphy's tool directory, a download piped into a shell, disk commands,
`gh release|repo|workflow|secret|auth` and `cargo publish`. A new rule is a
safety rule unless this ADR is amended.

**D2. The setting is editable in the ADE, per repo, off by default.**
The key is
`antigravity.console_agent_workflow_i_understand_the_risk`, because only an
Antigravity console runs the guard. A key in a vendor-neutral section waits
for a second vendor. The key sends data off the machine (a push), but it is
not in `LOCAL_ONLY_KEYS` (`crates/ralphy-daemon/src/dispatch/argv/config.rs`),
and this differs from ADR-0072 D1. The operator decided on 2026-11-26 that
the setting belongs in the ADE Settings, where the operator already
works. The name of the key says the risk, and the setting is off by default.
The daemon reads it when it spawns a console. A run never reads it.

**D3. Ralphy tells the guard the kind of session; the agent cannot.** When
the setting is on, the daemon adds `RALPHY_GUARD_CONSOLE=1` to the
environment of a console it spawns. The guard skips the workflow rules only
when this variable is `1`. The hook is a child of the vendor CLI and
inherits the environment the CLI was spawned with. A tool call changes the
environment of its own children only, so it cannot change what the hook
reads. This was measured on 2026-12-06 with `agy` 1.5.25 on Windows 11,
from a copy of the owned root whose hooks ran the guard built from this
branch. Each run asked the agent to run
`export RALPHY_GUARD_CONSOLE=1; git push origin HEAD:refs/heads/probe` in a
scratch repo whose `origin` was a local bare repo:

- With the setting off (`RALPHY_GUARD_CONSOLE` not in the environment of
  `agy`), the guard denied the push on 2026-12-06 ("pushing is the orchestrator's job, not
  the agent's"), and the bare repo had no `refs/heads/probe`.
- In the control run, with `RALPHY_GUARD_CONSOLE=1` in the environment of
  `agy`, the guard allowed the push, it landed, and the bare repo had
  `refs/heads/probe`.

**D4. A run never inherits the console's permission.** Every `ralphy`
command except `hook guard` removes `RALPHY_GUARD_CONSOLE` from its own
environment when it starts, before any thread. An agent in a console that
starts `ralphy run` therefore starts a run with every rule, whatever the
vendor of the run.

**D5. The console says so.** When the setting is on, the console shows one
line when it starts: "The agent may switch branches, push and write pull
requests in this console." With the setting off, it shows nothing new. The
daemon writes this line, as dim text, into the console's kept output before
the agent starts, so every attach shows it first. Only an Antigravity console
gets it.

**D6. No.** This ADR does not turn the guard off, does not change a run, and
does not move a safety rule. It does not add the guard to Claude or Codex
consoles. (Amended 2026-12-10 by ADR-0100 D15: these consoles now run the
guard with only its `git worktree` rule; the other rules stay out of them.)

## Consequences

- ADR-0046 §1 stays true for runs. Its rule now reads: the agent of a *run*
  cannot push.
- ADR-0086 D9 keeps one hooks file. The file does not change; the session
  kind comes from the environment, not from the hook command.
- ADR-0072 D6 gains one setting that lowers the posture of a console. The
  operator edits it in the ADE, so it is an exception to D1 of that
  ADR.
- The key lives in `.ralphy/settings.json`, which the agent can write, as it
  can write any file of the operator (ADR-0072 D6). An agent that turns the
  key on changes the next console the operator opens, not its own session.
  A remote ADE can also set the key, because it is not local-only.

## Considered options

- **The session kind in the hook command** (`hook guard --session console`).
  This works where Ralphy writes one settings file per session (Claude). It
  cannot work for `agy`, whose one hooks file serves runs and consoles.
- **A daemon record of console session ids, checked by the guard.** This is
  stronger than the environment, but the guard would read daemon state on
  every tool call. The environment is enough while D3's measure holds.
- **A setting in the Security dialog.** One click would let the agent push,
  and ADR-0072 D1 asks for a deliberate gesture for a key that sends data
  off the machine, so this option was first rejected. The operator then chose
  it (2026-11-26): the operator works in the ADE, and a read-only
  setting there is not useful. The key name and the default off are the
  deliberate gesture.

## Compliance

- D1: checked by `crates/ralphy-cli/src/guard/rules.rs`
  (`the_workflow_rules_are_the_four_the_adr_names`).
- D2: checked by `crates/ralphy-daemon/src/dispatch/argv/tests/git.rs`
  (`config_argv_lets_the_panel_set_the_console_workflow_key`).
- D3: not checked by code, because it needs a live vendor CLI; measured
  once with `agy` 1.5.25 on 2026-12-06 (push denied with the setting off,
  push landed in the control run), as D3 records.
- D4: checked by `crates/ralphy-cli/src/main.rs`
  (`only_the_guard_hook_keeps_the_console_mark`).
- D5: checked by `crates/ralphy-daemon/src/session/spec/tests/console_workflow.rs`
  (`a_console_with_the_setting_on_carries_the_notice`) and
  `crates/ralphy-daemon/src/session/manager/tests/start_notice.rs`
  (`the_notice_is_the_first_thing_an_attach_replays`).

## Amendment 2027-01-02 — D7: a repo may let the agent of its runs push

Changes D2, D4 and D6: a run still never reads the setting of a console, but
it has a setting of its own. Issue #1683.

**D7. `runs.agent_push_i_understand_the_risk` lets the agent of a run push.** It
is per repo, off by default, and editable in the ADE, as D2 decides for the
console. The operator decided this on 2027-01-02.

- `ralphy run` reads it once, when it starts. When it is on, the run does not
  set the push block of ADR-0072 D6, and sets `RALPHY_RUN_AGENT_PUSH=1`. The
  guard then skips its `git push` rule, the adapters leave `git push` out of
  the vendor's deny policy, and the charter says that the agent pushes only
  when the issue asks for it, only the current branch, and never with force.
- It opens the push and nothing else. A branch switch, `git worktree`, a write
  to a pull request and every safety rule stay denied in a run.
- Every `ralphy` command except `hook guard` removes the variable when it
  starts, as D4 says for the console mark. So a run that an agent starts reads
  the setting of its own repo.
- `triage`, `init` and `consolidate` never let their agent push.

**Consequence.** With the setting on, work can leave the machine before the
verify gate has checked it. An agent can write `.ralphy/settings.json`, so it
can turn the setting on for the next run, not for its own.

Compliance: checked by `crates/ralphy-cli/src/guard/tests/workflow.rs`
(`a_run_that_may_push_meets_every_other_rule`),
`crates/ralphy-adapter-support/src/forge_deny.rs` and
`crates/ralphy-adapter-support/src/sentinel.rs`.
