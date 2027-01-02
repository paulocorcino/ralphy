# The Grok Build adapter replaces the Cursor adapter, and proves its guard before each run

Status: proposed
Kind: vendor
Protects: extensibility, integrity of change; constraints security, portability

Takes the place of [ADR-0042](./0042-cursor-adapter.md) when the adapter ships
(#1669). Applies the
[ADR-0040](./0040-agent-adapter-onboarding-contract.md) onboarding contract.
The operator accepted D1, D5, D10 and D15 on 2027-01-01.

## Context

On 2027-01-01 the update of the Cursor CLI made `cursor-agent` start another
product, **Grok Build** (`grok 2.0.31`), and kept the file name. Ralphy drove it
as Cursor. Runs failed, the doctor was wrong, and the guard was not loaded with
no message. Since #1676, Ralphy reads the version and refuses Grok Build where
it expects Cursor.

The facts are in
[docs/research/grok-build-adapter-spike.md](../research/grok-build-adapter-spike.md)
(the spike), with the mark of how each one was measured. What shapes the
decisions:

- The prompt on stdin, `stream-json` and `--plugin-dir` still work. The session
  id, the sign-in check, the limit text and the form of a hook changed (§3, §5).
- A hook in Cursor's form is never loaded, and nothing says so (§3).
- No hook runs before the first prompt arrives. So the proof that Claude Code
  gives, a `SessionStart` line before the prompt, is not possible (§3).
- The operator's Claude setup enters every session: hooks, skills, permission
  rules and enabled plugins (§2).
- No upload of the repo was seen (§1).
- There is a plan quota read-out, a set of turn events, and a resume that works
  (§4, §7).

## Decision

### Name and program

**D1.** The vendor is `grok`, shown as "Grok Build". It takes digit `6` of the
**Consoles** menu. The crate `ralphy-agent-cursor` becomes `ralphy-agent-grok`
in place. There is no second crate, and no release drives both products.

**D2.** Ralphy starts `agent-host` itself. It looks in `~/.grok/bin`, then for
`grok`, `cursor-agent` and `agent` in the places of ADR-0042 D14. It never
starts the `.cmd` when `agent-host.exe` is there. A program is accepted only
when the first word of its `--version` is `grok`. A file name proves nothing.

**D3.** The lowest supported version is 2.0.31, the measured one. An older one,
or one that cannot be read, is refused with a message. Every process that Ralphy
starts for a run or a check gets `GROK_DISABLE_AUTOUPDATER=1`. A console does
not, so the operator's Grok Build still updates.

### A run

**D4.** The command is:

`agent-host -p --output-format stream-json --always-approve --no-leader --plugin-dir <folder> --session-id <uuid>`

with `--model` and `--effort` when they are set, and the prompt on stdin. The
second call of a session uses `--resume <uuid>` (D8). Ralphy never passes
`--trust`, `--worktree`, `--cloud` or `--sandbox`, and never sets
`GROK_FOLDER_TRUST=0`: the repo's own hooks stay off in a run.

**D5.** **A run is isolated, and a console is the operator's own.**

- A run, a one-shot and a check use `GROK_HOME=<Ralphy folder>/grok-root`, one
  per OS user. `GROK_AUTH_PATH` points to the operator's sign-in file. Ralphy
  never copies, reads or writes that file.
- The ten variables `GROK_CLAUDE_*_ENABLED` and `GROK_CURSOR_*_ENABLED` are `0`.
- Claude plugins are not covered by them. Ralphy writes the name of each enabled
  plugin into `plugins.disabled` of its own `config.toml`, before each run, from
  `grok inspect --json` of the operator's own home.
- A console gets the operator's own home, skills, plugins and hooks. Ralphy adds
  only its hook folder and `--no-leader`.

Two things stay. The permission rules of `~/.claude/settings.json` still apply
to a run, and only another user home would stop them; that would also take `git`
and `ssh` settings away from the agent. So a command that such a rule refuses is
named in the log of the run. And `~/.agents/skills` is still read.

**D6.** A run sends the least it can: `GROK_MEMORY=0`, `GROK_CLOUD_AGENTS=0`,
`GROK_WORKFLOWS=0`, `DISABLE_TELEMETRY=1`, `DISABLE_ERROR_REPORTING=1`,
`GROK_TELEMETRY_TRACE_UPLOAD=0`, and `codebase_indexing = false` in Ralphy's
home. Ralphy writes no file in the repo, so `.cursorindexingignore` is not
written any more. The old setting
`cursor.allow_codebase_indexing_i_understand_the_risk` has no successor and never
counts as a yes for this vendor.

### The guard

**D7.** The guard is a `PreToolUse` hook in Claude's nested form, in a plugin
folder that Ralphy owns, outside the repo. It uses `args` with no shell,
`failClosed: true` and a stated time limit. Its matchers are the shell
(`run_terminal_command`), `search_replace` and `write`. The command is
`ralphy hook guard --vendor grok`: Claude's payload and answer (exit code 2),
with the tool names mapped. `--deny "Bash(git push*)"` is a second layer.

**D8.** **A run proves its guard with a prompt that the hook blocks.** The
plugin folder also has a `UserPromptSubmit` hook.

1. Ralphy makes a random code for the run and starts the session with a prompt
   that is only that code.
2. The hook knows the code, blocks that one prompt and answers with a text that
   holds a second code.
3. The session ends with exit 1 and `Prompt blocked by …: <text>`. Only this
   text is the proof. Any other end is a failed proof: a model answer, another
   error, or a hook that could not start.
4. The task goes to the **same session** with `--resume`. A session keeps the
   hook folder it was created with, so what was proved is what runs.

It costs no model call and about 7 seconds, and the blocked prompt is not in the
conversation (measured: the hook then refused a push in the resumed session).
A failed proof is a fatal error of the run, by ADR-0072 D6. The setting
`grok.run_without_guard_proof_i_understand_the_risk` allows the run, as for
Claude. This is the form of ADR-0040 C12 rule 5 for a vendor with no event
before the prompt.

### The end of a run

**D9.** A run succeeded only with exit 0 **and** a `result` record with
`subtype: success`. The sentinel is read in the text of the last `assistant`
record. `result.result` is not used for it, because it joins all messages with
no line break. `spawnError` in a `tool_call` is a refused command.

**D10.** **The usage limit.** The text `You've hit your usage limit` is
`Limit`. The reset time comes from `grok usage --json`, only when it says 100 %
or more; if not, it is `Limit(None)`, because the vendor also refused an account
that showed 51 %.

An account can have paid use after the plan ends. The setting
`grok.allow_paid_usage`, in the ADE and in `ralphy config`, decides what the
queue does then:

- **off, the default:** before each issue Ralphy reads the plan usage. At 100 %
  with paid use on, it stops as it does at a limit, and the message names the
  setting;
- **on:** the queue goes on, and the vendor charges the account.

Ralphy checks between issues, so an issue that is already running can pass the
end of the plan. Ralphy never changes the vendor's own paid-use setting. A
console is not stopped.

**D11.** Tokens come from `result.usage`, which is the sum of the run and
includes the subagents. `inputTokens` has no cached tokens in it. A run that was
killed has no count, in the stream or on disk, and its usage is "not known". The
scan of consoles reads `agent-host/sessions/<id>/usage.json` in the
**operator's** home, where `inputTokens` holds the cached tokens too: the scan
takes them out. The runs are in the other home, so nothing is counted twice.

**D12.** The sign-in check is `grok models`: signed in means the text
`Available models:` and no line `You are not authenticated`. Signed out, the
command lists models too and its exit code is 0 (measured with 2.0.31). It is made in Ralphy's home, so it proves `GROK_AUTH_PATH`
too. If that variable stops working, the message asks for one sign-in in
Ralphy's home; Ralphy never falls back to the operator's home.

### A console

**D13.** The state source is `hooks`, from one stable folder that is never
deleted, with the map of #1671. Ralphy chooses the id with `--session-id` and
continues with `--resume`. An id counts as a conversation only after its first
prompt. When the id in `SessionStart` is not the one that was asked for, the
conversation was not found. `--no-leader` is always passed: with a shared
service, the end of one console stops the work of another, and the state lines
go to the wrong console.

What #1671 measured and decided, with 2.0.31 on Windows and WSL:

- The plugin folder is `grok-console-plugin` in the daemon's store. Its hooks do
  not fail closed. The daemon changes no file of the operator or of the repo.
- **Folder trust.** Grok Build runs no hook of `--plugin-dir` in a folder that is
  not trusted. It asks for the trust only when the operator has hooks of their
  own; with none, it skips ours with no question and no message. `GROK_CONFIG`
  cannot add a hook: the vendor drops that part. Ralphy does not pass `--trust`
  and does not set `GROK_FOLDER_TRUST=0`, because both also let the hooks and the
  MCP servers of the repo run. The silent console says how to trust the folder.
- **A conversation that began outside Ralphy** sends no line after `/resume`. The
  vendor's list `~/.grok/active_sessions.json` names each conversation a process
  has open. When the newest one of the console's process sent no line for 5
  seconds, the state is not reported, with the reason. Known limit: a return to
  such a conversation when it is already open changes nothing in the list, so the
  console shows the last state it knew.
- **A change of conversation.** A prompt makes its conversation the lead: a
  return to an open one sends no `SessionStart`. A `SessionStart` of the
  conversation that already got a prompt is skipped; it came after the prompt 13
  of 57 times.
- **The limit.** The error class is the same for a busy server, so the text
  decides. The event has no reset. The hook writes the limit at once, then reads
  `grok usage --json` with the operator's sign-in (about 10 seconds) and writes
  the reset in a second line.

**D14.** Ralphy never turns on remote control or cloud agents. In a run, the
guard refuses `grok login`, `grok logout` and `grok update`, which would change
the operator's sign-in or program. The operator can use them in a console.

### What the operator of Cursor sees

**D15.** `--agent cursor` is an error that names `--agent grok`. It is not an
alias. A saved Cursor console is refused with the same text. With the old Cursor
CLI installed, the message says how to get Grok Build. The `cursor` section of
the settings is ignored with one warning, `unset` still removes it, and no value
of it becomes a `grok` value. Old usage lines keep the label `cursor` and their
prices.

## What happens to each rule of ADR-0042

| ADR-0042 | Here |
| --- | --- |
| D1 chosen per run | same, D1 |
| D2 prompt on stdin | same, D4 |
| D3 completion | changed, D9. The `Stop` hook is still not the sign of the end |
| D4 always pass `--model` | dropped: in Ralphy's own home nothing is written back to the operator |
| D5 price by family | changed: effort is a flag, but an id with a level or `-fast` in it is accepted too, so the price key takes them off |
| D6 no upload | changed, D6: switches, and no file in the repo |
| D7 what the command line refuses | changed, D4, D7 and D14 |
| D8 sign-in | changed, D12 |
| D9 no native plan mode | same |
| D10 Ralphy makes the id | same rule, other flag, D4 |
| D11 usage | changed, D11: consoles now have tokens |
| D12 skills in the repo folder | changed: the `reviewer` skill goes in Ralphy's home, and nothing in the repo |
| D13 limit with no reset, no retry | changed, D10: a reset when the vendor gives one |
| D14 two names, three places | changed, D2 |
| D15 no images | changed: the model reads an image by its path, also outside the project. Measured on 2027-01-02 with `grok-4.7` (#1674) |
| D16 overlay slots | same slots, in `overlay.grok.md` |
| D17 scratch config per run | changed, D5: one home per OS user |
| D18 debug log off | dropped: the variable does nothing now |
| D19 shared code in `ralphy-proc-util` | same, for the program, the home and the identity |
| D20 PowerShell first on Windows | same: Ralphy removes `SHELL`, `MSYSTEM` and `EXEPATH`. The hook does not depend on it now |

## Consequences

- A run starts one more process, and waits about 7 seconds more.
- `GROK_AUTH_PATH` is named in the vendor's documents, but its use is not
  described. Both homes use the one sign-in file, and the vendor keeps its lock
  files next to that file, so a renewal has one place. A renewal while two homes
  work at the same time was not seen in the tests of #1669.
- An operator who stays on the Cursor CLI cannot run it with Ralphy after this
  ships. There is no end date for that CLI from the vendor.
- Ralphy's home grows by about 0.6 MB per run, and the vendor removes nothing.
  This ADR decides no cleanup.
- **Known gap of the guard, for every vendor:** the rule reads the text of a
  command, so `a=push; git $a` passes. It is not closed here. It has its own
  issue, #1683.
- macOS was not measured. Until it is, the release notes say so.

ADRs changed by this one, each with a line at its top: 0040 (C12 rule 5, and the
identity of a shared file name), 0044, 0060, 0072 (D6, the form of the proof),
0076 (D19), 0083, 0085, 0098, 0100 (D4a), 0101 and 0112.

## Considered options

- **A new crate, with the Cursor crate frozen for one release.** Each slice would
  be smaller, and an operator of the old CLI would have more time. Rejected by
  the operator: it is more work, for a product that its own vendor replaces.
- **Keep the id `cursor`.** One label would cover two products with two prices,
  and the old yes to the upload would cover a new data flow.
- **An alias from `cursor` to `grok`.** A script would change product with no
  message.
- **A sign-in of its own for Ralphy's home.** It needs nothing that is not
  documented, but each operator would sign in twice. It is the way out if
  `GROK_AUTH_PATH` stops working (D12).
- **Another user home for a run.** It is the only full isolation, and it breaks
  `git`, `ssh`, `npm` and `cargo` for the agent.
- **A short first task as the proof, as for Antigravity.** It costs a model call
  of about 13,000 tokens per session. The blocked prompt costs none.
- **A time window after the real prompt.** The first command can run before the
  window ends.
- **`grok inspect` as the proof.** It showed no enabled plugin in a home where
  the run had one.

## Compliance

- D2, D3: checked by tests of the identity next to the code, over version lines.
- D4, D5, D6: checked by tests of the command line and the environment of the
  child.
- D7, D8: checked by tests with a helper program that plays the vendor, for each
  way the proof can fail; the live run of #1669 covers the real CLI.
- D10: checked by tests of the usage reply, with the setting on and off.
- D5, no copy of the sign-in file: not checked by code: reviewed in the PR.
- D1, D15: checked by the tests of the removed name.

## Build note — 2027-01-02, the rows of Claude Code that were left (#1674)

Measured with Grok Build 2.0.31 on Windows. They do not change D1 to D15.

- **Worktree guard in a console: built.** The plugin of the consoles runs
  `hook guard --vendor grok --scope worktree` on the shell tool (ADR-0100
  D15). The sign-in rule of D14 stays for runs only: a console is the
  operator's.
- **Images in triage: built.** `grok-4.7` read an image by its path, in a
  folder outside the project.
- **Image pasted in a console: works, no code needed.** The path that the ADE
  pastes is read with the file tool.
- **Line ends of pasted text: work, no code needed.** The page sends CR, and
  the two lines arrive as two lines. With LF they became one word.
- **Context limit of a console: not possible now.** The setting is
  `[session] auto_compact_threshold_percent`. `GROK_CONFIG` takes only a list
  of sections, and `session` is not one of them (vendor documentation). The
  other way is to write the operator's own settings file, which Ralphy does
  not do.
- **Screen of a console: the default stays.** `--minimal` lets the text scroll
  back, but the vendor calls it experimental, and it also changes the mode of
  the next `grok` that the operator opens. The operator can type `/minimal`.
- **Model of the subagents of a console: no key.** A subagent runs on the
  model of its parent, and another model works on request.
- **Model by the complexity of the plan: not now.** The Premium plan lists more
  than one model of the vendor, and the Free plan lists one. Their prices were
  not compared.
