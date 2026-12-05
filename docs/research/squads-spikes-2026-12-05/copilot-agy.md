# Squad spike: Copilot CLI and Antigravity `agy` (S1, S2, S4)

Date: 2026-12-05. Windows 11. Copilot CLI 1.0.117, `agy` 1.5.20 (from
`--version`). Scratch repo in `%TEMP%`, deleted after. Test server: Python MCP
over HTTP on `127.0.0.1`, one tool `inbox_read`, bearer token required, every
request logged. **Measured** = seen in a run; **inferred** = from help text or
docs inside the binary.

## Copilot CLI 1.0.117

**S1 MCP: yes (measured).** One flag per launch:
`--additional-mcp-config @squad.json`, with
`{"mcpServers":{"squad":{"type":"http","url":"http://127.0.0.1:<port>/mcp","headers":{"Authorization":"Bearer ${RALPHY_SQUAD_TOKEN}"}}}}`.
Copilot expands `${RALPHY_SQUAD_TOKEN}` from its environment, so the server
received the real token (measured). It tries `server/discover` before
`initialize`. The model listed and called `inbox_read`. In `-p` the call needs
`--allow-tool=squad` (inferred from the help text).

**S1 fallback: yes (measured).** `--allow-tool='shell(ralphy:*)'` let
`ralphy squad read` run in `-p` with no approval. `shell(ralphy squad)` and
`shell(ralphy squad:*)` did not match (measured): only known tools such as
git are matched with a subcommand. The rule allows every `ralphy`
subcommand; `--deny-tool` can narrow it.

**S2 charter: yes (measured).** Set the environment variable
`COPILOT_CUSTOM_INSTRUCTIONS_DIRS=<dir>` and write the charter to
`<dir>/.github/instructions/squad.instructions.md`. The first reply started
with the marker `ZEBRA-CHARTER-41`. An `AGENTS.md` or
`.github/copilot-instructions.md` in that folder was not loaded (measured with
`copilot instruction list`). `--no-custom-instructions` would turn this off
(inferred).

**S4 doorbell: a door at the end of a turn, not for an idle session.**
`--plugin-dir <dir>` holds `plugin.json` (`{"name":"squad-spike",...}`) and
`hooks/hooks.json`. That file has `agentStop` with `timeoutSec: 120`.
The hook printed `{"decision":"block","reason":"<fixed doorbell text>"}`
(the SDK type `AgentStopHookOutput`). Measured in a pywinpty session:

- The hook ran after the first reply. It waited 20 s and then answered
  `block`. Copilot showed the reason as a new user turn, and the agent called
  `inbox_read`. The second `agentStop` had `stop_hook_active: true`.
- While the hook waited, the screen showed `Working`. The session is busy
  during the wait, not idle.
- Plugin hooks ran only in a trusted folder. In the console, the answer
  "1. Yes" was for this session only, and no trust was saved. In `-p` they
  needed `--trust-folder`. Without trust, its hooks did not run (measured).

After `agentStop` returns, no hook starts a turn in an idle session;
`additionalContext` works only inside a turn (inferred from
`copilot help hooks`). An idle Copilot console gets a typed doorbell (D5); a
`working` one can use `agentStop` `block`.

## Antigravity `agy` 1.5.20

Runs used a scratch `--gemini_dir` and `gemini-4-neon-low`.

**S1 MCP: yes, per launch, but the token is written in a file (measured).**
`--add-dir <ext>` with `<ext>/.agents/plugins/squad/plugin.json` and
`<ext>/.agents/plugins/squad/mcp_config.json`:
`{"mcpServers":{"squad":{"serverUrl":"http://127.0.0.1:<port>/mcp","headers":{"Authorization":"Bearer <token>"}}}}`.
The server is renamed `<plugin>_<server>`. The headless allow rule is
`--settings '{"permissions":{"allow":["mcp(squad_squad/inbox_read)"]}}'`;
`mcp(squad/inbox_read)` was auto-denied (measured). `agy` does **not** expand
`${RALPHY_SQUAD_TOKEN}` in headers, in the root's `config/mcp_config.json`
or in a plugin's file. The literal text was sent, and the server answered 401
(measured). So Ralphy must write the token into a folder for each console.
The `--add-dir` folder becomes part of the agent's workspace (measured: hook
`cwd` was the add-dir). The root's `config/mcp_config.json` also works, but
the root is shared by every console (ADR-0086 D8).

**S1 fallback: allowed in headless with no rule (measured).**
`ralphy squad read` ran in `-p` with no rule (default
`toolPermission=request-review`, auto mode). The rule
`--settings '{"permissions":{"allow":["command(ralphy squad)"]}}'` was loaded
(the log shows `Allow:[command(ralphy squad)]`), and the command ran. Whether a
console asks without the rule was not measured.

**S2 charter: yes (measured).** The same `--add-dir` plugin, with
`rules/AGENTS.md`. The first reply started with `ZEBRA-CHARTER-41`, both in
headless mode and in the console.

**S4 doorbell: a door at the end of a turn (measured).** In the same plugin,
`hooks.json` had `{"squad":{"Stop":[{"type":"command","command":"python
.../stop_hook.py agy 20","timeout":120}]}}`. The hook waited 20 s and printed
`{"decision":"continue","reason":"<doorbell text>"}`. `agy` added the reason as
a `SYSTEM_MESSAGE` ("Stop hook blocked termination: …") and ran a new model
step. In `-p` that step called `inbox_read` (measured). In a pywinpty
console the `continue` step also ran (measured), but the model did not see the
MCP tool there. That console used a new root whose Terms of Service screen
stayed unanswered: accepting the terms for the user was refused. A console in
an accepted root is not measured. The embedded docs say hooks "run
synchronously and block the agent loop (no async execution)", so no hook wakes
an idle session (inferred); that doorbell stays typed (D5). `PostInvocation`
`force_continue` is a second door at the end of a turn (inferred).

## Other findings

- Copilot 1.0.117 refuses `--no-remote`: "error: --no-remote was removed"
  (measured). Ralphy still passes it in
  `crates/ralphy-agent-copilot/src/command.rs:97` and `catalog.rs:244`, so
  Copilot runs and the catalog probe fail on this version.
  Follow-up (#1164, Copilot 1.0.121): no flag or config key replaces it.
  Remote control is off unless `/remote on` is typed in an interactive
  session; the debug log of a `-p` run says `Remote exporter setup:
  syncEnabled=false, shouldStart=false`. Ralphy dropped the flag. (measured)
- Copilot's `--model` failed with "not available" for four small models; the
  default (Copilot Fusion) worked, at 0.04 to 0.2 AI credits per run.

## Table

| Vendor | S1 (MCP) | S1 fallback (CLI allow rule) | S2 (charter) | S4 (doorbell) |
| --- | --- | --- | --- | --- |
| Copilot 1.0.117 | yes: `--additional-mcp-config @file`, HTTP + `headers`, `${RALPHY_SQUAD_TOKEN}` expanded; `--allow-tool=squad` | yes: `--allow-tool='shell(ralphy:*)'` (`shell(ralphy squad)` does not match) | yes: `COPILOT_CUSTOM_INSTRUCTIONS_DIRS=<dir>` + `<dir>/.github/instructions/*.instructions.md` | end of turn yes: `--plugin-dir` `agentStop` → `{"decision":"block","reason":…}` (needs folder trust); idle: no, typed |
| `agy` 1.5.20 | yes: `--add-dir <ext>` + `.agents/plugins/<p>/mcp_config.json`; token written in the file (no env expansion); allow `mcp(<p>_<server>/inbox_read)` via `--settings` | yes: `--settings '{"permissions":{"allow":["command(ralphy squad)"]}}'`; headless ran it without the rule too | yes: same plugin, `rules/AGENTS.md` | end of turn yes: plugin `hooks.json` `Stop` → `{"decision":"continue","reason":…}`; idle: no, typed |
