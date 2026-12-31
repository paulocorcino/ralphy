# What a long agent session costs, and which setting lowers it

Measured on 2026-12-31. [ADR-0113](../../adr/0113-the-daemon-passes-the-console-limits-in-the-vendors-form.md)
rests on this study.

The question was whether Ralphy should have a hook that saves tokens, for one
project at a time. The answer: no. The size of the conversation is what costs,
and the vendors already have a setting for it.

## The ideas that were compared

| Idea | What it does | What its authors claim | What was found |
| --- | --- | --- | --- |
| Spotify "shunt" | A hook blocks a whole read of a file over 350 lines and sends it to a cheaper model | 90% fewer tokens | The 90% compares one file with its summary, not a session |
| Google SpannerCG | A graph of the code replaces searches | up to 50% fewer tokens | No method is published, and it needs Spanner |
| rtk | A hook makes the output of commands shorter | up to 90% of the output of Bash | An estimate of `bytes / 4`; its README says it is not the cost |

An outside benchmark on whole sessions (one author, one repository, ten
questions) found: shunt with only the hook cost 8% more; with a prompt that
asks for it, 26% less. The code graph never cost less.

Sources: <https://engineering.atspotify.com/2026/9/portal-by-spotify-cut-my-claude-code-token-usage-by-90>,
<https://x.com/aintonio_dev/status/2135388448013910336>,
<https://cloud.google.com/blog/products/databases/cut-ai-coding-agent-token-costs-with-code-graphs-on-spanner>,
<https://github.com/rtk-ai/rtk>.

## What the transcripts show

The scripts in this folder read the Claude Code transcripts of one account and
price them at list price. A tool result is paid when it is written to the cache
and again in each later call of the session. One token is 2.37 characters (the
median of about 2,000 large results).

The share of the cost each idea can reach, before any saving:

| | Ralphy repo | A group of seven service repos |
| --- | --- | --- |
| Total | about $6,200, 30 days | about $20,700, ten weeks |
| Whole reads over 350 lines (shunt) | 4.6% | 0.9% |
| Commands rtk covers | 7.2% | 8.0% |
| The fixed start of each session | 20–24% | 17% |

- Large files are not enough for shunt. The service repos have 382 files over
  350 lines, the largest of 2,259, and the agents read them in ranges.
- Almost every command rtk covers already ends in a pipe, and rtk changes only
  the last stage of a pipe.
- In the service repos nine long console sessions are 68% of the cost. Each
  call reads the whole conversation again.

## The context limit

`context_cap.py` replays the main sessions with a lower limit. With the real
limit of the period (367,000 tokens) it gives 75 compactions, where 79 happened,
and a cost 5% above the real one. Service repos, from 2026-12-21:

| Compaction at | Cost of the consoles | Compactions |
| --- | --- | --- |
| 300,000 | −4.5% | 104 |
| 250,000 | −11% | 144 |
| 200,000 | −15% | 223 |
| 150,000 | −8% | 496 |

The Ralphy repo gives −13% at 200,000. Below that, the cost of the compactions
is larger than what they save.

**Claude Code compacts 33,000 tokens before the limit** (`/context`, Claude Code
2.1.358: a default limit of 400,000 and a buffer of 33,000). A limit of 250,000
compacts at about 217,000, near the best row. A limit of 200,000 compacts at
about 167,000.

Not measured: what the agent forgets after more compactions.

## Which source wins in Claude Code

Measured with Claude Code 2.1.358 on Windows, `claude -p`, in a folder whose
`.claude/settings.json` sets the variable to 300,000:

| Where the value is set | What `/context` shows |
| --- | --- |
| The process, no project setting | the value of the process |
| The process, with the project setting | 300k: the process loses |
| The `env` of the `--settings` file, with the project setting | the value of the `--settings` file |

With `CLAUDE_CODE_SUBAGENT_MODEL=haiku`, an agent that asked for `sonnet` got
`sonnet`. With `CLAUDE_CODE_SUBAGENT_MODEL_FORCE=1` too, the agent could not
name a model and the subagent ran on Haiku.

A default model alone does little: in the Ralphy repo 402 of 712 subagent calls
asked for `opus`.

## The other vendors

From their documentation and the versions installed on 2026-12-31. Nothing here
was tested in a session.

| Vendor | Context limit | Model of the subagents | Large tool output |
| --- | --- | --- | --- |
| Codex 0.179 | `model_auto_compact_token_limit`; window of 272,000 or 500,000 | `agents.default_subagent_model`; no way to force one was found | cut at 10,000 tokens |
| Antigravity 1.6.6 | `AGY_CLI_AUTO_COMPACT_OVERRIDE`, tokens or percent, from 1.5.15 | only in the file of each agent | a limit for each step |
| Copilot 1.0.129 | only `--context default` (about 200,000) or `long_context` (1M) | `subagents.agents.<name>.model` | handled; no value found |
| OpenCode 2.3.2 | `compaction.buffer`: the space left, not the limit | `agents.<name>.model` | cut at 2,000 lines or 50 KB |

Only in Claude Code was a compaction of an idle conversation found.

## Codex is removing `-c`

Ralphy gives Codex its hooks and its effort with `-c key=value`.

- 2026-12-02, [openai/codex#65357](https://github.com/openai/codex/pull/65357):
  `--config` is deprecated and takes only a frozen list of keys. An unknown key
  is an error.
- 2026-12-03, [#65578](https://github.com/openai/codex/pull/65578): "As Codex
  phases out `--config`", it counts which keys are still used.
- 2026-12-15, [#68347](https://github.com/openai/codex/pull/68347): the TUI warns
  once for each launch.
- 2026-12-26, [#70895](https://github.com/openai/codex/issues/70895): another
  tool asks for a replacement for hooks. No answer on 2026-12-31.

`hooks` and `model_reasoning_effort` are on the frozen list, and Codex 0.179
accepted both. No date for the removal is published.

**A profile file is not a replacement.** With `codex exec` 0.179 on Windows, a
file `<name>.config.toml` in `$CODEX_HOME`, chosen with `-p <name>`, did carry
two hooks and the effort. But another project tested the interactive UI of 0.180
([teamBuzzle/cozzle#102](https://github.com/teamBuzzle/cozzle/issues/102)) and
found two problems, which were not tested again here:

- Codex saves the settings of the operator to the profile file, not to
  `config.toml`. If Ralphy removed the file, those changes would be lost.
- The profile takes the place of the one the operator chose.

The same tests found that 0.180 has `--effort`, that `-c` still works, and that
`-c` or a profile makes the UI show a warning at the start: it runs without the
shared background server. With `--no-daemon` the warning was gone.

So the hooks stay on `-c` until Codex has another way to give them for one
launch.

## Run the scripts again

```sh
python token_reach.py                       # what each idea can reach
python token_prefix.py                      # characters per token, fixed start
python context_cap.py <folder> [since]      # replay with lower limits
python context_weeks.py <folder>            # cost for each week
python sub_recent.py <folder>               # models of the subagents
```

`<folder>` is a regular expression on the folder names in `~/.claude/projects`.
The scripts only read, and they print no text of a conversation.
