# The overnight run

Point Ralphy at your GitHub issues and it works them while you are away. For each issue it
plans the work, lets an agent write the code, commits, runs the tests again itself, and
closes the issue if they pass. In the morning you read the branch and merge what you like.

This is [Geoffrey Huntley](https://ghuntley.com/ralphy/)'s "Ralph" loop (plan, execute,
commit, verify, repeat) over your real issues, with limits that make it safe to leave
running.

## Two labels choose the work

- `AFK` (or `ready-for-agent`), "away from keyboard": the issue joins the queue.
- `HITL` (or `ready-for-human`), "human in the loop": Ralphy never touches it.

Ralphy ignores issues with neither label. A few more labels control triage, staged plans and
"stop before this one", but most days you use only these two.
[The full label rules](adr/0016-queue-label-precedence.md)

## Start small

```bash
ralphy init                              # guided setup: environment check, labels, repo prep

ralphy run --only-issue 13 --dry-run     # 1. plan one issue: no code, no commits
ralphy run --only-issue 13               # 2. do that one issue
ralphy run --deadline-hours 8            # 3. the whole queue, overnight
```

[Getting started](getting-started.md) explains each step of `ralphy init` and of a first
run.

When you trust it, a run usually looks like this:

```bash
ralphy run --agent <agent> --branch-mode <current|new>
```

- `--agent` chooses who writes the code. You can also plan with one agent and write the code
  with another. [All agents](agents.md)
- `--branch-mode` chooses where the commits land. `new` (the default) creates a branch
  `afk/run-<stamp>`, so the branch you are on does not change; `current` commits on the branch
  you are on. In both modes Ralphy refuses to start on a repo with uncommitted changes.

The other flags (deadlines, planning models, stopping before an issue) are in the
[run options reference](run-options.md), and `ralphy run --help` prints the same list.
To run on a timer, see [scheduling](scheduling.md).

## From an idea to a backlog

Ralphy works on issues, so you need some first. Inside your agent, three skills take an idea
to ready issues: `grill-with-docs` writes a short document with you so the agent understands
what you want, `to-prd` turns it into a spec, and `to-issues` splits the spec into small,
independent, labeled issues. `ralphy init` can install those skills for you.

## The morning after

Open the Changes panel in the ADE and read the diff, or use the shell:

```bash
git log --oneline origin/main..afk/run-<stamp>     # see what landed
git diff origin/main..afk/run-<stamp>

# Happy? Merge it.           # Not happy? Delete the branch:
git checkout main            #     your main was never touched.
git merge afk/run-<stamp>    git branch -D afk/run-<stamp>
```

## Why it is safe to leave running

- It does not start on a repo with uncommitted changes, so your own work is not at risk.
- The run commits locally. Ralphy never pushes and never opens a pull request; you push, from
  the ADE or the shell.
- Each issue has a time budget, so a stuck issue cannot run forever.
- The run stops at the first failure and gives you the branch as it is, so one stuck issue
  does not use the whole night.
- An issue closes only when Ralphy itself saw the tests pass, whatever the agent reported.
  [Verify gate](verify-gate.md)
- Claude Code sessions block `git push`, pull request writes, `reset --hard` and other
  destructive commands during a run. Codex, OpenCode, Copilot, Antigravity and Grok Build
  sessions block pushes and pull request writes. Kimi relies on its vendor's own controls.
  For every agent, git itself refuses a push to another computer, also from a script, unless
  the repo turns on `runs.agent_push_i_understand_the_risk`.
  [SECURITY.md](../SECURITY.md)
- Issue comments from people who are not collaborators on the repo never reach the agent.
