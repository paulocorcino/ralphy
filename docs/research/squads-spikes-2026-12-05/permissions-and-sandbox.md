# Squad CLI: vendor sandbox, env and allow rules (spike, 2026-12-05)

For ADR-0076 D3 and D6. Windows 11. Versions (measured):
`claude` 2.1.337, `codex-cli` 0.173.0, `opencode` v2.3.2.

## Setup

- A Python server on `127.0.0.1:<random port>` logged each POST and its
  `Authorization` header.
- A stand-in `ralphy` (`.cmd` and `sh` wrappers of a PowerShell probe)
  printed whether both variables were set, then POSTed with
  `Bearer $RALPHY_SQUAD_TOKEN`. Each launch had its own token.
- Workspace: a new git repo in `%TEMP%\squad-spike-perm\ws`, deleted after.

## 1. Codex sandbox

Command: `codex exec --ephemeral -m gpt-6-luna -C <ws> [flags] "<prompt>"`.
The user config has `[windows] sandbox = "elevated"`.

- No sandbox flag: the banner says `sandbox: read-only`, `approval: never`.
  `ralphy squad send hi` reached the server with the right bearer token.
  A write in the workspace failed with "Access is denied". (measured)
- `-s workspace-write`: banner `sandbox: workspace-write [workdir, /tmp,
  $TMPDIR]`. The probe reached the server with the token. (measured)
- Codex asked for no approval in either case. `codex exec` always shows
  `approval: never`, even with `-c approval_policy="on-request"`.
  `approval_policy="untrusted"` is refused: "no longer supported". (measured)
- The sandbox did not block outbound network at all: `http://example.com`
  returned 200 inside workspace-write; `https://` failed with a TLS error,
  with or without `-c sandbox_workspace_write.network_access=true`. So
  loopback needs no setting here. (measured) Other Windows sandbox modes
  were not measured.
- With `--ignore-user-config -s workspace-write`, the banner fell back to
  `sandbox: read-only` and the model ran no command. Codex on Windows
  depends on the user's `[windows] sandbox` setting. (measured)
- In the first run, `python` from `%LOCALAPPDATA%` was not found inside
  the sandbox, so the probe was rewritten in PowerShell. (measured)

Allow rule. No per-launch flag or `-c` key loads an extra rules file
(docs: rules load from `rules/` in each active config layer; project rules
only when the project layer is trusted). A `forbidden` rule in
`<ws>/.codex/rules/` was ignored, also with
`-c projects.'<ws>'.trust_level="trusted"`. (measured) The same rule as a
new file in `~/.codex/rules/zz-squad-spike.rules` (added, tested, removed)
blocked the command: "policy forbids commands starting with `ralphy
squad`". So Codex parses `pwsh.exe -Command 'ralphy squad send hi'` and
matches the prefix rule `prefix_rule(pattern=["ralphy", "squad"],
decision="allow")`. (measured for `forbidden`; `allow` inferred) In
practice no rule is needed: the command runs inside the sandbox, so Codex
does not ask. (measured in exec; inferred for the interactive TUI)

## 2. Claude

Settings file passed with `--settings <file>`:

```json
{ "permissions": { "allow": ["Bash(ralphy squad:*)", "PowerShell(ralphy squad *)"],
                   "deny": ["SendMessage"] },
  "crossSessionInbound": "refuse" }
```

Command: `claude -p --model haiku --no-session-persistence --settings <file>
--permission-mode manual --permission-prompts none "<prompt>"`. The user
settings were loaded too.

- Bash tool and PowerShell tool: `ralphy squad send hi` ran and reached
  the server; `touch` / `Set-Content` were denied ("requires approval ...
  no approval surface"). (measured)
- Control, same file without the allow list: `ralphy squad send hi` was
  denied. So the rule does the work. (measured)
- `--permission-mode default` (not in the help list) was accepted; the
  allowed command ran. (measured)
- `"crossSessionInbound": "refuse"` and the deny on `SendMessage` printed no
  warning. A bogus value printed: `"crossSessionInbound" must be one of
  "accept", "hold", "refuse"`. So `refuse` is accepted. (measured) A deny on
  an unknown tool name also printed no warning, so silence does not prove
  `SendMessage` is a real tool name. (measured)

## 3. OpenCode

`opencode run --archived -m <model> "<prompt>"` with
`OPENCODE_CONFIG_CONTENT='{"permission":{"bash":{"*":"ask","ralphy squad *":"allow"}}}'`.
The requested model `anthropic/claude-haiku-5-5` failed ("invalid
x-api-key"); `opencode/deepseek-v4.1-flash-free` was used. (measured)

- `--standalone`: `ralphy squad send hi` ran and reached the server;
  `touch` was auto-rejected ("permission requested: shell ...
  auto-rejecting"). Control with only `"*":"ask"`: `ralphy squad` was
  rejected. (measured)
- No config: both commands ran with no ask. (measured)
- Without `--standalone`, `run` used the user's shared `serve --service`
  (started 2026-11-29). The env vars still reached the command, but
  `OPENCODE_CONFIG_CONTENT` was not applied: a write ran with no ask.
  (measured) So the allow rule needs a private server. That run left an
  `opencode-pty.exe daemon` child (PID 45748) under the user's service; it
  was not stopped.

## 4. Env inheritance

Every probe run printed both variables as set, and the server saw the
right token. Codex's default `shell_environment_policy` kept the `*TOKEN*`
name. (measured)

## Summary

| Vendor | Loopback reachable | Env inherited | Allow rule that works | crossSessionInbound accepted |
| --- | --- | --- | --- | --- |
| Claude 2.1.337 | yes (no sandbox) | yes, both | `--settings` file: `"allow": ["Bash(ralphy squad:*)", "PowerShell(ralphy squad *)"]` | yes, `"refuse"` with no warning |
| Codex 0.173.0 | yes, read-only and workspace-write, no setting needed | yes, both | none needed (runs in sandbox, no ask); rule text `prefix_rule(pattern=["ralphy", "squad"], decision="allow")` loads only from `~/.codex/rules/` (no per-launch way found) | n/a |
| OpenCode 2.3.2 | yes (no sandbox) | yes, both, also via the shared service | `OPENCODE_CONFIG_CONTENT={"permission":{"bash":{"*":"ask","ralphy squad *":"allow"}}}`, only with `--standalone` | n/a |
