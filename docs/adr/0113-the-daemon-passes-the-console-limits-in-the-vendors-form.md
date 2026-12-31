# The daemon passes the limits of a console in the vendor's own form, from the vendor's own section

Status: accepted
Kind: feature
Protects: observability and cost; extensibility

Amends [ADR-0059](./0059-agent-state-by-hooks.md) §5: the settings file of a Claude console may
hold an `env` block beside the hooks.

## Context

A long console session pays for its whole conversation in each call. In a group of service repos,
nine console sessions were 68% of the cost of ten weeks
([study](../research/context-cost-2026-12-31/README.md)). Claude Code can shorten the conversation
earlier, and can run its subagents on a cheaper model, but only from its own settings files, which
the operator edits by hand on each host.

Two measured facts decide the form (Claude Code 2.1.358, 2026-12-31):

- A variable of the process loses to the `env` of any settings file. An operator who has
  `CLAUDE_CODE_SUBAGENT_MODEL` in `~/.claude/settings.json` would see no effect.
- The `env` of the file given with `--settings` wins over the process, the user file and the
  project file.

The other vendors have a similar setting, each in another form and unit.

## Decision

- **D1.** The limits are settings of one repo, in the section of the agent:
  `claude.console_context_limit` (tokens), `claude.console_subagent_model` and
  `claude.console_subagent_model_force`. With none set, Ralphy passes nothing and the vendor
  chooses.
- **D2.** For Claude, the daemon writes them in the `env` of the `--settings` file it already
  writes for each console. It never sets them on the process.
- **D3.** They apply to consoles only. A run has auto-compaction off, and its models are chosen by
  the plan.
- **D4.** The accepted values are in `ralphy_proc_util::claude_console`. `ralphy config set` refuses
  any other value. The daemon ignores one that was written by hand.
- **D5.** Forcing the model is a separate switch, off by default, and does nothing without a model.
  It also takes the stronger model from a subagent that reviews.
- **D6.** There is no key for all vendors. A vendor gets its own key, with only the values its CLI
  accepts, after a test on the installed CLI shows that the value has an effect:

  | Vendor | Form | State |
  | --- | --- | --- |
  | Antigravity | `AGY_CLI_AUTO_COMPACT_OVERRIDE` in the process | next, it takes tokens: #1640 |
  | Codex | `model_auto_compact_token_limit` | waits for a replacement of `-c`, which Codex is removing: #1641 |
  | Copilot | `--context default` or `long_context` | a choice of two, not a number |
  | OpenCode | `compaction.buffer` in `OPENCODE_CONFIG_CONTENT` | needs the window of each model |

## Consequences

- The value applies when a console starts, also when it wakes from sleep. A console that runs keeps
  its value.
- When the settings file cannot be written, the console starts without the limits and the daemon
  logs it, as for the hooks.
- `/autocompact` in such a console says that the variable is in force.
- A lower limit means more compactions, and the agent may forget details. The effect on the work was
  not measured.

## Considered options

- **Variables of the process**, as for the classic screen: rejected, they lose to the operator's
  settings file.
- **The `autoCompactWindow` key**: rejected, a variable in the operator's settings file wins over it.
- **One neutral key for every vendor**: rejected. The units differ (tokens, two levels, space left),
  so one value would be wrong for some.
- **A hook that sends large reads to a cheaper model, a code graph, or rtk**: rejected. They reach
  0.9% to 8% of the measured cost before any saving.
