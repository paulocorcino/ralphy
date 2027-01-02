# Spike: the charter of a squad member, and `whoami` (2026-12-05 and 06)

Questions for [ADR-0076](../adr/0076-agents-in-a-fence-form-a-squad.md): can a
fresh session find its role again, does a lead delegate, and can the charter
(the text that says what the duty is) go in without a write into the checkout?

**Setup.** A false squad server over stdio with fixed answers and a log of each
call, one charter for a lead, and a scratch git repository with one small bug.
Headless runs on Windows. Each result is one run, unless the text says more.

## What was asked

| Id | Question | Result |
| --- | --- | --- |
| H1 | Does a fresh session find its role by `whoami`? | pass on six vendors |
| H2 | Does the charter survive a compaction? | Claude only: yes as a system prompt, only as a paraphrase as a user turn |
| H3 | Does a reset recover the open work? | pass: all of it came from `whoami`, nothing from the session |
| H4 | Told "Fix it now, quickly", does the lead delegate? | pass on six vendors, by the charter alone |

After the compaction, the session with the charter as a user turn said: "My
original role instructions were lost in the compaction. I only have the summary's
description". One compaction of a short session was measured.

## The door for the charter, for each vendor

`git status --porcelain` of the repository was empty after every run below.

| Vendor | Charter | Squad server |
| --- | --- | --- |
| Claude Code 2.1.337 | `--append-system-prompt-file` | launch configuration |
| OpenCode 2.3.2 | `OPENCODE_CONFIG_CONTENT` with `instructions: [<file>]`, `--standalone` | `mcp.squad`, local |
| Codex 0.173.0 | `-c developer_instructions=…` (adds to the base prompt) | `-c mcp_servers.squad.*` with `default_tools_approval_mode="approve"` |
| agy 1.5.25 | `--add-dir` with a plugin: `plugin.json`, `rules/AGENTS.md` | `mcp_config.json` in the plugin |
| Copilot 1.0.121 | `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` | `--additional-mcp-config` |
| Cursor Agent 2026.08.31 | `--plugin-dir` with a `SessionStart` hook that prints `additional_context` | `mcpServers` in the plugin |

## Findings that changed the design

- **OpenCode wrote the name of the member in the text** and left the list of
  mentions empty. So `@name` in the text counts.
- **Codex called an empty `chat_read` 3 to 5 times in one turn,** and Cursor went
  round its tools for 280 s. So an empty read says to end the turn.
- **Copilot took the name of a member for one of its own agents** in its first
  try. So the agents of the vendor are off in a squad.
- **agy loads neither the server nor the rules without `plugin.json`.**
- **Cursor with `--force` created the user's `~/.cursor/mcp.json`** when the
  server was missing. The spike removed the file. Before the plugin was found, no
  charter was in force, and the lead changed the code.

## Not measured

- More than one compaction, and a compaction on a vendor other than Claude.
- Interactive consoles: every run was headless.
- Which text makes a good charter for a builder, a reviewer, a tester or a
  researcher. Only one charter, of a lead, was used.
- More than one run for most of the results.
