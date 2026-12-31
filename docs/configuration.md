# Configuration reference

Every knob Ralphy persists, what it defaults to, and where it lives. This page
is the complete map of `ralphy config`, and `ralphy config --help` lists the
same keys. The settings of the daemon, such as its port, are in
[daemon.md](./daemon.md#the-port-and-the-address). The design rationale is in
[ADR-0010](./adr/0010-settings-and-opencode-model-default.md) (settings store),
[ADR-0011](./adr/0011-verify-gate-before-close.md) (verify gate),
[ADR-0015](./adr/0015-deterministic-protocol-gate.md) (`require_verify_gate`),
[ADR-0019](./adr/0019-cloudevents-event-sink.md) (events sink), and
[ADR-0021](./adr/0021-assignee-scoped-queue.md) (assignee filter).

## The one rule: precedence

Every setting resolves the same way, and this order never changes:

> **per-run flag > `settings.json` > built-in default**

A flag always wins for a one-off; a persisted setting is the per-repo default
you stop retyping; the built-in default is what you get out of the box. An empty
string (`""`) on either the flag or the setting is treated as **unset** and falls
through to the next slot — so a blank value never accidentally overrides a default.

## Where settings live

Not everything lives in the same file. There are three stores, by concern:

| Store | Path | Scope | Holds |
| --- | --- | --- | --- |
| **Repo settings** | `<repo>/.ralphy/settings.json` | Per repo, **gitignored** | Everything except the two below |
| **Events sink** | `~/.ralphy/events.toml`; the tokens in `~/.ralphy/events.tokens`, which the daemon seals | Global, keyed by `owner/repo` slug | `events.url`, `events.token` |
| **Telegram** | Its own global TOML | Global | The Telegram monitor config (`ralphy telegram …`, not `ralphy config`) |

The events sink deliberately lives **outside** `settings.json` so the endpoint
travels with you across every repo and never lands in a per-repo file. It is
still keyed by repo slug, so different repos can post to different endpoints.
The daemon seals the token file only in its own store. When `RALPHY_EVENTS_DIR`
or `RALPHY_DAEMON_DIR` puts the two in different folders, the token file stays
unsealed, readable by its owner only.

`settings.json` tolerates and round-trips **unknown keys** — an older binary
never drops a key a newer one wrote, so the file is forward-compatible.

## Managing settings

```powershell
ralphy config set <key> <value>   # persist a key
ralphy config get                 # print every persisted value (token masked)
ralphy config unset <key>         # clear a key back to its default
```

All three take `--repo <path>` (default: the current directory, resolved to its
git top level). Setting any repo key also ensures `.ralphy/` is gitignored.

## Agent-agnostic keys

These apply to every agent.

| Key | Flag | Values | Default | Meaning |
| --- | --- | --- | --- | --- |
| `base_branch` | `--base-branch` | any git ref | `origin/main` | The base the run branch is cut from (`new` mode). |
| `branch_mode` | `--branch-mode` | `new` \| `current` | `new` | `new` cuts a fresh `afk/run-<stamp>` branch; `current` commits onto the branch you're on. Both require a clean tree. |
| `remote_control` | `--remote-control` / `--no-remote-control` | `true` \| `false` | `false` | Opt into Claude mobile Remote Control (follow/intervene). The other agents ignore it. |
| `queue.assignee` | `--assignee` / `--no-assignee` | a GitHub login, or `@me` | none (no filter) | Build the queue only from issues this login is assigned to. `@me` = the authenticated user. `--only-issue`/`--issues` ignore it. |
| `queue.trust_all_comments` | — | `true` \| `false` | `false` | Feed every issue comment to the agent, whoever wrote it. Off, only comments by the repo's owners, members and collaborators reach the planner and the `## Blocked by` gate — on a public repo a labelled issue is otherwise a prompt anyone with a GitHub account can append to. Dropped comments are named in the run log. |
| `verify.command` | — | one command line | none | The fallback verify gate, used only when a plan has **no** `## Verify` section. Tokenized into argv and run directly (no shell). See [Verify gate](#the-verify-gate). |
| `verify.require_verify_gate` | — | `true` \| `false` | `false` | When `true`, an issue that resolves to **no gate at all** is parked as `ready-for-human` and left open instead of closing on the agent's self-report. |
| `files.encoding` | — | an encoding name, such as `shift_jis` | `windows-1252` | How the ADE reads and saves a file that is not UTF-8 or UTF-16. A name that is not known gives the default. |
| `files.upload_max_mb` | — | 1 to 1024 | `25` | The largest file the ADE may upload, in MB. A larger number counts as 1024. |
| `idle_minutes` | `--idle-minutes` | non-negative integer | `20`, or `45` for an interactive Claude session | How many minutes an agent may show no progress before a run stops it. `0` turns this off. |
| `verify.timeout_minutes` | — | whole number, at least 1 | `90` | How many minutes the verify gate may take. |
| `worktree.allow_outside` | — | `true` \| `false` | `false` | Let an agent make a worktree outside the project folder. |
| `runs.keep` | — | non-negative integer | `50` | How many run folders under `.ralphy/runs/` a run keeps. At the start of `ralphy run`, older folders are deleted. **`0` keeps every folder.** A folder renamed so its name is not a plain date-time stamp is never deleted. |
| `worktree.copy` | — | a list of gitignored paths, separated by commas | `[]` | Copied from the primary tree into each new worktree (`ralphy worktree add`, the picker). Files or directories; warn-only. See [daemon.md → Worktrees](./daemon.md#worktrees). |
| `worktree.share` | — | a list of gitignored directories, separated by commas | `[]` | Linked (junction on Windows, symlink elsewhere) into each new worktree — the mode for `node_modules`. Never falls back to a copy; warn-only. |

```powershell
ralphy config set base_branch origin/develop
ralphy config set branch_mode current
ralphy config set remote_control true
ralphy config set queue.assignee @me
ralphy config set queue.trust_all_comments true   # private repo, everyone is a collaborator
ralphy config set verify.command "cargo test"
ralphy config set verify.require_verify_gate true
ralphy config set worktree.copy ".env,.vscode/"   # replaces the whole list
```

`config set` separates the names of a list with commas. For a name that has a
comma, edit the file:

```json
{ "worktree": { "copy": [".env", ".vscode/"], "share": ["node_modules", "target"] } }
```

## Claude run defaults (`claude.*`)

The model keys are for Claude only (OpenCode's model lives under
`opencode.model` below). `claude.max_minutes_per_issue` is the limit of every
agent. The two effort keys are also the fallback for the other agents, as the
next lines say. Each key is `None` out of the box, leaving the run default in
place.

The effort of each phase is resolved in this order, for every agent:

1. `--plan-effort` or `--exec-effort`.
2. The agent's own key: `copilot.plan_effort` and `copilot.exec_effort`, or
   `antigravity.plan_effort` and `antigravity.exec_effort`. Claude and Codex
   have no other key.
3. `claude.plan_effort` or `claude.exec_effort`.
4. The default of the agent.

With `--plan-agent`, each agent resolves its own effort. Cursor, Kimi and
OpenCode ignore the effort. Antigravity uses it only with a model id that has no
effort in its name.

| Key | Flag | Values | Default | Meaning |
| --- | --- | --- | --- | --- |
| `claude.plan_model` | `--plan-model` | `opus` \| `sonnet` \| … | `opus` | Model the planner uses. |
| `claude.plan_effort` | `--plan-effort` | `low` \| `medium` \| `high` \| `xhigh` \| `max` | none (Claude chooses) | Reasoning effort while planning. |
| `claude.default_exec_model` | `--default-exec-model` | `sonnet` \| `opus` | `sonnet` | Execution model used **only when the plan emits no `## Execution model` judgment** (complexity routing). An explicit `--exec-model` or the plan's own judgment overrides it. |
| `claude.exec_effort` | `--exec-effort` | `low` \| `medium` \| `high` \| `xhigh` \| `max` | none (`high` for a plan judged `opus-high`, else Claude chooses) | Reasoning effort while executing. |
| `claude.max_minutes_per_issue` | `--max-minutes-per-issue` | non-negative integer | `0` (no cap) | Wall-clock cap in minutes, for every agent. With **`0`** the issue is bounded only by `--deadline-hours`. |
| `claude.console_name` | none | `true`, `false` | `false` | Start Claude in an ADE console with the console name as its session name. |
| `claude.console_classic_screen` | none | `true`, `false` | `false` | Start Claude in an ADE console in its classic view, so the conversation stays in the console's text. |
| `claude.console_context_limit` | none | 100000 to 1000000 | none (Claude chooses) | How many tokens the conversation of a Claude console may hold before Claude makes it shorter. |
| `claude.console_subagent_model` | none | `haiku`, `sonnet`, `opus`, `fable` | none (Claude chooses) | The model of the subagents in a Claude console. Claude can still ask for another one. |
| `claude.console_subagent_model_force` | none | `true`, `false` | `false` | Run every subagent of a Claude console on that model. |
| `claude.run_without_guard_proof_i_understand_the_risk` | none | `true`, `false` | `false` | **Danger.** A Claude session must prove that its hooks run before it gets the prompt; without the proof it is refused. `true` lets such a session go on, with every hook still written, and each such session writes a `hooks_unproven_allowed` warning to the run. Local only: `ralphy config set` on this machine; the daemon refuses to set it. |

```powershell
ralphy config set claude.default_exec_model opus
ralphy config set claude.plan_effort high
ralphy config set claude.max_minutes_per_issue 90   # opt into a 90-min cap
ralphy config set claude.max_minutes_per_issue 0    # no cap, as when it is not set
```

> The per-issue model choice is resolved as: explicit `--exec-model` > the plan's
> `## Execution model: sonnet|opus|opus-high` judgment > `claude.default_exec_model`. This
> is why `default_exec_model` only bites when the planner declined to route.

## OpenCode model default (`opencode.*`)

| Key | Flag | Values | Default | Meaning |
| --- | --- | --- | --- | --- |
| `opencode.model` | `--exec-model` | any model id OpenCode offers | none | The persistent OpenCode execution model. When unset, OpenCode resolves its own default. |

```powershell
ralphy config set opencode.model kimi-for-coding/k2p7
ralphy models --agent opencode   # list the models OpenCode offers
```

Resolution: `--exec-model` (per-run) > `opencode.model` (persisted) > omit `-m`
so OpenCode picks its own. The model that **actually** ran is read back into the
usage ledger, so the ledger is always truthful even when you let OpenCode decide.
OpenCode effort is set per-run with `--exec-variant` (not persisted).

## Copilot run defaults (`copilot.*`)

| Key | Flag | Values | Default | Meaning |
| --- | --- | --- | --- | --- |
| `copilot.plan_model` | `--plan-model` | any model id Copilot offers | none | The persisted planning-phase model. When unset, `--model` is omitted (ADR-0041 D4). |
| `copilot.exec_model` | `--exec-model` | any model id Copilot offers | none | The persisted execution-phase model. When unset, `--model` is omitted (ADR-0041 D4). |
| `copilot.plan_effort` | `--plan-effort` | `none`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max` | none | The reasoning effort *requested* for the planning phase. When unset, `claude.plan_effort` is used; with neither, `--effort` is omitted (ADR-0041 D5). |
| `copilot.exec_effort` | `--exec-effort` | same | none | The reasoning effort *requested* for the execution phase. When unset, `claude.exec_effort` is used; with neither, `--effort` is omitted (ADR-0041 D5). |
| `copilot.allow_builtin_mcp_servers_i_understand_the_risk` | none | `true`, `false` | `false` | **Danger.** The D7 escape hatch: drops `--disable-builtin-mcps` from the argv AND suppresses the connected-server failure. See below. |

```powershell
ralphy config set copilot.exec_model gpt-5
ralphy config set copilot.exec_effort high
```

Resolution per phase: `--plan-model`/`--exec-model` (per-run) > `copilot.plan_model`/
`copilot.exec_model` (persisted) > omit `--model` — an omitted `--model` runs the
account's own current selection, the correct default rather than a degraded
fallback (ADR-0041 D4).

Effort resolution: `--plan-effort`/`--exec-effort` (neutral five-rung lexicon) >
`copilot.plan_effort`/`copilot.exec_effort` (persisted; these also take `none`
and `minimal`, ADR-0044 D6) > `claude.plan_effort`/`claude.exec_effort` > omit
`--effort`. The adapter then clamps whatever arrives per model (ADR-0041 D5a).

### The builtin-MCP escape hatch

By default Ralphy passes `--disable-builtin-mcps` and then *verifies* it in band:
Copilot's `session.mcp_servers_loaded` receipt must report every builtin server
off, and a **missing** receipt fails the run too (fail closed — an unverifiable
kill switch is not a verified one, ADR-0041 D7).

Setting `copilot.allow_builtin_mcp_servers_i_understand_the_risk` to `true` does
both halves of the opposite: it drops `--disable-builtin-mcps` from the argv *and*
suppresses the connected-server failure. Suppressing only the check would grant
you nothing.

What you are handing back: Copilot's bundled GitHub MCP server holds **your**
GitHub credential, so an agent that reaches it can open a pull request without
ever running `git push` — outside the branch-and-hand-over discipline every other
part of Ralphy enforces. The key name is deliberately long: length is the safety
feature, so it cannot be set by accident. It is persisted-only, with no per-run
flag, for the same reason.

**Effort is a request, not an instruction.** Copilot's effort vocabulary is
per-model — the catalog publishes each model's own supported list, and a level
outside it is rejected. So Ralphy clamps the requested level DOWN to the greatest
level the phase's model actually supports, never up: `xhigh` on a model offering
`low`/`medium`/`high` is sent as `high`, and on a model offering
`low`/`medium`/`high`/`max` it is *still* sent as `high` rather than escalating to
`max` (ADR-0041 D5a). A model that takes no effort argument at all never receives
the flag, however loudly it was requested; the same holds when the catalog is
unavailable or the pinned model is unknown to it — the flag is omitted and the
model's own default decides. After the phase runs, Ralphy compares the request
against the level the vendor actually recorded in its session store and logs a
warning on a divergence.

The one direction that is *not* downward is a request below the model's floor:
every effort-capable model Copilot publishes today starts at `low`, so
`none` or `minimal` is raised to that floor rather than omitted (ADR-0041 D5a's
"nothing supported at or below the request → use the lowest supported level").
If you want the model's own default, leave the key unset.

## Cursor run defaults (`cursor.*`)

| Key | Meaning |
| --- | --- |
| `cursor.allow_codebase_indexing_i_understand_the_risk` | **Danger.** Opts back into Cursor's default behavior of uploading the enclosing repository to its servers (ADR-0042 D6). Off by default: before spawning `cursor-agent` in a repository that lacks `.cursorindexingignore`, Ralphy writes that file for you (one line, `*`) and says so on the run log — it lands in your `git status` to commit or delete. Setting this to `true` reaches the indexing and writes no file. |

```powershell
ralphy config set cursor.allow_codebase_indexing_i_understand_the_risk true
```

### Skills land with no flag, env var or manifest

Unlike Copilot (`.agents/skills`), Cursor auto-discovers `SKILL.md` files
recursively under several roots, and Ralphy materializes its bundled skills
into `<repo>/.cursor/skills/` on every run — no `--plugin-dir`, no environment
variable, no `.cursor-plugin/plugin.json` manifest (ADR-0042 D12). This is the
cheapest skill delivery of any vendor Ralphy drives.

Because every run executes against an isolated, scratch `CURSOR_CONFIG_DIR`
(D17), the operator's own `~/.cursor/skills/` — Cursor's OWN user-level root,
which the vendor resolves relative to `CURSOR_CONFIG_DIR` — is **not visible**
to a Ralphy run. Only the repository-local root is read.

### The foreign harvest is real, and it is not suppressed

Cursor's skill discovery is not scoped to `.cursor/skills` alone: it also
walks `.claude/skills`, `.codex/skills` and their `~/` equivalents — with no
CLI-side allowlist. A trivial "reply OK" probe against an account with a
personal Claude Code skills library measured **78 foreign skills** injected
into a single request, at a cost of **18 212 input tokens** for that one
call (ADR-0042 D12; spike §8 Phase 4).

Isolating `HOME`/`CURSOR_CONFIG_DIR` further would suppress the harvest, but
it would also isolate the vendor credential, forcing a second login — a worse
trade for the operator than the token cost. Ralphy documents the behavior
here and does not fight it. **D17's isolation covers only Cursor's OWN root,
not the foreign ones**: unlike `~/.cursor/skills/` above, the foreign roots
(`.claude/skills`, `.codex/skills` and their `~/` equivalents) are resolved
from the repository path and the real `HOME`, never from `CURSOR_CONFIG_DIR`
— so scoping `CURSOR_CONFIG_DIR` narrows what Cursor treats as *its own*
skills, and has no effect on what it harvests from *other* vendors.

Practical consequence: a per-issue token budget tuned against another vendor
(one with no foreign-skill harvest) reads wrong for Cursor — expect materially
higher input-token floors on this vendor, independent of the task. The harvested
tokens are not separable from a ledger record — Cursor's CLI folds them into the
ordinary `input` field — so they simply ride the run's recorded token counts;
Ralphy does not surface a separate estimate for them.

## Removed agent: Gemini

The Gemini CLI agent was removed. Use `--agent antigravity`. A stored `gemini`
section in your settings is ignored. `ralphy config unset gemini.plan_model` (and
`gemini.exec_model`) still clears a stored key.

## Events sink keys (`events.*`)

Stored in the **global** `~/.ralphy/events.toml`, not `settings.json`. See
[the event contract](./events.md) for the payload and
[Enabling the sink](./events.md#enabling-the-sink) for a walkthrough.

| Key | Values | Default | Meaning |
| --- | --- | --- | --- |
| `events.url` | an `http` or `https` address | none (sink off) | Where CloudEvents are POSTed. Absent → no events emitted. Another scheme, host or port removes the saved token; so does `config unset events.url`. |
| `events.token` | a bearer token | none | Sent as `Authorization: Bearer <token>` when set, only to the server it was saved for. Save `events.url` first. `config get` masks it; the `RALPHY_EVENTS_TOKEN` env var overrides the stored token for a single run. |

```powershell
ralphy config set events.url https://example.com/hook
ralphy config set events.token s3cret        # stored apart from the URL, echoed masked
```

## The verify gate

Before closing an issue, Ralphy re-runs a set of commands over the committed code
and only closes if they pass ([ADR-0011](./adr/0011-verify-gate-before-close.md)).
Resolution precedence, strongest first:

1. **`## Verify` in the plan** — per-issue, planner-emitted, one command per line.
2. **`verify.command`** — the per-repo fallback, used when the plan has no
   `## Verify` section.
3. **Nothing resolves** — the issue closes on the agent's self-report with a
   **loud warning**… unless `verify.require_verify_gate` is `true`, in which case
   the issue is instead parked as `ready-for-human` and left open.

`## Verify: none` on its own line in a plan is the only explicit opt-out (for an
issue with nothing machine-verifiable), and it skips the `verify.command`
fallback too.

## Inspecting the current state

```powershell
ralphy config get
```

Prints one `key = value` (or `key: not set`) line per key, including the
events-sink values for the current repo's slug with the token masked. This is the
fastest way to see exactly what a run will inherit before the built-in defaults
apply.

## See also

- [Getting started](./getting-started.md) — first steps on a fresh repo.
- [Event contract](./events.md) — the CloudEvents payload, field by field.
- [Scheduling](./scheduling.md) — running unattended on a timer.

## Antigravity run defaults (`antigravity.*`)

| Key | Meaning |
| --- | --- |
| `antigravity.plan_model` | Model of the plan phase. Unset: `agy` uses the default model of your plan. List the ids with `ralphy models --agent antigravity`. |
| `antigravity.exec_model` | Model of the execute phase. Same rules. |
| `antigravity.plan_effort` | Effort of the plan phase: a level such as `low`, `medium` or `high`. Sent only with a model id that has no effort suffix. Unset: `claude.plan_effort` is used. |
| `antigravity.exec_effort` | Effort of the execute phase. Same rules. Unset: `claude.exec_effort` is used. |
| `antigravity.run_without_guard_proof_i_understand_the_risk` | **Danger.** An Antigravity session must prove that its hooks run before it gets the task; without the proof it is refused. `true` lets such a session go on. Local only: `ralphy config set` on this machine; the daemon refuses to set it. |
| `antigravity.console_agent_workflow_i_understand_the_risk` | **Danger.** In an Antigravity console of the ADE, the guard stops the agent from switching branches, pushing and writing pull requests, as it does in a run. `true` lets the agent of a console do these three things; every other guard rule stays. A run never allows them. Applies to consoles opened after the change. Set it in the ADE Settings, per repo, or with `ralphy config set`. |

```powershell
ralphy config set antigravity.exec_model gemini-3.8-flash
ralphy config set antigravity.exec_effort low
```

Ralphy runs `agy` with its own settings folder (the owned root), one per
operating system user: `antigravity-root` in the Ralphy data folder
(`~/.ralphy` unless `RALPHY_DAEMON_DIR` says otherwise). Your own `~/.gemini`
is never read or changed.

On Windows, `agy` keeps the sign-in in Windows Credential Manager, so the
login you already have works. On Linux the sign-in is a file inside the owned
root, so sign in once for that folder:

```sh
agy --gemini_dir="$HOME/.ralphy/antigravity-root"
```

Use the absolute path of the folder: `agy` refuses a relative one, and the
shell does not expand `~` after `=`. The first time, the console shows the
terms of service and a folder trust question; Ralphy does not answer them for
you.
